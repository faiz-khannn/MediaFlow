//! Dry run by default. --apply asks before each move; --undo reverses the last run.
mod archive;
mod metadata;
mod ops;
mod store;
mod watch;
use mediaflow::{normalize, parse, plan_with, Kind, Libraries, Media, Plan};
use std::{fs, io, path::{Path, PathBuf}, time::{Duration, SystemTime, UNIX_EPOCH}};

fn ask(question: &str) -> io::Result<String> {
    println!("{question}");
    let mut s = String::new();
    io::stdin().read_line(&mut s)?;
    Ok(s.trim().to_string())
}

/// Returns the series folder the user confirmed, creating it if it is new.
fn confirm_series(m: &Media, season: Option<u32>, libs: &Libraries) -> io::Result<Option<PathBuf>> {
    let root = match ask(&format!("New series '{}'. [t]urkish, [o]ther, Enter to skip", m.title))?.to_lowercase().as_str() {
        "t" => &libs.turkish,
        "o" => &libs.other,
        _ => return Ok(None),
    };
    let typed = ask(&format!("Folder name (Enter for '{}')", m.title))?;
    let name = if typed.is_empty() { m.title.clone() } else { typed };
    if name.contains(|c: char| r#"<>:"/\\|?*"#.contains(c) || c.is_control()) || name.ends_with('.') {
        println!("That folder name is not allowed.");
        return Ok(None);
    }
    let folder = root.join(name);
    if !folder.is_dir() {
        let Some(season) = season.or(ask("Season number?")?.parse().ok()) else { return Ok(None) };
        fs::create_dir_all(folder.join(format!("S{season:02}")))?;
    }
    Ok(Some(folder))
}

struct App { libs: Libraries, store: Option<store::Store>, journal: PathBuf, work: PathBuf, stamp: u128, apply: bool, auto: bool }

impl App {
    /// The series folder confirmed earlier for this file's title, if it still exists.
    fn known(&self, name: &str) -> io::Result<Option<PathBuf>> {
        let m = parse(name);
        let key = format!("{} {}", normalize(&m.title), m.year.map_or(String::new(), |y| y.to_string()));
        let Some(store) = &self.store else { return Ok(None) };
        if !matches!(m.kind, Kind::Episode { .. }) { return Ok(None); }
        let roots = [Some(self.libs.turkish.as_path()), Some(self.libs.other.as_path())];
        Ok(store.folder(&key)?.filter(|p| p.is_dir() && roots.contains(&p.parent())))
    }

    /// Plans one file and, with --apply, moves it after confirmation. True if moved.
    fn handle(&self, path: &Path, staged: bool) -> io::Result<bool> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let m = parse(&name);
        let key = format!("{} {}", normalize(&m.title), m.year.map_or(String::new(), |y| y.to_string()));
        let season = match m.kind { Kind::Episode { season, .. } => Some(season), _ => None };
        let libs = &self.libs;
        let known = match &self.store {
            Some(s) if season.is_some() => s.folder(&key)?.filter(|p| {
                p.is_dir() && [Some(libs.turkish.as_path()), Some(libs.other.as_path())].contains(&p.parent())
            }),
            _ => None,
        };
        let mut result = if path.is_dir() {
            Plan::Review("folder: not scanned yet".into())
        } else {
            plan_with(path, libs, known.as_deref())?
        };
        if self.apply && !self.auto && matches!(&result, Plan::Review(why) if why.starts_with("new series")) {
            if let Plan::Review(why) = &result { println!("REVIEW      {name}: {why}"); }
            for line in metadata::report(&m.title) { println!("{line}"); }
            if let (Some(season), Some(s)) = (season, &self.store) {
                if let Some(folder) = confirm_series(&m, season, libs)? {
                    s.remember(&key, &folder)?;
                    result = plan_with(path, libs, Some(&folder))?;
                }
            }
        }
        match result {
            Plan::Move(to) => {
                println!("WOULD MOVE  {name} -> {}", to.display());
                if !self.apply { return Ok(false); }
                // Extracted files keep old or new dates from the archive, so only downloads are checked.
                if !staged && !self.auto && ops::busy(path)? {
                    println!("WAITING     {name}: may still be downloading");
                } else if self.auto || ask("Move this file? [y/N]")?.eq_ignore_ascii_case("y") {
                    match ops::apply(path, &to, &self.journal) {
                        Ok(()) => { println!("MOVED"); return Ok(true); }
                        Err(e) => println!("FAILED      {name}: {e}"),
                    }
                }
            }
            Plan::Review(why) => println!("REVIEW      {name}: {why}"),
            Plan::Ignore => println!("WAITING     {name}"),
        }
        Ok(false)
    }

    fn archive(&self, path: &Path) -> io::Result<()> {
        if archive::is_continuation(path) { return Ok(()); }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        println!("ARCHIVE     {name}");
        if self.apply && !self.auto && ops::busy(path)? {
            println!("WAITING     {name}: may still be downloading");
            return Ok(());
        }
        let mut password = String::new();
        let entries = match archive::list(path, &password) {
            Err(e) if self.apply && !self.auto => {
                password = ask(&format!("{e}. Password (Enter to skip)"))?;
                if password.is_empty() { return Ok(()); }
                archive::list(path, &password)?
            }
            other => other?,
        };
        let media: Vec<&String> = entries.iter().filter(|e| archive::is_media(Path::new(e))).collect();
        for other in entries.iter().filter(|e| !archive::is_media(Path::new(e))) {
            println!("IGNORED     {other}");
        }
        if !self.apply {
            for e in &media { self.handle(Path::new(e.as_str()), true)?; }
            return Ok(());
        }
        // Unattended, extract only if every media file has a clear destination.
        if self.auto {
            for e in &media {
                let file = Path::new(e.as_str());
                let known = self.known(&file.file_name().unwrap_or_default().to_string_lossy())?;
                if !matches!(plan_with(file, &self.libs, known.as_deref())?, Plan::Move(_)) {
                    println!("REVIEW      {name}: {e} needs your decision");
                    return Ok(());
                }
            }
        }
        if media.is_empty() || !(self.auto || ask(&format!("Extract {} media file(s)? [y/N]", media.len()))?.eq_ignore_ascii_case("y")) {
            return Ok(());
        }
        let staging = self.work.join("staging").join(format!("{}-{name}", self.stamp));
        if let Err(e) = archive::extract(path, &staging, &password) {
            let _ = fs::remove_dir_all(&staging);
            if self.auto { return Err(e); }
            password = ask(&format!("{e}. Password (Enter to skip)"))?;
            if password.is_empty() { return Ok(()); }
            if let Err(e) = archive::extract(path, &staging, &password) {
                let _ = fs::remove_dir_all(&staging);
                return Err(e);
            }
        }
        let (mut dirs, mut moved) = (vec![staging.clone()], 0);
        while let Some(dir) = dirs.pop() {
            let mut found = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
            found.sort_by_key(|f| f.file_name());
            for f in found {
                let kind = f.file_type()?;
                if kind.is_dir() { dirs.push(f.path()); }
                else if kind.is_file() && archive::is_media(&f.path()) && self.handle(&f.path(), true)? { moved += 1; }
            }
        }
        if moved == media.len() {
            // The original archive is kept, never deleted.
            ops::apply(path, &self.work.join("processed").join(format!("{}-{name}", self.stamp)), &self.journal)?;
            println!("DONE        {name} kept in .mediaflow\\processed");
        } else if moved == 0 {
            fs::remove_dir_all(&staging)?; // only our extracted copies
        } else {
            println!("PARTLY DONE {name}: the rest is in {}", staging.display());
        }
        Ok(())
    }
}

/// Folders and waiting time saved by the window, or the defaults if none were saved.
fn settings() -> io::Result<(PathBuf, Libraries, u64)> {
    let file = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("MediaFlow").join("settings.txt"));
    let text = match file.filter(|f| f.exists()) {
        Some(f) => fs::read_to_string(f)?,
        None => "F:\\Incoming\nF:\\Download here\\mm\nF:\\Download here\\tv\nF:\\Download here\\mtv\n60".into(),
    };
    match text.lines().collect::<Vec<_>>()[..] {
        [i, m, t, o, w] if [i, m, t, o].iter().all(|p| !p.is_empty()) => Ok((
            i.into(),
            Libraries { movies: m.into(), turkish: t.into(), other: o.into() },
            w.parse().map_err(|_| io::Error::other("settings.txt has a bad waiting time"))?,
        )),
        // Never fall back to other folders when the saved ones cannot be read.
        _ => Err(io::Error::other("settings.txt is damaged: save the settings again")),
    }
}

fn main() -> io::Result<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    // Remembered series names: --names lists them, --forget NAME removes one.
    if a.first().map_or(false, |x| x == "--names" || x == "--forget") {
        let base = std::env::var_os("APPDATA").ok_or_else(|| io::Error::other("APPDATA is not set"))?;
        let store = store::Store::open(&PathBuf::from(base).join("MediaFlow").join("mediaflow.db"))?;
        if a[0] == "--forget" {
            if let Some(name) = a.get(1) { store.forget(name)?; }
        } else {
            for (name, folder) in store.names()? { println!("{name}\t{folder}"); }
        }
        return Ok(());
    }
    let watching = a.iter().any(|x| x == "--watch");
    let apply = watching || a.iter().any(|x| x == "--apply");
    let undo = a.iter().any(|x| x == "--undo");
    a.retain(|x| x != "--apply" && x != "--undo" && x != "--watch");
    let dirs: Vec<PathBuf> = a.iter().map(PathBuf::from).collect();
    let (incoming, libs, saved_wait) = match dirs.as_slice() {
        [] => settings()?,
        [i, m, t, o] => (i.clone(), Libraries { movies: m.clone(), turkish: t.clone(), other: o.clone() }, 60),
        _ => {
            eprintln!("usage: mediaflow [--apply | --watch | --undo] [INCOMING MOVIES TURKISH OTHER]");
            std::process::exit(2);
        }
    };
    let runs = incoming.join(".mediaflow").join("runs");
    if undo {
        let (done, failed) = ops::undo(&runs)?;
        println!("restored {done}, could not restore {failed}");
        return Ok(());
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    // Custom folders (testing) keep their own database, away from the real one.
    let work = incoming.join(".mediaflow");
    let data = match std::env::var_os("APPDATA") {
        Some(d) if dirs.is_empty() => PathBuf::from(d).join("MediaFlow"),
        _ => work.clone(),
    };
    let db = data.join("mediaflow.db");
    let store = if apply || db.exists() { Some(store::Store::open(&db)?) } else { None };
    let mut app = App { libs, store, journal: runs.join(format!("{stamp}.tsv")), work, stamp, apply, auto: watching };
    if watching {
        let wait = std::env::var("MEDIAFLOW_WAIT").ok().and_then(|s| s.parse().ok()).unwrap_or(saved_wait);
        let mut tracker = watch::Tracker::new(Duration::from_secs(wait));
        println!("Watching {} (Ctrl+C to stop). REVIEW items wait for --apply.", incoming.display());
        loop {
            match tracker.ready(&incoming) {
                Err(e) => println!("FAILED      cannot read Incoming: {e}"),
                Ok(items) => for path in items {
                    // One journal per item, so --undo reverses just the latest one.
                    app.stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
                    app.journal = runs.join(format!("{}.tsv", app.stamp));
                    let done = if path.is_file() && archive::is_archive(&path) {
                        app.archive(&path)
                    } else {
                        app.handle(&path, false).map(|_| ())
                    };
                    if let Err(e) = done {
                        println!("FAILED      {}: {e}", path.display());
                        let l = &app.libs;
                        if ![&l.movies, &l.turkish, &l.other].iter().all(|d| d.is_dir()) { tracker.retry(&path); }
                    }
                },
            }
            std::thread::sleep(Duration::from_secs(wait.clamp(1, 5)));
        }
    }
    for entry in fs::read_dir(&incoming)? {
        let path = entry?.path();
        if path.file_name().map_or(false, |n| n == ".mediaflow") { continue; }
        if path.is_file() && archive::is_archive(&path) {
            if let Err(e) = app.archive(&path) { println!("FAILED      {}: {e}", path.display()); }
        } else {
            app.handle(&path, false)?;
        }
    }
    Ok(())
}
