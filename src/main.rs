//! Dry run by default. --apply asks before each move; --undo reverses the last run.
mod archive;
mod metadata;
mod ops;
mod store;
mod watch;
use mediaflow::{normalize, parse, plan_with, Kind, Libraries, Media, Plan};
use std::{fs, io, path::{Path, PathBuf}, time::{Duration, SystemTime, UNIX_EPOCH}};

/// The kind of answer a question needs, so the window does not have to read its wording.
fn kind_of(question: &str) -> &'static str {
    if question.starts_with("New series '") { "category" }
    else if question.ends_with("[y/N]") { "yesno" }
    else if question.contains("Password") { "password" }
    else { "text" }
}

/// The "Rename files" switch saved by the window.
fn rename_on() -> bool {
    std::env::var_os("APPDATA")
        .and_then(|d| fs::read_to_string(PathBuf::from(d).join("MediaFlow").join("options.txt")).ok())
        .map_or(false, |t| t.contains("rename=on"))
}

/// Tells the window which step is running: 0 checking, 1 looking up, 3 moving.
fn stage(step: u8, text: &str) {
    if std::env::var_os("MEDIAFLOW_EVENTS").is_some() { println!("@stage\t{step}\t{text}"); }
}

/// A structured record for the window, on its own line.
fn event(kind: &str, path: &Path, detail: &str) {
    if std::env::var_os("MEDIAFLOW_EVENTS").is_some() { println!("@event\t{kind}\t{}\t{detail}", path.display()); }
}

fn ask(question: &str) -> io::Result<String> {
    println!("{question}");
    if std::env::var_os("MEDIAFLOW_EVENTS").is_some() { println!("@ask {}", kind_of(question)); }
    let mut s = String::new();
    io::stdin().read_line(&mut s)?;
    Ok(s.trim().to_string())
}

/// Returns the series folder the user confirmed, creating it if it is new.
fn confirm_series(m: &Media, season: Option<u32>, libs: &Libraries) -> io::Result<Option<PathBuf>> {
    let more: String = libs.more_series.iter().enumerate()
        .map(|(i, f)| format!(", [{}] {}", i + 1, f.file_name().unwrap_or_default().to_string_lossy())).collect();
    let answer = ask(&format!("New series '{}'. [t]urkish, [o]ther{more}, Enter to skip", m.title))?.to_lowercase();
    let root = match answer.as_str() {
        "t" => &libs.turkish,
        "o" => &libs.other,
        number => match number.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|n| libs.more_series.get(n)) {
            Some(folder) => folder,
            None => return Ok(None),
        },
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
        let roots = self.libs.series_roots();
        Ok(store.folder(&key)?.filter(|p| p.is_dir() && p.parent().map_or(false, |d| roots.contains(&d))))
    }

    /// Plans one file and, with --apply, moves it after confirmation. True if moved.
    fn handle(&self, path: &Path, staged: bool) -> io::Result<bool> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        stage(0, "Checking your libraries");
        let m = parse(&name);
        let key = format!("{} {}", normalize(&m.title), m.year.map_or(String::new(), |y| y.to_string()));
        let season = match m.kind { Kind::Episode { season, .. } => Some(season), _ => None };
        let libs = &self.libs;
        let known = match &self.store {
            Some(s) if season.is_some() => s.folder(&key)?.filter(|p| {
                p.is_dir() && p.parent().map_or(false, |d| libs.series_roots().contains(&d))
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
            if let (true, Kind::Episode { season, episode }) = (std::env::var_os("MEDIAFLOW_EVENTS").is_some(), &m.kind) {
                // One structured line for the window's review card.
                println!("@card\t{name}\t{}\t{}\t{episode}\t{}\t{}", m.title, season.map_or(String::new(), |s| s.to_string()),
                    libs.turkish.display(), libs.other.display());
                for (i, folder) in libs.more_series.iter().enumerate() { println!("@category\t{}\t{}", i + 1, folder.display()); }
            }
            stage(1, "Looking up the series online");
            let (lines, online) = metadata::report(&m.title);
            stage(1, "Reading the audio language");
            for line in lines { println!("{line}"); }
            let rules = std::env::var_os("APPDATA")
                .and_then(|d| fs::read_to_string(PathBuf::from(d).join("MediaFlow").join("rules.txt")).ok()).unwrap_or_default();
            println!("{}", mediaflow::suggest(&name, &metadata::audio_languages(path), online, &rules));
            if let (Some(season), Some(s)) = (season, &self.store) {
                if let Some(folder) = confirm_series(&m, season, libs)? {
                    s.remember(&key, &folder)?;
                    result = plan_with(path, libs, Some(&folder))?;
                }
            }
        }
        if self.apply && !self.auto && matches!(&result, Plan::Review(why) if why.starts_with("cannot identify")) {
            for line in metadata::movie_matches(&m.title) { println!("{line}"); }
        }
        if rename_on() {
            if let Plan::Move(dest) = &result {
                let new = mediaflow::tidy(dest);
                // The tidy name must not collide either.
                result = if new.exists() { Plan::Duplicate("duplicate: destination exists".into(), new) } else { Plan::Move(new) };
            }
        }
        if let Plan::Review(why) | Plan::Duplicate(why, _) = &result { event("review", path, why); }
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
            Plan::Duplicate(why, to) => {
                println!("REVIEW      {name}: {why}");
                // Nothing is replaced: the new copy gets a numbered name.
                if !self.apply || self.auto { return Ok(false); }
                // The existing file is either at the destination or named in the reason.
                let old = if to.exists() { Some(to.clone()) }
                    else { why.split_once(": ").map(|(_, p)| PathBuf::from(p)).filter(|p| p.is_file()) };
                if let Some(old) = old {
                    if ask("Replace the existing file? The old one is kept aside. [y/N]")?.eq_ignore_ascii_case("y") {
                        let aside = self.work.join("replaced").join(format!("{}-{}", self.stamp, old.file_name().unwrap_or_default().to_string_lossy()));
                        let done = ops::apply(&old, &aside, &self.journal).and_then(|_| {
                            ops::apply(path, &to, &self.journal).map_err(|e| { let _ = ops::apply(&aside, &old, &self.journal.with_extension("restore")); e })
                        });
                        match done {
                            Ok(()) => { println!("MOVED"); return Ok(true); }
                            Err(e) => println!("FAILED      {name}: {e}"),
                        }
                        return Ok(false);
                    }
                }
                if ask("Keep both copies? [y/N]")?.eq_ignore_ascii_case("y") {
                    let to = ops::free_name(&to);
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
        let nested = entries.iter().filter(|e| archive::is_archive(Path::new(e))).count();
        for other in entries.iter().filter(|e| !archive::is_media(Path::new(e)) && !archive::is_archive(Path::new(e))) {
            println!("IGNORED     {other}");
        }
        if !self.apply {
            for e in &media { self.handle(Path::new(e.as_str()), true)?; }
            return Ok(());
        }
        // Unattended, extract only if every media file has a clear destination.
        if self.auto {
            if nested > 0 {
                println!("REVIEW      {name}: contains another archive");
                event("review", path, "contains another archive");
                return Ok(());
            }
            for e in &media {
                let file = Path::new(e.as_str());
                let known = self.known(&file.file_name().unwrap_or_default().to_string_lossy())?;
                if !matches!(plan_with(file, &self.libs, known.as_deref())?, Plan::Move(_)) {
                    println!("REVIEW      {name}: {e} needs your decision");
                    event("review", path, "an entry needs your decision");
                    return Ok(());
                }
            }
        }
        if (media.is_empty() && nested == 0) || !(self.auto || ask(&format!("Extract {} media file(s) and {nested} inner archive(s)? [y/N]", media.len()))?.eq_ignore_ascii_case("y")) {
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
        let (mut dirs, mut moved, mut total) = (vec![(staging.clone(), 0)], 0, media.len());
        while let Some((dir, depth)) = dirs.pop() {
            let mut found = fs::read_dir(&dir)?.collect::<io::Result<Vec<_>>>()?;
            found.sort_by_key(|f| f.file_name());
            for f in found {
                let (kind, file) = (f.file_type()?, f.path());
                if kind.is_dir() { dirs.push((file, depth)); }
                else if kind.is_file() && archive::is_media(&file) {
                    if self.handle(&file, true)? { moved += 1; }
                } else if kind.is_file() && archive::is_archive(&file) && !archive::is_continuation(&file) {
                    // Two levels at most, so an archive cannot unpack itself for ever.
                    let mut out = file.clone().into_os_string();
                    out.push(".extracted");
                    let inside = if depth < 2 { archive::list(&file, &password) } else { Err(io::Error::other("nested too deeply")) };
                    match inside.and_then(|list| archive::extract(&file, Path::new(&out), &password).map(|_| list)) {
                        Ok(list) => {
                            total += list.iter().filter(|e| archive::is_media(Path::new(e))).count();
                            dirs.push((out.into(), depth + 1));
                        }
                        Err(e) => { println!("FAILED      {}: {e}", file.display()); total += 1; }
                    }
                }
            }
        }
        if moved == total && total > 0 {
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

/// Adds the folders in categories.txt ("series=path" or "movies=path").
fn add_categories(libs: &mut Libraries, incoming: &Path) -> io::Result<()> {
    let Some(data) = std::env::var_os("APPDATA") else { return Ok(()) };
    let text = fs::read_to_string(PathBuf::from(data).join("MediaFlow").join("categories.txt")).unwrap_or_default();
    for (kind, path) in text.lines().filter_map(|l| l.split_once('=')) {
        let path = PathBuf::from(path);
        // Overlapping folders could make the watcher move files that are already filed.
        let mut others = libs.series_roots();
        others.extend(libs.movie_roots());
        others.push(incoming);
        if others.iter().any(|o| path.starts_with(o) || o.starts_with(&path)) {
            return Err(io::Error::other(format!("category folder overlaps another folder: {}", path.display())));
        }
        match kind {
            "series" => libs.more_series.push(path),
            "movies" => libs.more_movies.push(path),
            _ => {}
        }
    }
    Ok(())
}

/// Folders and waiting time saved by the window, or the defaults if none were saved.
fn settings() -> io::Result<(PathBuf, Libraries, u64)> {
    let file = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("MediaFlow").join("settings.txt"));
    let text = match file.filter(|f| f.exists()) {
        Some(f) => fs::read_to_string(f)?,
        None => "F:\\Incoming\nF:\\Download here\\mm\nF:\\Download here\\tv\nF:\\Download here\\mtv\n60".into(),
    };
    match text.lines().collect::<Vec<_>>()[..] {
        [i, m, t, o, w] if [i, m, t, o].iter().all(|p| !p.is_empty()) => {
            let mut libs = Libraries { movies: m.into(), turkish: t.into(), other: o.into(), more_series: vec![], more_movies: vec![] };
            add_categories(&mut libs, Path::new(i))?;
            Ok((i.into(), libs, w.parse().map_err(|_| io::Error::other("settings.txt has a bad waiting time"))?))
        }
        // Never fall back to other folders when the saved ones cannot be read.
        _ => Err(io::Error::other("settings.txt is damaged: save the settings again")),
    }
}

/// Records every video in the libraries. An unreadable folder leaves the old index in place.
fn index(store: &store::Store, libs: &Libraries) -> io::Result<usize> {
    let mut rows = Vec::new();
    let mut roots = vec![(libs.movies.clone(), "movies"), (libs.turkish.clone(), "turkish"), (libs.other.clone(), "other")];
    roots.extend(libs.more_movies.iter().map(|p| (p.clone(), "movies")));
    roots.extend(libs.more_series.iter().map(|p| (p.clone(), "series")));
    for (root, library) in roots {
        let mut dirs = vec![(root.clone(), 0)];
        while let Some((dir, depth)) = dirs.pop() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_dir() {
                    if depth < 3 { dirs.push((path, depth + 1)); }
                } else if archive::is_media(&path) {
                    let found = parse(&entry.file_name().to_string_lossy());
                    let (season, episode) = match found.kind { Kind::Episode { season, episode } => (season, Some(episode)), _ => (None, None) };
                    rows.push((path.to_string_lossy().into_owned(), library, normalize(&found.title), season, episode));
                }
            }
        }
    }
    store.reindex(&rows)?;
    Ok(rows.len())
}

fn main() -> io::Result<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    // Remembered series names: --names lists them, --forget NAME removes one.
    if a.first().map_or(false, |x| ["--names", "--forget", "--queue", "--pause", "--cancel", "--retry", "--index", "--search", "--remember"].contains(&x.as_str())) {
        let base = std::env::var_os("APPDATA").ok_or_else(|| io::Error::other("APPDATA is not set"))?;
        let store = store::Store::open(&PathBuf::from(base).join("MediaFlow").join("mediaflow.db"))?;
        match (a[0].as_str(), a.get(1)) {
            ("--forget", Some(name)) => store.forget(name)?,
            ("--names", _) => for (name, folder) in store.names()? { println!("{name}\t{folder}"); },
            ("--queue", _) => for (path, status, detail) in store.queue()? { println!("{status}\t{path}\t{detail}"); },
            ("--pause", Some(path)) => store.queue_set(path, "paused", "")?,
            ("--cancel", Some(path)) => store.queue_set(path, "cancelled", "")?,
            ("--retry", Some(path)) => store.queue_set(path, "retry", "")?,
            ("--index", _) => println!("indexed {} files", index(&store, &settings()?.1)?),
            ("--search", Some(title)) => for line in metadata::report(title).0 { println!("{line}"); },
            ("--remember", Some(name)) => {
                // Only a folder directly inside one of the two series libraries may be remembered.
                let libs = settings()?.1;
                let folder = a.get(2).map(PathBuf::from)
                    .filter(|f| f.is_dir() && f.parent().map_or(false, |d| libs.series_roots().contains(&d)))
                    .ok_or_else(|| io::Error::other("not a folder in a series library"))?;
                store.remember(name, &folder)?;
                println!("saved");
            }
            _ => return Err(io::Error::other("this command needs a value")),
        }
        return Ok(());
    }
    let watching = a.iter().any(|x| x == "--watch");
    let apply = watching || a.iter().any(|x| x == "--apply");
    let undo = a.iter().any(|x| x == "--undo");
    a.retain(|x| x != "--apply" && x != "--undo" && x != "--watch");
    // --cleanup DAYS deletes processed archives older than that, after asking.
    let mut cleanup = None;
    if let Some(i) = a.iter().position(|x| x == "--cleanup") {
        cleanup = a.get(i + 1).and_then(|d| d.parse::<u128>().ok());
        if cleanup.is_none() { return Err(io::Error::other("--cleanup needs a number of days")); }
        a.drain(i..i + 2);
    }
    // --only PATH handles just that item in Incoming.
    let mut only = None;
    if let Some(i) = a.iter().position(|x| x == "--only") {
        only = a.get(i + 1).map(PathBuf::from);
        if only.is_none() { return Err(io::Error::other("--only needs a file")); }
        a.drain(i..i + 2);
    }
    let dirs: Vec<PathBuf> = a.iter().map(PathBuf::from).collect();
    let (incoming, libs, saved_wait) = match dirs.as_slice() {
        [] => settings()?,
        [i, m, t, o] => (i.clone(), Libraries { movies: m.clone(), turkish: t.clone(), other: o.clone(), more_series: vec![], more_movies: vec![] }, 60),
        _ => {
            eprintln!("usage: mediaflow [--apply | --watch | --undo] [INCOMING MOVIES TURKISH OTHER]");
            std::process::exit(2);
        }
    };
    let mut libs = libs;
    if !dirs.is_empty() { add_categories(&mut libs, &incoming)?; }
    let runs = incoming.join(".mediaflow").join("runs");
    if undo {
        let (done, failed) = ops::undo(&runs)?;
        println!("restored {done}, could not restore {failed}");
        return Ok(());
    }
    if let Some(days) = cleanup {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let mut old = Vec::new();
        for entry in fs::read_dir(incoming.join(".mediaflow").join("processed"))? {
            let path = entry?.path();
            // The name starts with the time the archive was processed.
            let when = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.split_once('-')).and_then(|(t, _)| t.parse::<u128>().ok());
            if when.map_or(false, |t| now.saturating_sub(t) >= days.saturating_mul(86_400_000)) {
                println!("OLD         {}", path.display());
                old.push(path);
            }
        }
        if !old.is_empty() && ask(&format!("Permanently delete {} archive(s)? [y/N]", old.len()))?.eq_ignore_ascii_case("y") {
            for path in old { fs::remove_file(path)?; }
        }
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
        if let Some(s) = &app.store {
            if let Err(e) = index(s, &app.libs) { println!("NOTE        library not indexed: {e}"); }
        }
        loop {
            // Keep the saved queue in step with Incoming and pick up retry requests.
            if let (Some(s), Ok(found)) = (&app.store, fs::read_dir(&incoming)) {
                let files: Vec<String> = found.flatten().filter(|f| f.file_name() != ".mediaflow")
                    .map(|f| f.path().to_string_lossy().into_owned()).collect();
                s.queue_sync(&files)?;
                for (path, status, _) in s.queue()? {
                    if status == "retry" {
                        tracker.retry(Path::new(&path));
                        s.queue_set(&path, "waiting", "")?;
                    }
                }
            }
            match tracker.ready(&incoming) {
                Err(e) => println!("FAILED      cannot read Incoming: {e}"),
                Ok(items) => for path in items {
                    let entry = path.to_string_lossy().into_owned();
                    if let Some(s) = &app.store {
                        if s.queue()?.iter().any(|(p, st, _)| *p == entry && (st == "paused" || st == "cancelled")) { continue; }
                    }
                    // One journal per item, so --undo reverses just the latest one.
                    app.stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
                    app.journal = runs.join(format!("{}.tsv", app.stamp));
                    let done = if path.is_file() && archive::is_archive(&path) {
                        app.archive(&path)
                    } else {
                        app.handle(&path, false).map(|_| ())
                    };
                    if let (Some(s), true) = (&app.store, path.exists()) {
                        match &done {
                            Ok(()) => s.queue_set(&entry, "review", "see Activity")?,
                            Err(e) => s.queue_set(&entry, "failed", &e.to_string())?,
                        }
                    }
                    if let Err(e) = done {
                        println!("FAILED      {}: {e}", path.display());
                        event("failed", &path, &e.to_string());
                        let l = &app.libs;
                        if ![&l.movies, &l.turkish, &l.other].iter().all(|d| d.is_dir()) { tracker.retry(&path); }
                    }
                },
            }
            std::thread::sleep(Duration::from_secs(wait.clamp(1, 5)));
        }
    }
    let mut items = fs::read_dir(&incoming)?.map(|e| e.map(|e| e.path())).collect::<io::Result<Vec<_>>>()?;
    items.retain(|p| p.file_name().map_or(true, |n| n != ".mediaflow"));
    if let Some(only) = &only { items.retain(|p| p == only); }
    let total = items.len();
    for (number, path) in items.into_iter().enumerate() {
        event("progress", &path, &format!("{}/{total}", number + 1));
        if path.is_file() && archive::is_archive(&path) {
            if let Err(e) = app.archive(&path) { println!("FAILED      {}: {e}", path.display()); }
        } else {
            app.handle(&path, false)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn question_kinds() {
        assert_eq!(super::kind_of("New series 'X'. [t]urkish, [o]ther, Enter to skip"), "category");
        assert_eq!(super::kind_of("Move this file? [y/N]"), "yesno");
        assert_eq!(super::kind_of("wrong. Password (Enter to skip)"), "password");
        assert_eq!(super::kind_of("Season number?"), "text");
    }
}
