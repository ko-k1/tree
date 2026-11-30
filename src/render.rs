use std::io;

use crate::cli::SizeMode;
use crate::sys::{self, FileType};

const OUTPUT_CAPACITY: usize = 64 * 1024;

pub struct Output {
    buf: Vec<u8>,
    color: bool,
}

/// Per-name display flags. Grouped to keep the hot write path's argument list
/// small and to make root-versus-child differences explicit at call sites.
#[derive(Clone, Copy)]
pub struct NameStyle {
    pub classify: bool,
    pub broken: bool,
    pub root: bool,
    pub target_type: Option<FileType>,
    pub target_mode: Option<libc::mode_t>,
}

impl Output {
    pub fn new(color: bool) -> Self {
        Self {
            buf: Vec::with_capacity(OUTPUT_CAPACITY),
            color,
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() >= OUTPUT_CAPACITY {
            self.flush()?;
            return sys::write_all(libc::STDOUT_FILENO, bytes);
        }
        if self.buf.len() + bytes.len() > OUTPUT_CAPACITY {
            self.flush()?;
        }
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    pub fn write_byte(&mut self, byte: u8) -> io::Result<()> {
        if self.buf.len() == OUTPUT_CAPACITY {
            self.flush()?;
        }
        self.buf.push(byte);
        Ok(())
    }

    pub fn color_enabled(&self) -> bool {
        self.color
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if !self.buf.is_empty() {
            sys::write_all(libc::STDOUT_FILENO, &self.buf)?;
            self.buf.clear();
        }
        Ok(())
    }

    pub fn write_name(
        &mut self,
        name: &[u8],
        file_type: FileType,
        mode: Option<libc::mode_t>,
        style: NameStyle,
        target: Option<&[u8]>,
    ) -> io::Result<()> {
        let code = if self.color {
            Some(color_code(file_type, mode, style.broken))
        } else {
            None
        };

        if let Some(code) = code {
            self.write(code)?;
        }
        self.write(name)?;
        if code.is_some() {
            self.write(b"\x1b[0m")?;
        }
        if let Some(suffix) = suffix(file_type, mode, style.classify, style.root) {
            self.write_byte(suffix)?;
        }

        if let Some(target) = target {
            self.write(b" -> ")?;
            let target_type = style.target_type.unwrap_or(FileType::Unknown);
            if self.color {
                self.write(color_code(target_type, style.target_mode, false))?;
            }
            self.write(target)?;
            if self.color {
                self.write(b"\x1b[0m")?;
            }
            if let Some(suffix) = suffix(target_type, style.target_mode, style.classify, false) {
                self.write_byte(suffix)?;
            }
        }
        Ok(())
    }

    pub fn write_size(&mut self, size: u64, mode: SizeMode) -> io::Result<()> {
        self.write_byte(b'[')?;
        match mode {
            SizeMode::Bytes => write_padded_u64(self, size, 11)?,
            SizeMode::Human => write_human_size(self, size)?,
        }
        self.write(b"]  ")
    }

    pub fn write_summary(&mut self, dirs: u64, files: u64, dirs_only: bool) -> io::Result<()> {
        self.write(b"\n")?;
        write_u64(self, dirs)?;
        if dirs == 1 {
            self.write(b" directory")?;
        } else {
            self.write(b" directories")?;
        }
        if !dirs_only {
            self.write(b", ")?;
            write_u64(self, files)?;
            if files == 1 {
                self.write(b" file")?;
            } else {
                self.write(b" files")?;
            }
        }
        self.write(b"\n")
    }
}

fn suffix(
    file_type: FileType,
    mode: Option<libc::mode_t>,
    classify: bool,
    root: bool,
) -> Option<u8> {
    if !classify {
        return None;
    }
    match file_type {
        FileType::Directory => Some(b'/'),
        FileType::File => {
            if mode.is_some_and(|m| m & 0o111 != 0) {
                Some(b'*')
            } else {
                None
            }
        }
        FileType::Fifo => Some(b'|'),
        FileType::Socket => Some(b'='),
        // Child symlinks display a target instead of an '@'. A symlink used as
        // the root is not displayed with its target, so upstream adds '@'.
        FileType::Symlink if root => Some(b'@'),
        FileType::Symlink | FileType::Char | FileType::Block | FileType::Unknown => None,
    }
}

fn color_code(file_type: FileType, mode: Option<libc::mode_t>, broken: bool) -> &'static [u8] {
    match file_type {
        FileType::Directory => b"\x1b[01;34m",
        FileType::Symlink => {
            if broken {
                b"\x1b[40;31;01m"
            } else {
                b"\x1b[01;36m"
            }
        }
        FileType::Fifo => b"\x1b[40;33m",
        FileType::Socket => b"\x1b[01;35m",
        FileType::Char | FileType::Block => b"\x1b[40;33;01m",
        FileType::File => {
            if mode.is_some_and(|m| m & 0o111 != 0) {
                b"\x1b[01;32m"
            } else {
                b"\x1b[00m"
            }
        }
        FileType::Unknown => b"\x1b[00m",
    }
}

fn write_padded_u64(out: &mut Output, value: u64, width: usize) -> io::Result<()> {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    let mut n = value;
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let digits = buf.len() - i;
    for _ in digits..width {
        out.write_byte(b' ')?;
    }
    out.write(&buf[i..])
}

fn write_u64(out: &mut Output, value: u64) -> io::Result<()> {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    let mut n = value;
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.write(&buf[i..])
}

fn write_human_size(out: &mut Output, size: u64) -> io::Result<()> {
    let text = if size < 1024 {
        size.to_string()
    } else {
        const UNITS: [char; 5] = ['K', 'M', 'G', 'T', 'P'];
        let mut value = size as f64;
        let mut unit = 0usize;
        while value >= 1024.0 && unit + 1 < UNITS.len() {
            value /= 1024.0;
            unit += 1;
        }
        if value < 10.0 {
            format!("{value:.1}{}", UNITS[unit])
        } else {
            format!("{value:.0}{}", UNITS[unit])
        }
    };
    let width = 4usize;
    for _ in text.len()..width {
        out.write_byte(b' ')?;
    }
    out.write(text.as_bytes())
}
