use std::ffi::{CStr, CString};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const DIRENT64_RECLEN_OFFSET: usize = 16;
const DIRENT64_TYPE_OFFSET: usize = 18;
const DIRENT64_NAME_OFFSET: usize = 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Directory,
    File,
    Symlink,
    Fifo,
    Socket,
    Char,
    Block,
    Unknown,
}

impl FileType {
    pub fn from_mode(mode: libc::mode_t) -> Self {
        match mode & libc::S_IFMT {
            libc::S_IFDIR => Self::Directory,
            libc::S_IFREG => Self::File,
            libc::S_IFLNK => Self::Symlink,
            libc::S_IFIFO => Self::Fifo,
            libc::S_IFSOCK => Self::Socket,
            libc::S_IFCHR => Self::Char,
            libc::S_IFBLK => Self::Block,
            _ => Self::Unknown,
        }
    }

    pub fn is_dir(self) -> bool {
        self == Self::Directory
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub name_off: u32,
    pub name_len: u16,
    pub dtype: u8,
}

pub struct DirReader {
    fd: RawFd,
}

impl DirReader {
    pub fn open(path: &Path) -> io::Result<Self> {
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
        let fd = unsafe { libc::open(c_path.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd })
    }

    pub fn open_at(parent: RawFd, name_with_nul: &[u8]) -> io::Result<Self> {
        let name = CStr::from_bytes_with_nul(name_with_nul)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid directory name"))?;
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW;
        let fd = unsafe { libc::openat(parent, name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd })
    }

    pub fn fd(&self) -> RawFd {
        self.fd
    }

    /// Read all directory records into `arena` and `entries`.
    ///
    /// Every name in `arena` is NUL-terminated. The caller owns both buffers
    /// so they can outlive this reader while a child directory is traversed.
    pub fn read_entries(
        &mut self,
        buf: &mut [u8],
        arena: &mut Vec<u8>,
        entries: &mut Vec<Entry>,
        include_hidden: bool,
    ) -> io::Result<()> {
        if buf.len() < 4096 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "directory buffer is too small",
            ));
        }

        loop {
            let n = unsafe {
                libc::syscall(libc::SYS_getdents64, self.fd, buf.as_mut_ptr(), buf.len())
            };

            if n < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                // Upstream's read_dir() treats a NULL readdir() as end of
                // directory and never inspects errno. Linux procfs can fail
                // getdents64 with EINVAL (for example
                // /proc/<zombie>/task/<pid>/net) or EACCES; propagating those
                // errors made a whole-root walk fail and diverge from
                // upstream. Stop this directory and keep the entries already
                // collected, matching readdir's end-of-stream behavior.
                break;
            }
            if n == 0 {
                break;
            }

            let n = n as usize;
            let mut offset = 0usize;
            while offset < n {
                if offset + DIRENT64_NAME_OFFSET > n {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "truncated directory entry",
                    ));
                }

                // Read only the fields this walker needs. The kernel's dirent64
                // layout fixes d_reclen and d_type at these offsets.
                let reclen = u16::from_ne_bytes([
                    buf[offset + DIRENT64_RECLEN_OFFSET],
                    buf[offset + DIRENT64_RECLEN_OFFSET + 1],
                ]) as usize;
                if reclen < DIRENT64_NAME_OFFSET || offset + reclen > n {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid directory entry length",
                    ));
                }
                let dtype = buf[offset + DIRENT64_TYPE_OFFSET];

                let name_start = offset + DIRENT64_NAME_OFFSET;
                let name_field = &buf[name_start..offset + reclen];
                let nul = name_field.iter().position(|&b| b == 0).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "unterminated directory name")
                })?;
                let name = &name_field[..nul];

                if name != b"." && name != b".." && (include_hidden || !name.starts_with(b".")) {
                    if name.len() > u16::MAX as usize {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "directory name is too long",
                        ));
                    }
                    if arena.len() > u32::MAX as usize - name.len() - 1 {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "directory is too large for the alpha arena",
                        ));
                    }
                    let name_off = arena.len() as u32;
                    arena.extend_from_slice(name);
                    arena.push(0);
                    entries.push(Entry {
                        name_off,
                        name_len: name.len() as u16,
                        dtype,
                    });
                }

                offset += reclen;
            }
        }

        Ok(())
    }
}

impl Drop for DirReader {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.fd);
        }
    }
}

pub fn entry_name<'a>(arena: &'a [u8], entry: &Entry) -> &'a [u8] {
    let start = entry.name_off as usize;
    let end = start + entry.name_len as usize;
    &arena[start..end]
}

pub fn entry_name_with_nul<'a>(arena: &'a [u8], entry: &Entry) -> &'a [u8] {
    let start = entry.name_off as usize;
    let end = start + entry.name_len as usize + 1;
    &arena[start..end]
}

pub fn type_from_dtype(dtype: u8) -> FileType {
    match dtype {
        libc::DT_DIR => FileType::Directory,
        libc::DT_REG => FileType::File,
        libc::DT_LNK => FileType::Symlink,
        libc::DT_FIFO => FileType::Fifo,
        libc::DT_SOCK => FileType::Socket,
        libc::DT_CHR => FileType::Char,
        libc::DT_BLK => FileType::Block,
        _ => FileType::Unknown,
    }
}

pub fn resolve_type(fd: RawFd, name_with_nul: &[u8], dtype: u8) -> io::Result<FileType> {
    if dtype != libc::DT_UNKNOWN {
        let kind = type_from_dtype(dtype);
        if kind != FileType::Unknown {
            return Ok(kind);
        }
    }
    let st = stat_at(fd, name_with_nul, false)?;
    Ok(FileType::from_mode(st.st_mode))
}

pub fn stat_at(fd: RawFd, name_with_nul: &[u8], follow: bool) -> io::Result<libc::stat> {
    let name = CStr::from_bytes_with_nul(name_with_nul)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid file name"))?;
    let mut st = MaybeUninit::<libc::stat>::uninit();
    let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
    let rc = unsafe { libc::fstatat(fd, name.as_ptr(), st.as_mut_ptr(), flags) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { st.assume_init() })
}

pub fn stat_path(path: &Path, follow: bool) -> io::Result<libc::stat> {
    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let mut st = MaybeUninit::<libc::stat>::uninit();
    let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
    let rc = unsafe { libc::fstatat(libc::AT_FDCWD, c_path.as_ptr(), st.as_mut_ptr(), flags) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { st.assume_init() })
}

pub fn read_link(fd: RawFd, name_with_nul: &[u8]) -> io::Result<Vec<u8>> {
    let name = CStr::from_bytes_with_nul(name_with_nul)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid symlink name"))?;
    let mut buf = vec![0u8; 256];
    loop {
        let n = unsafe {
            libc::readlinkat(
                fd,
                name.as_ptr(),
                buf.as_mut_ptr() as *mut libc::c_char,
                buf.len(),
            )
        };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        let n = n as usize;
        if n < buf.len() {
            buf.truncate(n);
            return Ok(buf);
        }
        if buf.len() >= 64 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "symlink target is too long",
            ));
        }
        buf.resize(buf.len() * 2, 0);
    }
}

pub fn is_tty(fd: RawFd) -> bool {
    unsafe { libc::isatty(fd) == 1 }
}

pub fn write_all(fd: RawFd, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let n = unsafe { libc::write(fd, bytes.as_ptr() as *const libc::c_void, bytes.len()) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "write returned zero",
            ));
        }
        bytes = &bytes[n as usize..];
    }
    Ok(())
}

pub fn default_sigpipe() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}
