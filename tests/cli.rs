use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_tree");

struct TempTree(PathBuf);

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> TempTree {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("tree-rs-test-{}-{unique}", std::process::id()));
    fs::create_dir_all(root.join("alpha/sub")).unwrap();
    fs::create_dir_all(root.join("beta")).unwrap();
    fs::create_dir_all(root.join(".hidden_dir")).unwrap();
    fs::write(root.join("a.txt"), "x").unwrap();
    fs::write(root.join("alpha/b.txt"), "y").unwrap();
    fs::write(root.join("alpha/sub/c.txt"), "z").unwrap();
    fs::write(root.join(".hidden"), "h").unwrap();
    fs::write(root.join("run.sh"), "#!/bin/sh\n").unwrap();
    let mut perms = fs::metadata(root.join("run.sh")).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(root.join("run.sh"), perms).unwrap();
    symlink("a.txt", root.join("link")).unwrap();
    let fifo = root.join("pipe");
    let fifo_c = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
    let rc = unsafe { libc::mkfifo(fifo_c.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo failed: {}", std::io::Error::last_os_error());
    TempTree(root)
}

fn parallel_fixture() -> TempTree {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tree-rs-parallel-test-{}-{unique}",
        std::process::id()
    ));
    for dir_index in 0..40 {
        let dir = root.join(format!("d{dir_index:02}"));
        fs::create_dir_all(&dir).unwrap();
        for file_index in 0..4 {
            fs::write(dir.join(format!("f{file_index}.txt")), "x").unwrap();
        }
    }
    TempTree(root)
}

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .current_dir(root)
        .args(args)
        .output()
        .expect("failed to run tree binary")
}

fn run_stdout(root: &Path, args: &[&str]) -> String {
    let output = run(root, args);
    assert!(
        output.status.success(),
        "tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("fixture output is UTF-8")
}

const DEFAULT_TREE: &str = "\
.\n\
├── a.txt\n\
├── alpha\n\
│\u{a0}\u{a0} ├── b.txt\n\
│\u{a0}\u{a0} └── sub\n\
│\u{a0}\u{a0}     └── c.txt\n\
├── beta\n\
├── link -> a.txt\n\
├── pipe\n\
└── run.sh\n";

const DEFAULT_REPORT: &str = "4 directories, 6 files\n";

#[test]
fn default_tree_matches_reference_shape() {
    let fixture = fixture();
    assert_eq!(
        run_stdout(&fixture.0, &["-n", "."]),
        format!("{DEFAULT_TREE}\n{DEFAULT_REPORT}")
    );
}

#[test]
fn noreport_omits_summary() {
    let fixture = fixture();
    assert_eq!(
        run_stdout(&fixture.0, &["-n", "--noreport", "."]),
        DEFAULT_TREE
    );
}

#[test]
fn all_includes_hidden_entries() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "-a", "--noreport", "."]);
    assert!(output.contains(".hidden_dir"));
    assert!(output.contains("├── .hidden\n"));
}

#[test]
fn depth_limit_stops_descending() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "-L", "1", "--noreport", "."]);
    assert!(output.contains("├── alpha\n"));
    assert!(!output.contains("b.txt"));
    assert!(!output.contains("c.txt"));
}

#[test]
fn dirs_only_hides_files() {
    let fixture = fixture();
    assert_eq!(
        run_stdout(&fixture.0, &["-n", "-d", "."]),
        "\
.\n\
├── alpha\n\
│\u{a0}\u{a0} └── sub\n\
└── beta\n\
\n\
4 directories\n"
    );
}

#[test]
fn no_indent_removes_connectors() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "-i", "--noreport", "."]);
    assert!(output.starts_with(".\na.txt\nalpha\nb.txt\n"));
    assert!(!output.contains('├'));
    assert!(!output.contains('└'));
}

#[test]
fn full_path_prefixes_entries() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "-f", "--noreport", "."]);
    assert!(output.contains("├── ./alpha\n"));
    assert!(output.contains("./alpha/b.txt"));
    assert!(output.contains("./alpha/sub/c.txt"));
}

#[test]
fn classify_appends_type_suffixes() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "-F", "--noreport", "."]);
    assert!(output.starts_with("./\n"));
    assert!(output.contains("├── alpha/\n"));
    assert!(output.contains("pipe|\n"));
    assert!(output.contains("run.sh*\n"));
    assert!(output.contains("link -> a.txt\n"));
}

#[test]
fn symlink_target_is_displayed() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "--noreport", "."]);
    assert!(output.contains("link -> a.txt"));
}

#[test]
fn symlink_to_directory_uses_target_type() {
    let fixture = fixture();
    symlink("alpha", fixture.0.join("linkdir")).unwrap();

    let listed = run_stdout(&fixture.0, &["-n", "-F", "--noreport", "."]);
    assert!(listed.contains("linkdir -> alpha/\n"));

    let dirs = run_stdout(&fixture.0, &["-n", "-d", "."]);
    assert!(dirs.contains("linkdir -> alpha\n"));
    assert!(dirs.ends_with("5 directories\n"));

    let colored = run_stdout(&fixture.0, &["-n", "-C", "--noreport", "."]);
    assert!(colored.contains("\x1b[01;36mlinkdir\x1b[0m -> \x1b[01;34malpha\x1b[0m"));
}

#[test]
fn root_symlink_uses_link_metadata_and_suffix() {
    let fixture = fixture();
    symlink("alpha", fixture.0.join("linkdir")).unwrap();

    let sized = run_stdout(&fixture.0, &["-n", "-s", "-F", "--noreport", "linkdir"]);
    assert!(sized.starts_with("[          5]  linkdir@\n"));

    let colored = run_stdout(&fixture.0, &["-n", "-C", "-F", "--noreport", "linkdir"]);
    assert!(colored.starts_with("\x1b[01;36mlinkdir\x1b[0m@\n"));
}

#[test]
fn broken_root_symlink_counts_as_a_file() {
    let fixture = fixture();
    symlink("missing", fixture.0.join("broken")).unwrap();
    let output = run(&fixture.0, &["-n", "-s", "-F", "broken"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "[          7]  broken@  [error opening dir]\n\n0 directories, 1 file\n"
    );
}

#[test]
fn non_utf8_names_are_escaped_like_upstream() {
    let fixture = fixture();
    let name = OsStr::from_bytes(b"bad-\xff-name");
    fs::write(fixture.0.join(name), "x").unwrap();
    let output = run(&fixture.0, &["-n", "--noreport", "."]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("bad-\\377-name"));
    assert!(
        !output
            .stdout
            .windows(name.as_bytes().len())
            .any(|w| w == name.as_bytes())
    );
}

#[test]
fn non_utf8_symlink_targets_are_escaped() {
    let fixture = fixture();
    symlink(OsStr::from_bytes(b"target-\xff"), fixture.0.join("badlink")).unwrap();
    let output = run_stdout(&fixture.0, &["-n", "--noreport", "."]);
    assert!(output.contains("badlink -> target-\\377"));
}

#[test]
fn control_characters_in_names_are_escaped() {
    let fixture = fixture();
    fs::write(fixture.0.join("line\nname"), "x").unwrap();
    let output = run_stdout(&fixture.0, &["-n", "--noreport", "."]);
    assert!(output.contains("line\\012name"));
}

#[test]
fn unsorted_ignores_reverse() {
    let fixture = fixture();
    let unsorted = run_stdout(&fixture.0, &["-n", "-U", "--noreport", "."]);
    let reversed = run_stdout(&fixture.0, &["-n", "-U", "-r", "--noreport", "."]);
    assert_eq!(unsorted, reversed);
}

#[test]
fn color_output_uses_expected_codes() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-C", "--noreport", "."]);
    assert!(output.contains("\x1b[01;34malpha\x1b[0m"));
    assert!(output.contains("\x1b[01;32mrun.sh\x1b[0m"));
    assert!(output.contains("\x1b[01;36mlink\x1b[0m -> \x1b[00ma.txt\x1b[0m"));
}

#[test]
fn forced_color_wins_over_a_later_no_color_flag() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-C", "-n", "--noreport", "."]);
    assert!(output.contains("\x1b[01;34malpha\x1b[0m"));
}

#[test]
fn colored_suffix_follows_the_reset() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-C", "-F", "--noreport", "."]);
    assert!(output.contains("\x1b[01;34malpha\x1b[0m/"));
    assert!(output.contains("\x1b[40;33mpipe\x1b[0m|"));
    assert!(output.contains("\x1b[01;32mrun.sh\x1b[0m*"));
}

#[test]
fn byte_sizes_use_an_eleven_column_field() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "-s", "--noreport", "."]);
    assert!(output.contains("[          1]  a.txt"));
}

#[test]
fn human_sizes_use_the_correct_unit() {
    let fixture = fixture();
    fs::write(fixture.0.join("kib"), vec![0u8; 1024]).unwrap();
    fs::write(fixture.0.join("tenk"), vec![0u8; 10 * 1024]).unwrap();
    let output = run_stdout(&fixture.0, &["-n", "-h", "--noreport", "."]);
    assert!(output.contains("[1.0K]  kib"));
    assert!(output.contains("[ 10K]  tenk"));
}

#[test]
fn human_size_wins_over_a_later_bytes_flag() {
    let fixture = fixture();
    fs::write(fixture.0.join("kib"), vec![0u8; 1024]).unwrap();
    let output = run_stdout(&fixture.0, &["-n", "-h", "-s", "--noreport", "."]);
    assert!(output.contains("[1.0K]  kib"));
    assert!(!output.contains("[       1024]  kib"));
}

#[test]
fn missing_root_exits_two_and_prints_an_error_line() {
    let fixture = fixture();
    let missing = fixture.0.join("does-not-exist");
    let output = Command::new(BIN)
        .args(["-n", "-s", "-F", missing.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!(
            "{}  [error opening dir]\n\n0 directories, 0 files\n",
            missing.display()
        )
    );
}

#[test]
fn procfs_getdents_error_ends_the_directory_without_aborting() {
    if !Path::new("/proc/self/stat").exists() {
        return;
    }

    // A zombie task's procfs "net" directory opens successfully but
    // getdents64 returns EINVAL. Upstream's readdir path treats that as an
    // empty/end-of-directory and still succeeds.
    let mut helper = Command::new("true").spawn().expect("spawn helper process");
    let pid = helper.id();
    let path = format!("/proc/{pid}/task/{pid}/net");
    let mut zombie = false;
    for _ in 0..200 {
        let state = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| {
                stat.rsplit_once(") ")
                    .map(|(_, tail)| tail.as_bytes().first().copied())
            })
            .flatten();
        if state == Some(b'Z') {
            zombie = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if !zombie {
        let _ = helper.kill();
        let _ = helper.wait();
        panic!("helper process did not become a zombie");
    }

    let readdir_error = match fs::read_dir(&path) {
        Ok(mut entries) => entries.next().and_then(|entry| entry.err()),
        Err(error) => Some(error),
    };
    if readdir_error.is_none() {
        helper.wait().unwrap();
        return;
    }

    for extra in [&[][..], &["-j", "4"][..]] {
        let output = Command::new(BIN)
            .args(["-n", "--noreport"])
            .args(extra)
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "tree failed for {path} with {extra:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.stderr.is_empty(),
            "unexpected stderr for {path} with {extra:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            output.stdout,
            format!("{path}\n").into_bytes(),
            "unexpected output for {path} with {extra:?}"
        );
    }
    helper.wait().unwrap();
}

#[test]
fn file_root_counts_as_one_file() {
    let fixture = fixture();
    let file = fixture.0.join("a.txt");
    let output = Command::new(BIN)
        .args(["-n", file.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("  [error opening dir]"));
    assert!(stdout.contains("0 directories, 1 file"));
}

#[test]
fn dirs_only_classify_omits_directory_suffix() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "-d", "-F", "."]);
    assert!(output.starts_with(".\n"));
    assert!(!output.contains("alpha/"));
    assert!(!output.contains("sub/"));
    assert!(!output.contains("beta/"));
}

#[test]
fn dirsfirst_reverse_keeps_directories_before_files() {
    let fixture = fixture();
    let output = run_stdout(&fixture.0, &["-n", "--dirsfirst", "-r", "--noreport", "."]);
    assert!(output.starts_with(".\n├── beta\n├── alpha\n"));
    assert!(output.find("alpha").unwrap() < output.find("a.txt").unwrap());
    assert!(output.contains("│\u{a0}\u{a0} ├── sub\n"));
}

#[test]
fn parallel_output_matches_sequential() {
    let fixture = parallel_fixture();
    for args in [
        &["-n", "-s", "-F", "-f"][..],
        &["-n", "-d", "-F", "--dirsfirst", "-r"][..],
        &["-n", "-L", "2"][..],
        &["-n", "-i", "-F"][..],
        &["-n", "-a", "-C", "-F"][..],
    ] {
        let sequential = run_stdout(&fixture.0, args);
        let mut parallel_args = vec!["-j", "4"];
        parallel_args.extend_from_slice(args);
        let parallel = run_stdout(&fixture.0, &parallel_args);
        assert_eq!(parallel, sequential, "args: {args:?}");
    }
}

#[test]
fn invalid_level_is_a_usage_error() {
    let output = Command::new(BIN).arg("-L").arg("0").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Invalid level"));
}
