//! Runs the real engine against throwaway folders.
use std::{fs, io::Write, path::PathBuf, process::{Command, Stdio}, time::{Duration, SystemTime}};

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let root = std::env::temp_dir().join(format!("mf-e2e-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["in", "mm", "tv", "mtv/NMD/S01"] { fs::create_dir_all(root.join(d)).unwrap(); }
        Sandbox(root)
    }
    /// Creates a file old enough not to look like an unfinished download.
    fn file(&self, path: &str, text: &str) {
        let mut f = fs::File::create(self.0.join(path)).unwrap();
        f.write_all(text.as_bytes()).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
    }
    fn has(&self, path: &str) -> bool { self.0.join(path).exists() }
    fn run(&self, flags: &[&str], answers: &str) -> (bool, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_mediaflow"))
            .args(flags).args(["in", "mm", "tv", "mtv"].map(|d| self.0.join(d)))
            .env("MEDIAFLOW_EVENTS", "1").env("APPDATA", self.0.join("data"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(answers.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn movie_and_episode_move_and_are_recorded() {
    let s = Sandbox::new("move");
    for f in ["in/Film.2020.mkv", "in/Film.2020.srt", "in/NMD.S01E02.mkv"] { s.file(f, "x"); }
    let (ok, out) = s.run(&["--apply"], "y\ny\ny\n");
    assert!(ok, "{out}");
    assert!(s.has("mm/Film (2020)/Film.2020.mkv") && s.has("mm/Film (2020)/Film.2020.srt"));
    assert!(s.has("mtv/NMD/S01/NMD.S01E02.mkv"));
    assert_eq!(out.matches("@event\tmoved\t").count(), 3, "{out}");
}

#[test]
fn preview_changes_nothing_and_new_series_needs_review() {
    let s = Sandbox::new("preview");
    for f in ["in/BCV.S01E01.mkv", "in/Film.2020.mkv", "in/Half.2021.mkv.part"] { s.file(f, "x"); }
    let (ok, out) = s.run(&[], "");
    assert!(ok, "{out}");
    assert!(s.has("in/BCV.S01E01.mkv") && s.has("in/Film.2020.mkv") && !s.has("mm/Film (2020)"));
    assert!(out.contains("@event\treview\t"), "{out}");
}

#[test]
fn a_duplicate_is_never_overwritten() {
    let s = Sandbox::new("dup");
    s.file("mtv/NMD/S01/NMD.S01E01.mkv", "old");
    s.file("in/NMD.S01E01.mkv", "new");
    // Declines both "replace" and "keep both".
    let (ok, out) = s.run(&["--apply"], "n\nn\n");
    assert!(ok, "{out}");
    assert_eq!(fs::read_to_string(s.0.join("mtv/NMD/S01/NMD.S01E01.mkv")).unwrap(), "old");
    assert!(s.has("in/NMD.S01E01.mkv"));
}

#[test]
fn a_missing_library_moves_nothing() {
    let s = Sandbox::new("missing");
    s.file("in/Film.2020.mkv", "x");
    fs::remove_dir_all(s.0.join("mm")).unwrap();
    let (ok, _) = s.run(&["--apply"], "y\n");
    assert!(!ok);
    assert!(s.has("in/Film.2020.mkv") && !s.has("mm"));
}

#[test]
fn an_unfinished_download_is_left_alone() {
    let s = Sandbox::new("partial");
    s.file("in/Film.2020.mkv", "x");
    s.file("in/Film.2020.mkv.part", "x");
    let (ok, out) = s.run(&["--apply"], "y\n");
    assert!(ok, "{out}");
    assert!(s.has("in/Film.2020.mkv") && !s.has("mm/Film (2020)"));
}

#[test]
fn an_unclear_season_goes_to_review() {
    let s = Sandbox::new("season");
    fs::create_dir_all(s.0.join("mtv/NMD/S02")).unwrap();
    s.file("in/NMD.E05.mkv", "x");
    let (ok, out) = s.run(&["--apply"], "y\n");
    assert!(ok, "{out}");
    assert!(s.has("in/NMD.E05.mkv") && out.contains("@event\treview\t"), "{out}");
}

#[test]
fn a_series_in_your_own_category_is_found() {
    let s = Sandbox::new("category");
    fs::create_dir_all(s.0.join("anime/Show/S01")).unwrap();
    fs::create_dir_all(s.0.join("data/MediaFlow")).unwrap();
    fs::write(s.0.join("data/MediaFlow/categories.txt"), format!("series={}\n", s.0.join("anime").display())).unwrap();
    s.file("in/Show.S01E01.mkv", "x");
    let (ok, out) = s.run(&["--apply"], "y\n");
    assert!(ok && s.has("anime/Show/S01/Show.S01E01.mkv"), "{out}");
}

/// Packs files with 7-Zip into Incoming. False if 7-Zip is not installed.
fn pack(s: &Sandbox, archive: &str, names: &[&str], extra: &[&str]) -> bool {
    let source = s.0.join(format!("src-{archive}"));
    fs::create_dir_all(&source).unwrap();
    for n in names { fs::write(source.join(n), "data").unwrap(); }
    let installed = PathBuf::from(r"C:\Program Files\7-Zip\7z.exe");
    let program = if installed.exists() { installed } else { "7z".into() };
    let target = s.0.join("in").join(archive);
    let made = Command::new(program).arg("a").args(extra).arg(&target).args(names)
        .current_dir(&source).stdout(Stdio::null()).status().map_or(false, |st| st.success());
    if made {
        let f = fs::File::options().write(true).open(&target).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
    }
    made
}

#[test]
fn archives_of_a_movie_and_of_episodes_are_filed() {
    let s = Sandbox::new("zips");
    if !pack(&s, "movie.zip", &["Film.2020.mkv", "Film.2020.srt"], &[]) { return; }
    assert!(pack(&s, "season.7z", &["NMD.S01E02.mkv", "NMD.S01E03.mkv"], &[]));
    // Two archives, each with one "extract?" and two "move?" questions.
    let (ok, out) = s.run(&["--apply"], &"y\n".repeat(6));
    assert!(ok, "{out}");
    for f in ["mm/Film (2020)/Film.2020.mkv", "mm/Film (2020)/Film.2020.srt", "mtv/NMD/S01/NMD.S01E02.mkv", "mtv/NMD/S01/NMD.S01E03.mkv"] {
        assert!(s.has(f), "{f}\n{out}");
    }
    assert!(!s.has("in/movie.zip") && !s.has("in/season.7z"), "{out}");
}

#[test]
fn a_damaged_archive_stays_put() {
    let s = Sandbox::new("damaged");
    s.file("in/Film.2020.zip", "this is not a zip file");
    let (ok, out) = s.run(&["--apply"], "\n\n");
    assert!(ok, "{out}");
    assert!(s.has("in/Film.2020.zip") && !s.has("mm/Film (2020)"), "{out}");
}

#[test]
fn a_password_archive_can_be_skipped() {
    let s = Sandbox::new("password");
    if !pack(&s, "locked.zip", &["Film.2020.mkv"], &["-psecret"]) { return; }
    // Agrees to extract, then enters no password.
    let (ok, out) = s.run(&["--apply"], "y\n\n");
    assert!(ok, "{out}");
    assert!(s.has("in/locked.zip") && !s.has("mm/Film (2020)"), "{out}");
}

#[test]
fn undo_puts_the_file_back() {
    let s = Sandbox::new("undo");
    s.file("in/Film.2020.mkv", "x");
    s.run(&["--apply"], "y\n");
    assert!(!s.has("in/Film.2020.mkv"));
    let (ok, out) = s.run(&["--undo"], "");
    assert!(ok && s.has("in/Film.2020.mkv"), "{out}");
}
