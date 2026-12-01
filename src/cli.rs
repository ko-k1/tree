use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMode {
    Name,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeMode {
    Bytes,
    Human,
}

#[derive(Debug)]
pub struct Config {
    pub root: PathBuf,
    pub all: bool,
    pub dirs_only: bool,
    pub max_depth: Option<usize>,
    pub jobs: usize,
    pub full_path: bool,
    pub no_indent: bool,
    pub color: ColorMode,
    pub report: bool,
    pub sort: SortMode,
    pub reverse: bool,
    pub dirs_first: bool,
    pub classify: bool,
    pub size: Option<SizeMode>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
            all: false,
            dirs_only: false,
            max_depth: None,
            jobs: 1,
            full_path: false,
            no_indent: false,
            color: ColorMode::Auto,
            report: true,
            sort: SortMode::Name,
            reverse: false,
            dirs_first: false,
            classify: false,
            size: None,
        }
    }
}

pub enum Action {
    Run(Config),
    Help,
    Version,
}

pub fn parse<I>(args: I) -> Result<Action, String>
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<OsString> = args.into_iter().collect();
    let mut cfg = Config::default();
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut options = true;
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        let text = arg.to_str();

        if options && text == Some("--") {
            options = false;
            i += 1;
            continue;
        }

        if options && text.is_some_and(|s| s.starts_with("--")) {
            let s = text.unwrap();
            match s {
                "--help" => return Ok(Action::Help),
                "--version" => return Ok(Action::Version),
                "--noreport" => cfg.report = false,
                "--dirsfirst" => cfg.dirs_first = true,
                "--jobs" => {
                    i += 1;
                    let value = args
                        .get(i)
                        .and_then(|v| v.to_str())
                        .ok_or_else(|| "option '--jobs' requires an argument".to_string())?;
                    cfg.jobs = parse_jobs(value)?;
                }
                "--sort" => {
                    i += 1;
                    let value = args
                        .get(i)
                        .and_then(|v| v.to_str())
                        .ok_or_else(|| "option '--sort' requires an argument".to_string())?;
                    cfg.sort = parse_sort(value)?;
                }
                "--color" => {
                    i += 1;
                    let value = args
                        .get(i)
                        .and_then(|v| v.to_str())
                        .ok_or_else(|| "option '--color' requires an argument".to_string())?;
                    cfg.color = parse_color(value)?;
                }
                _ if s.starts_with("--jobs=") => {
                    cfg.jobs = parse_jobs(&s[7..])?;
                }
                _ if s.starts_with("--sort=") => {
                    cfg.sort = parse_sort(&s[7..])?;
                }
                _ if s.starts_with("--color=") => {
                    cfg.color = parse_color(&s[8..])?;
                }
                _ => return Err(format!("unrecognized option '{s}'")),
            }
            i += 1;
            continue;
        }

        if options && text.is_some_and(|s| s.len() > 1 && s.starts_with('-')) {
            let s = text.unwrap();
            let mut j = 1;
            while j < s.len() {
                let c = s[j..].chars().next().unwrap();
                j += c.len_utf8();
                match c {
                    'a' => cfg.all = true,
                    'd' => cfg.dirs_only = true,
                    'f' => cfg.full_path = true,
                    'i' => cfg.no_indent = true,
                    'n' => {
                        // -C is a force-color request and wins over -n even
                        // when -n appears later, matching upstream.
                        if cfg.color != ColorMode::Always {
                            cfg.color = ColorMode::Never;
                        }
                    }
                    'C' => cfg.color = ColorMode::Always,
                    'F' => cfg.classify = true,
                    's' => {
                        // Upstream's -h also sets the size flag and takes
                        // precedence regardless of option order.
                        if cfg.size != Some(SizeMode::Human) {
                            cfg.size = Some(SizeMode::Bytes);
                        }
                    }
                    'h' => cfg.size = Some(SizeMode::Human),
                    'U' => cfg.sort = SortMode::None,
                    'r' => cfg.reverse = true,
                    'q' => return Err("option '-q' is not supported in this alpha".to_string()),
                    'L' => {
                        let value = if j < s.len() {
                            let value = &s[j..];
                            j = s.len();
                            value.to_string()
                        } else {
                            i += 1;
                            args.get(i)
                                .and_then(|v| v.to_str())
                                .ok_or_else(|| "option '-L' requires an argument".to_string())?
                                .to_string()
                        };
                        cfg.max_depth = Some(parse_level(&value)?);
                    }
                    'j' => {
                        let value = if j < s.len() {
                            let value = &s[j..];
                            j = s.len();
                            value.to_string()
                        } else {
                            i += 1;
                            args.get(i)
                                .and_then(|v| v.to_str())
                                .ok_or_else(|| "option '-j' requires an argument".to_string())?
                                .to_string()
                        };
                        cfg.jobs = parse_jobs(&value)?;
                    }
                    '?' => return Ok(Action::Help),
                    _ => return Err(format!("invalid option -- '{c}'")),
                }
            }
            i += 1;
            continue;
        }

        paths.push(PathBuf::from(arg));
        i += 1;
    }

    match paths.len() {
        0 => {}
        1 => cfg.root = paths.pop().unwrap(),
        _ => return Err("only one directory is supported in this alpha".to_string()),
    }

    Ok(Action::Run(cfg))
}

fn parse_sort(value: &str) -> Result<SortMode, String> {
    match value {
        "name" => Ok(SortMode::Name),
        "none" => Ok(SortMode::None),
        _ => Err(format!("invalid sort mode '{value}'")),
    }
}

fn parse_color(value: &str) -> Result<ColorMode, String> {
    match value {
        "auto" => Ok(ColorMode::Auto),
        "always" => Ok(ColorMode::Always),
        "never" => Ok(ColorMode::Never),
        _ => Err(format!("invalid color mode '{value}'")),
    }
}

fn parse_jobs(value: &str) -> Result<usize, String> {
    let jobs: usize = value
        .parse()
        .map_err(|_| "Invalid job count, must be greater than 0.".to_string())?;
    if jobs == 0 {
        return Err("Invalid job count, must be greater than 0.".to_string());
    }
    Ok(jobs)
}

fn parse_level(value: &str) -> Result<usize, String> {
    let level: usize = value
        .parse()
        .map_err(|_| "Invalid level, must be greater than 0.".to_string())?;
    if level == 0 {
        return Err("Invalid level, must be greater than 0.".to_string());
    }
    Ok(level)
}

pub fn usage() -> &'static str {
    concat!(
        "usage: tree [-acdfhinrsUCF] [-L level] [-j jobs] [--noreport] [--dirsfirst]\n",
        "       [--sort=name|none] [--color=auto|always|never] [directory]\n",
        "\n",
        "List contents of directories in a tree-like format.\n",
        "\n",
        "Listing options:\n",
        "  -a            All files are listed.\n",
        "  -d            List directories only.\n",
        "  -L level      Descend only level directories deep (level > 0).\n",
        "  -j, --jobs N  Use N worker threads (default: 1, sequential).\n",
        "  -f            Print the full path prefix for each file.\n",
        "  -i            Don't print indentation lines.\n",
        "  --noreport    Turn off file/directory count at end of tree listing.\n",
        "\n",
        "File options:\n",
        "  -s            Print the size in bytes of each file.\n",
        "  -h            Print the size in a more human readable way.\n",
        "  -F            Append '/', '=', '*' or '|' as per ls -F.\n",
        "\n",
        "Sorting options:\n",
        "  -U            Leave files unsorted.\n",
        "  -r            Reverse the order of the sort.\n",
        "  --dirsfirst   List directories before files.\n",
        "  --sort X      Select sort: name, none.\n",
        "\n",
        "Graphics options:\n",
        "  -n            Turn colorization off always.\n",
        "  -C            Turn colorization on always.\n",
        "  --color X     auto, always, or never.\n",
        "\n",
        "Miscellaneous options:\n",
        "  --help        Print this help and exit.\n",
        "  --version     Print version and exit.\n",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Action, String> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn defaults_to_dot() {
        let Action::Run(cfg) = run(&[]).unwrap() else {
            panic!()
        };
        assert_eq!(cfg.root, PathBuf::from("."));
        assert_eq!(cfg.sort, SortMode::Name);
        assert_eq!(cfg.jobs, 1);
        assert!(cfg.report);
    }

    #[test]
    fn parses_combined_short_options_and_level() {
        let Action::Run(cfg) = run(&["-an", "-L2", "src"]).unwrap() else {
            panic!()
        };
        assert!(cfg.all);
        assert_eq!(cfg.color, ColorMode::Never);
        assert_eq!(cfg.max_depth, Some(2));
        assert_eq!(cfg.root, PathBuf::from("src"));
    }

    #[test]
    fn parses_long_option_forms() {
        let Action::Run(equals) = run(&[
            "--sort=none",
            "--color=always",
            "--jobs=3",
            "--noreport",
            "--dirsfirst",
            "src",
        ])
        .unwrap() else {
            panic!()
        };
        assert_eq!(equals.sort, SortMode::None);
        assert_eq!(equals.color, ColorMode::Always);
        assert_eq!(equals.jobs, 3);
        assert!(!equals.report);
        assert!(equals.dirs_first);
        assert_eq!(equals.root, PathBuf::from("src"));

        let Action::Run(spaced) =
            run(&["--sort", "name", "--color", "never", "--jobs", "2", "src"]).unwrap()
        else {
            panic!()
        };
        assert_eq!(spaced.sort, SortMode::Name);
        assert_eq!(spaced.color, ColorMode::Never);
        assert_eq!(spaced.jobs, 2);
    }

    #[test]
    fn parses_combined_jobs() {
        let Action::Run(cfg) = run(&["-j4"]).unwrap() else {
            panic!()
        };
        assert_eq!(cfg.jobs, 4);
    }

    #[test]
    fn rejects_zero_level() {
        assert!(run(&["-L", "0"]).is_err());
    }

    #[test]
    fn rejects_zero_jobs() {
        assert!(run(&["-j", "0"]).is_err());
        assert!(run(&["--jobs=0"]).is_err());
    }

    #[test]
    fn accepts_double_dash_paths() {
        let Action::Run(cfg) = run(&["--", "-weird"]).unwrap() else {
            panic!()
        };
        assert_eq!(cfg.root, PathBuf::from("-weird"));
    }

    #[test]
    fn rejects_multiple_paths() {
        assert!(run(&["a", "b"]).is_err());
    }
}
