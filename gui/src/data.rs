//! Saved settings, move history and a read-only look at the libraries.
use std::{fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

pub const LABELS: [&str; 8] = ["Incoming folder", "Movies folder", "Turkish series folder", "Other series folder", "Waiting time in seconds",
    "Emby server address (optional), e.g. http://localhost:8096", "Emby API key", "TMDb API key (optional)"];
const DEFAULTS: [&str; 5] = [r"F:\Incoming", r"F:\Download here\mm", r"F:\Download here\tv", r"F:\Download here\mtv", "60"];

fn settings_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MediaFlow").join("settings.txt")
}

pub fn first_run() -> bool { !settings_file().exists() }

/// Whether 7-Zip and FFprobe can be found. Both are optional.
pub fn tools() -> (bool, bool) {
    let runs = |program: &str, flag: &str| {
        crate::system::hidden(&mut std::process::Command::new(program)).arg(flag).output().is_ok()
    };
    let zip = Path::new(r"C:\Program Files\7-Zip\7z.exe").exists() || runs("7z", "i");
    (zip, runs("ffprobe", "-version"))
}

fn categories_file() -> PathBuf { settings_file().with_file_name("categories.txt") }

/// (true for series, folder)
pub fn load_categories() -> Vec<(bool, PathBuf)> {
    fs::read_to_string(categories_file()).unwrap_or_default().lines()
        .filter_map(|l| l.split_once('=')).map(|(kind, path)| (kind == "series", PathBuf::from(path))).collect()
}

pub fn save_categories(categories: &[(bool, PathBuf)]) -> Result<(), String> {
    let text: String = categories.iter()
        .map(|(series, p)| format!("{}={}\n", if *series { "series" } else { "movies" }, p.display())).collect();
    let file = categories_file();
    if let Some(dir) = file.parent() { fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    fs::write(file, text).map_err(|e| e.to_string())
}

pub fn add_category(series: bool, folder: PathBuf) -> Result<(), String> {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let mut all = load_categories();
    let new = lower(&folder);
    let mut others: Vec<PathBuf> = load_settings()[..4].iter().map(PathBuf::from).collect();
    others.extend(all.iter().map(|c| c.1.clone()));
    if others.iter().map(|o| lower(o)).any(|o| new.starts_with(&o) || o.starts_with(&new)) {
        return Err("That folder overlaps one already in use.".into());
    }
    all.push((series, folder));
    save_categories(&all)
}

pub fn load_settings() -> Vec<String> {
    let text = fs::read_to_string(settings_file()).unwrap_or_default();
    let lines: Vec<String> = text.lines().map(String::from).collect();
    if lines.len() == 5 { lines } else { DEFAULTS.iter().map(|s| s.to_string()).collect() }
}

pub fn save_settings(fields: &[String]) -> Result<(), String> {
    let v: Vec<&str> = fields.iter().map(|f| f.trim().trim_matches('"')).collect();
    for i in 0..4 {
        if !Path::new(v[i]).is_absolute() || !Path::new(v[i]).is_dir() { return Err(format!("{}: folder not found", LABELS[i])); }
        // Nested folders could make the watcher move files that are already in a library.
        for j in 0..4 {
            if i != j && Path::new(&v[i].to_lowercase()).starts_with(v[j].to_lowercase()) {
                return Err(format!("{} must not be the same as or inside {}", LABELS[i], LABELS[j]));
            }
        }
    }
    if !v[4].parse::<u64>().map_or(false, |s| (60..=3600).contains(&s)) { return Err("Waiting time must be 60 to 3600".into()); }
    let file = settings_file();
    if let Some(dir) = file.parent() { fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    fs::write(&file, v.join("\n")).map_err(|e| e.to_string())
}

/// Appends to mediaflow.log, keeping one older file once it passes 1 MB.
/// False records only the engine's move, review and failure events.
pub static LOG_ALL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn write_log(line: &str) {
    if !LOG_ALL.load(std::sync::atomic::Ordering::Relaxed) && !line.starts_with("@event") { return; }
    let file = settings_file().with_file_name("mediaflow.log");
    if fs::metadata(&file).map_or(false, |m| m.len() > 1_000_000) {
        let _ = fs::rename(&file, file.with_extension("old.log"));
    }
    if let Some(dir) = file.parent() { let _ = fs::create_dir_all(dir); }
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = std::io::Write::write_fmt(&mut f, format_args!("{seconds} {line}\n"));
    }
}

/// Past moves, newest first.
pub fn load_history() -> Vec<String> {
    let runs_dir = Path::new(&load_settings()[0]).join(".mediaflow").join("runs");
    let mut runs: Vec<PathBuf> = fs::read_dir(runs_dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    runs.sort();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let mut lines = Vec::new();
    for run in runs.iter().rev() {
        let Some(stamp) = run.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u128>().ok()) else { continue };
        let minutes = now.saturating_sub(stamp) / 60_000;
        let age = if minutes < 60 { format!("{minutes} min ago") }
            else if minutes < 2880 { format!("{} h ago", minutes / 60) }
            else { format!("{} days ago", minutes / 1440) };
        let undone = run.extension().map_or(false, |e| e == "undone");
        for line in fs::read_to_string(run).unwrap_or_default().lines().rev() {
            let Some((from, to)) = line.split_once('\t') else { continue };
            let name = Path::new(from).file_name().unwrap_or_default().to_string_lossy();
            let state = if undone { "undone" } else if Path::new(to).exists() { "moved" } else { "not at destination" };
            lines.push(format!("{age} | {state} | {name} -> {to} | {from}"));
        }
    }
    lines
}

/// Recent failed operations from the log, newest first.
pub fn load_problems() -> Vec<String> {
    let text = fs::read_to_string(settings_file().with_file_name("mediaflow.log")).unwrap_or_default();
    text.lines().rev().filter_map(|l| {
        let (path, why) = l.split_once("@event\tfailed\t")?.1.split_once('\t')?;
        Some(format!("{path}: {why}"))
    }).take(10).collect()
}

/// Video files of one series, in the folder itself and one level down.
pub fn episodes(folder: &Path) -> Vec<String> {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut found = Vec::new();
    for item in list(folder) {
        if item.is_dir() {
            found.extend(list(&item).iter().filter(|p| is_video(p)).map(|p| format!("{} / {}", name(&item), name(p))));
        } else if is_video(&item) {
            found.push(name(&item));
        }
    }
    found.sort();
    found
}

pub struct Series { pub name: String, pub path: PathBuf, pub turkish: bool, pub seasons: usize, pub episodes: usize }

#[derive(Default)]
pub struct Library { pub movies: usize, pub series: Vec<Series>, pub problem: Option<String> }

fn is_video(p: &Path) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    ["mkv","mp4","avi","mov","wmv","m4v","ts","mpg","mpeg","webm"].contains(&ext.as_str())
}

fn list(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

pub fn scan(settings: &[String]) -> Library {
    let mut library = Library::default();
    if let Some(missing) = settings[1..4].iter().find(|d| !Path::new(d).is_dir()) {
        library.problem = Some(format!("Cannot find {missing}"));
    }
    library.movies = list(Path::new(&settings[1])).iter().filter(|p| p.is_dir() || is_video(p)).count();
    for (series, path) in load_categories() {
        if !series { library.movies += list(&path).iter().filter(|p| p.is_dir() || is_video(p)).count(); }
    }
    let mut roots = vec![(PathBuf::from(&settings[2]), true, String::new()), (PathBuf::from(&settings[3]), false, String::new())];
    roots.extend(load_categories().into_iter().filter(|c| c.0).map(|(_, p)| {
        let tag = format!("  [{}]", p.file_name().unwrap_or_default().to_string_lossy());
        (p, false, tag)
    }));
    for (root, turkish, tag) in roots {
        for folder in list(&root).into_iter().filter(|p| p.is_dir()) {
            let (mut seasons, mut episodes) = (0, 0);
            for item in list(&folder) {
                if item.is_dir() {
                    seasons += 1;
                    episodes += list(&item).iter().filter(|p| is_video(p)).count();
                } else if is_video(&item) {
                    episodes += 1;
                }
            }
            let name = format!("{}{tag}", folder.file_name().unwrap_or_default().to_string_lossy());
            library.series.push(Series { name, path: folder, turkish, seasons, episodes });
        }
    }
    library.series.sort_by_key(|s| s.name.to_lowercase());
    library
}
