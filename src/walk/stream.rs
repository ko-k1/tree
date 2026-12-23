use std::cmp::Ordering;
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::RunResult;
use crate::cli::{ColorMode, Config, SortMode};
use crate::render::{NameStyle, Output};
use crate::sys::{self, DirReader, Entry, FileType};

const DIRECTORY_BUFFER: usize = 64 * 1024;

pub(super) fn run(cfg: Config) -> io::Result<RunResult> {
    let color = match cfg.color {
        ColorMode::Auto => sys::is_tty(libc::STDOUT_FILENO),
        ColorMode::Always => true,
        ColorMode::Never => false,
    };

    let mut walker = Walker {
        cfg,
        out: Output::new(color),
        color,
        scratch: vec![0u8; DIRECTORY_BUFFER],
        dirs: 0,
        files: 0,
        seen_entry: false,
    };

    let result = walker.walk_root();
    let flush_result = walker.out.flush();
    let outcome = result?;
    flush_result?;
    Ok(outcome)
}

struct Item {
    entry: Entry,
    file_type: FileType,
    effective_type: FileType,
    /// Present only for symlinks and entries that were statted, so sorting a
    /// plain listing does not move an unused `libc::stat` per entry.
    details: Option<Box<Details>>,
}

#[derive(Default)]
struct Details {
    stat: Option<libc::stat>,
    target: Option<Vec<u8>>,
    target_type: Option<FileType>,
    target_mode: Option<libc::mode_t>,
    broken: bool,
}

struct Walker {
    cfg: Config,
    out: Output,
    color: bool,
    scratch: Vec<u8>,
    dirs: u64,
    files: u64,
    seen_entry: bool,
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
            Ok(mut root_reader) => {
                self.write_root_line(&root, root_type, root_stat.as_ref(), true)?;
                let path = if self.cfg.full_path {
                    root.as_path()
                } else {
                    Path::new("")
                };
                let mut prefix = Vec::new();
                self.walk_dir(&mut root_reader, path, 0, &mut prefix)?;
                self.write_report()?;
                Ok(RunResult { had_error: false })
            }
            Err(_) => {
                let root_exists = root_stat.is_some();
                self.write_root_line(&root, root_type, root_stat.as_ref(), false)?;
                self.out.write(b"  [error opening dir]\n")?;
                if root_exists {
                    self.files += 1;
                }
                self.write_report()?;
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

    fn walk_dir(
        &mut self,
        reader: &mut DirReader,
        path: &Path,
        depth: usize,
        prefix: &mut Vec<u8>,
    ) -> io::Result<()> {
        let mut arena = Vec::with_capacity(1024);
        let mut entries = Vec::new();
        reader.read_entries(&mut self.scratch, &mut arena, &mut entries, self.cfg.all)?;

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

            if self.cfg.dirs_only && !effective_type.is_dir() {
                continue;
            }

            let needs_stat = self.cfg.size.is_some()
                || ((self.cfg.classify || self.color) && file_type == FileType::File);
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
            });
        }

        sort_items(&mut items, &arena, &self.cfg);

        let no_details = Details::default();
        let last = items.len().saturating_sub(1);
        for (index, item) in items.iter().enumerate() {
            self.seen_entry = true;
            let details = item.details.as_deref().unwrap_or(&no_details);
            let name = sys::entry_name(&arena, &item.entry);
            let name_nul = sys::entry_name_with_nul(&arena, &item.entry);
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
                self.dirs += 1;
                if item.file_type == FileType::Symlink {
                    // Upstream counts a symlink-to-directory as a directory
                    // but does not descend through it.
                    self.out.write_byte(b'\n')?;
                    continue;
                }
                let can_descend = self
                    .cfg
                    .max_depth
                    .is_none_or(|max_depth| depth + 1 < max_depth);
                if can_descend {
                    match DirReader::open_at(reader.fd(), name_nul) {
                        Ok(mut child) => {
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
                            self.walk_dir(&mut child, next_path, depth + 1, prefix)?;
                            prefix.truncate(prefix_len);
                        }
                        Err(_) => {
                            self.out.write(b"  [error opening dir]\n")?;
                        }
                    }
                } else {
                    self.out.write_byte(b'\n')?;
                }
            } else {
                self.files += 1;
                self.out.write_byte(b'\n')?;
            }
        }

        Ok(())
    }

    fn write_report(&mut self) -> io::Result<()> {
        if !self.cfg.report {
            return Ok(());
        }
        let dirs = self.dirs + if self.seen_entry { 1 } else { 0 };
        self.out.write_summary(dirs, self.files, self.cfg.dirs_only)
    }
}

fn compare_items(a: &Item, b: &Item, arena: &[u8], cfg: &Config) -> Ordering {
    if cfg.dirs_first && a.effective_type.is_dir() != b.effective_type.is_dir() {
        // Upstream's dirsfirst() groups directories before applying the
        // reversible name sort; -r must not move the groups themselves.
        return if a.effective_type.is_dir() {
            Ordering::Less
        } else {
            Ordering::Greater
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
