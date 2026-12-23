use std::cell::RefCell;
use std::cmp::Ordering as CmpOrdering;
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use super::RunResult;
use crate::cli::{ColorMode, Config, SortMode};
use crate::render::{NameStyle, Output};
use crate::sys::{self, DirReader, Entry, FileType};

const DIRECTORY_BUFFER: usize = 64 * 1024;
const PARALLEL_MIN_ENTRIES: usize = 32;

pub(super) fn run(cfg: Config) -> io::Result<RunResult> {
    let color = match cfg.color {
        ColorMode::Auto => sys::is_tty(libc::STDOUT_FILENO),
        ColorMode::Always => true,
        ColorMode::Never => false,
    };
    let jobs = cfg.jobs.max(1);

    let mut walker = Walker {
        cfg,
        out: Output::new(color),
        color,
        permits: AtomicUsize::new(jobs.saturating_sub(1)),
    };

    let result = walker.walk_root();
    let flush_result = walker.out.flush();
    let outcome = result?;
    flush_result?;
    Ok(outcome)
}

#[derive(Default)]
struct Counts {
    dirs: u64,
    files: u64,
}

enum Child {
    None,
    Node(Box<DirNode>),
    OpenError,
}

struct Item {
    entry: Entry,
    file_type: FileType,
    effective_type: FileType,
    /// Present only for symlinks and entries that were statted, so a plain
    /// listing neither sorts nor retains an unused `libc::stat` per entry.
    details: Option<Box<Details>>,
    child: Child,
}

#[derive(Default)]
struct Details {
    stat: Option<libc::stat>,
    target: Option<Vec<u8>>,
    target_type: Option<FileType>,
    target_mode: Option<libc::mode_t>,
    broken: bool,
}

struct DirNode {
    arena: Vec<u8>,
    items: Vec<Item>,
}

struct Walker {
    cfg: Config,
    out: Output,
    color: bool,
    permits: AtomicUsize,
}

impl Walker {
    fn walk_root(&mut self) -> io::Result<RunResult> {
        let root = self.cfg.root.clone();
        let root_stat = sys::stat_path(&root, false).ok();
        let root_type = root_stat
            .as_ref()
            .map(|st| FileType::from_mode(st.st_mode))
            .unwrap_or(FileType::Directory);

        match DirReader::open(&root) {
            Ok(reader) => {
                self.write_root_line(&root, root_type, root_stat.as_ref(), true)?;
                let node = scan_dir(reader, 0, &self.cfg, self.color, &self.permits)?;
                let root_has_entries = !node.items.is_empty();
                let path = if self.cfg.full_path {
                    root.as_path()
                } else {
                    Path::new("")
                };
                let mut prefix = Vec::new();
                let mut counts = Counts::default();
                self.render_dir(&node, path, &mut prefix, &mut counts)?;
                self.write_report(root_has_entries, &counts)?;
                Ok(RunResult { had_error: false })
            }
            Err(_) => {
                let root_exists = root_stat.is_some();
                self.write_root_line(&root, root_type, root_stat.as_ref(), false)?;
                self.out.write(b"  [error opening dir]\n")?;
                let counts = Counts {
                    dirs: 0,
                    files: u64::from(root_exists),
                };
                self.write_report(false, &counts)?;
                Ok(RunResult {
                    had_error: !root_exists,
                })
            }
        }
    }

    fn write_root_line(
        &mut self,
        path: &Path,
        file_type: FileType,
        stat: Option<&libc::stat>,
        newline: bool,
    ) -> io::Result<()> {
        if let Some(st) = stat {
            if let Some(size_mode) = self.cfg.size {
                self.out.write_size(st.st_size as u64, size_mode)?;
            }
            self.out.write_name(
                path.as_os_str().as_bytes(),
                file_type,
                Some(st.st_mode),
                NameStyle {
                    classify: self.cfg.classify,
                    broken: false,
                    root: true,
                    dirs_only: self.cfg.dirs_only,
                    target_type: None,
                    target_mode: None,
                },
                None,
            )?;
        } else {
            self.out.write(path.as_os_str().as_bytes())?;
        }
        if newline {
            self.out.write_byte(b'\n')?;
        }
        Ok(())
    }

    fn render_dir(
        &mut self,
        node: &DirNode,
        path: &Path,
        prefix: &mut Vec<u8>,
        counts: &mut Counts,
    ) -> io::Result<()> {
        let no_details = Details::default();
        let last = node.items.len().saturating_sub(1);
        for (index, item) in node.items.iter().enumerate() {
            let details = item.details.as_deref().unwrap_or(&no_details);
            let name = sys::entry_name(&node.arena, &item.entry);
            let is_last = index == last;

            if !self.cfg.no_indent {
                self.out.write(prefix)?;
                if is_last {
                    self.out.write("└── ".as_bytes())?;
                } else {
                    self.out.write("├── ".as_bytes())?;
                }
            }

            if let Some(size_mode) = self.cfg.size {
                let size = details
                    .stat
                    .as_ref()
                    .map(|st| st.st_size as u64)
                    .unwrap_or(0);
                self.out.write_size(size, size_mode)?;
            }

            let child_path = if self.cfg.full_path {
                Some(path.join(OsStr::from_bytes(name)))
            } else {
                None
            };
            let display_name = child_path
                .as_ref()
                .map(|p| p.as_os_str().as_bytes())
                .unwrap_or(name);
            self.out.write_name(
                display_name,
                item.file_type,
                details.stat.as_ref().map(|st| st.st_mode),
                NameStyle {
                    classify: self.cfg.classify,
                    broken: details.broken,
                    root: false,
                    dirs_only: self.cfg.dirs_only,
                    target_type: details.target_type,
                    target_mode: details.target_mode,
                },
                details.target.as_deref(),
            )?;

            if item.effective_type.is_dir() {
                counts.dirs += 1;
                match &item.child {
                    Child::Node(child) => {
                        self.out.write_byte(b'\n')?;
                        let prefix_len = prefix.len();
                        if !self.cfg.no_indent {
                            if is_last {
                                prefix.extend_from_slice(b"    ");
                            } else {
                                prefix.extend_from_slice("│\u{a0}\u{a0} ".as_bytes());
                            }
                        }
                        let next_path = child_path.as_deref().unwrap_or(path);
                        self.render_dir(child, next_path, prefix, counts)?;
                        prefix.truncate(prefix_len);
                    }
                    Child::OpenError => {
                        self.out.write(b"  [error opening dir]\n")?;
                    }
                    Child::None => {
                        self.out.write_byte(b'\n')?;
                    }
                }
            } else {
                counts.files += 1;
                self.out.write_byte(b'\n')?;
            }
        }
        Ok(())
    }

    fn write_report(&mut self, root_has_entries: bool, counts: &Counts) -> io::Result<()> {
        if !self.cfg.report {
            return Ok(());
        }
        let dirs = counts.dirs + if root_has_entries { 1 } else { 0 };
        self.out
            .write_summary(dirs, counts.files, self.cfg.dirs_only)
    }
}

thread_local! {
    /// Reuse one directory buffer per worker instead of allocating 64 KiB for
    /// every directory in a large hierarchy.
    static SCRATCH: RefCell<Vec<u8>> = RefCell::new(vec![0u8; DIRECTORY_BUFFER]);
}

fn scan_children_inline(
    items: &mut [Item],
    reader: &DirReader,
    arena: &[u8],
    depth: usize,
    cfg: &Config,
    color: bool,
    permits: &AtomicUsize,
) -> io::Result<()> {
    for item in items {
        if !item.effective_type.is_dir() || item.file_type == FileType::Symlink {
            continue;
        }
        let can_descend = cfg.max_depth.is_none_or(|max_depth| depth + 1 < max_depth);
        if !can_descend {
            continue;
        }
        let name_nul = sys::entry_name_with_nul(arena, &item.entry);
        match DirReader::open_at(reader.fd(), name_nul) {
            Ok(child) => {
                let child_node = scan_dir(child, depth + 1, cfg, color, permits)?;
                item.child = Child::Node(Box::new(child_node));
            }
            Err(_) => item.child = Child::OpenError,
        }
    }
    Ok(())
}

fn scan_dir(
    mut reader: DirReader,
    depth: usize,
    cfg: &Config,
    color: bool,
    permits: &AtomicUsize,
) -> io::Result<DirNode> {
    let mut arena = Vec::with_capacity(1024);
    let mut entries = Vec::new();
    SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        reader.read_entries(&mut scratch, &mut arena, &mut entries, cfg.all)
    })?;

    let mut items = Vec::with_capacity(entries.len());
    for entry in &entries {
        let name_nul = sys::entry_name_with_nul(&arena, entry);
        let file_type = match sys::resolve_type(reader.fd(), name_nul, entry.dtype) {
            Ok(file_type) => file_type,
            Err(_) => FileType::Unknown,
        };

        // A child symlink is displayed as a symlink, but upstream sorts it,
        // filters it under -d, and counts it by the type it points at.
        let target_stat = if file_type == FileType::Symlink {
            sys::stat_at(reader.fd(), name_nul, true).ok()
        } else {
            None
        };
        let target_type = target_stat
            .as_ref()
            .map(|st| FileType::from_mode(st.st_mode));
        let effective_type = target_type.unwrap_or(file_type);

        if cfg.dirs_only && !effective_type.is_dir() {
            continue;
        }

        let needs_stat =
            cfg.size.is_some() || ((cfg.classify || color) && file_type == FileType::File);
        let stat = if needs_stat {
            sys::stat_at(reader.fd(), name_nul, false).ok()
        } else {
            None
        };

        let target = if file_type == FileType::Symlink {
            sys::read_link(reader.fd(), name_nul).ok()
        } else {
            None
        };

        let details = if file_type == FileType::Symlink || stat.is_some() {
            Some(Box::new(Details {
                stat,
                target,
                target_type,
                target_mode: target_stat.as_ref().map(|st| st.st_mode),
                broken: file_type == FileType::Symlink && target_stat.is_none(),
            }))
        } else {
            None
        };

        items.push(Item {
            entry: *entry,
            file_type,
            effective_type,
            details,
            child: Child::None,
        });
    }

    sort_items(&mut items, &arena, cfg);

    if items.len() < PARALLEL_MIN_ENTRIES || permits.load(Ordering::Relaxed) == 0 {
        scan_children_inline(&mut items, &reader, &arena, depth, cfg, color, permits)?;
        return Ok(DirNode { arena, items });
    }

    thread::scope(|scope| -> io::Result<DirNode> {
        let mut handles = Vec::new();

        for (index, item) in items.iter_mut().enumerate() {
            if !item.effective_type.is_dir() || item.file_type == FileType::Symlink {
                continue;
            }
            let can_descend = cfg.max_depth.is_none_or(|max_depth| depth + 1 < max_depth);
            if !can_descend {
                continue;
            }

            let name_nul = sys::entry_name_with_nul(&arena, &item.entry);
            match DirReader::open_at(reader.fd(), name_nul) {
                Ok(child) => {
                    if take_permit(permits) {
                        handles.push((
                            index,
                            scope.spawn(move || {
                                let result = scan_dir(child, depth + 1, cfg, color, permits);
                                permits.fetch_add(1, Ordering::Relaxed);
                                result
                            }),
                        ));
                    } else {
                        let child_node = scan_dir(child, depth + 1, cfg, color, permits)?;
                        item.child = Child::Node(Box::new(child_node));
                    }
                }
                Err(_) => item.child = Child::OpenError,
            }
        }

        for (index, handle) in handles {
            let child = handle
                .join()
                .map_err(|_| io::Error::other("worker thread panicked"))??;
            items[index].child = Child::Node(Box::new(child));
        }

        Ok(DirNode { arena, items })
    })
}

fn take_permit(permits: &AtomicUsize) -> bool {
    let mut available = permits.load(Ordering::Relaxed);
    loop {
        if available == 0 {
            return false;
        }
        match permits.compare_exchange_weak(
            available,
            available - 1,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return true,
            Err(current) => available = current,
        }
    }
}

fn compare_items(a: &Item, b: &Item, arena: &[u8], cfg: &Config) -> CmpOrdering {
    if cfg.dirs_first && a.effective_type.is_dir() != b.effective_type.is_dir() {
        // Upstream's dirsfirst() groups directories before applying the
        // reversible name sort; -r must not move the groups themselves.
        return if a.effective_type.is_dir() {
            CmpOrdering::Less
        } else {
            CmpOrdering::Greater
        };
    }
    let ordering = sys::entry_name(arena, &a.entry).cmp(sys::entry_name(arena, &b.entry));
    if cfg.reverse {
        ordering.reverse()
    } else {
        ordering
    }
}

fn sort_items(items: &mut [Item], arena: &[u8], cfg: &Config) {
    match cfg.sort {
        SortMode::None => {
            // Upstream tree's -U disables sorting entirely; -r has no effect.
        }
        SortMode::Name => {
            items.sort_unstable_by(|a, b| compare_items(a, b, arena, cfg));
        }
    }
}
