//! Moves files without overwriting, and records each move so a run can be undone.
use std::{fs::{self, OpenOptions}, io::{self, Read, Write}, path::Path, time::Duration};

fn refuse(msg: &str) -> io::Error { io::Error::new(io::ErrorKind::Other, msg.to_string()) }

/// True if the file changed in the last minute or has a partial-download companion.
pub fn busy(file: &Path) -> io::Result<bool> {
    let recent = fs::metadata(file)?.modified()?.elapsed().map_or(true, |a| a < Duration::from_secs(60));
    let partial = ["part", "crdownload", "tmp", "download"].iter().any(|e| {
        let mut p = file.as_os_str().to_owned();
        p.push(format!(".{e}"));
        Path::new(&p).exists()
    });
    Ok(recent || partial)
}

/// The path itself if unused, otherwise "name (2).ext", "name (3).ext" and so on.
pub fn free_name(to: &Path) -> std::path::PathBuf {
    let stem = to.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = to.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let mut path = to.to_path_buf();
    let mut n = 2;
    while path.exists() {
        path = to.with_file_name(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

/// Rename only, so it fails across drives instead of copying.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    if to.try_exists()? { return Err(refuse("destination already exists")); }
    match fs::rename(from, to) {
        // "Not the same device": 17 on Windows, 18 elsewhere.
        Err(e) if e.raw_os_error() == Some(if cfg!(windows) { 17 } else { 18 }) => copy_verified(from, to),
        other => other,
    }
}

fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() { return Ok(false); }
    let (mut a, mut b) = (fs::File::open(a)?, fs::File::open(b)?);
    let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 { return Ok(true); }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] { return Ok(false); }
    }
}

/// Across drives: copy to a temporary name, compare every byte, and only then remove the source.
fn copy_verified(from: &Path, to: &Path) -> io::Result<()> {
    let mut part = to.as_os_str().to_owned();
    part.push(".mfpart");
    let part = Path::new(&part);
    let copied = fs::copy(from, part).and_then(|_| same_bytes(from, part));
    if !matches!(copied, Ok(true)) || to.try_exists()? {
        let _ = fs::remove_file(part);
        return Err(copied.err().unwrap_or_else(|| refuse("copy did not verify, or the destination appeared")));
    }
    fs::rename(part, to)?;
    fs::remove_file(from)
}

/// The journal line is written before the move, so a crash cannot lose the record.
pub fn apply(from: &Path, to: &Path, journal: &Path) -> io::Result<()> {
    let (Some(a), Some(b)) = (from.to_str(), to.to_str()) else { return Err(refuse("unreadable file name")) };
    for dir in [to.parent(), journal.parent()].into_iter().flatten() { fs::create_dir_all(dir)?; }
    let mut log = OpenOptions::new().create(true).append(true).open(journal)?;
    writeln!(log, "{a}\t{b}")?;
    log.sync_all()?;
    if std::env::var_os("MEDIAFLOW_EVENTS").is_some() { println!("@stage\t3\tMoving the file"); }
    let done = rename_new(from, to);
    // Moves into MediaFlow's own folder are housekeeping, so they are not reported.
    if std::env::var_os("MEDIAFLOW_EVENTS").is_some() && !to.components().any(|c| c.as_os_str() == ".mediaflow") {
        match &done {
            Ok(()) => println!("@event\tmoved\t{a}\t{b}"),
            Err(e) => println!("@event\tfailed\t{a}\t{e}"),
        }
    }
    done
}

/// Reverses the newest journal in `dir`. Returns (files restored, files that could not be).
pub fn undo(dir: &Path) -> io::Result<(usize, usize)> {
    if !dir.is_dir() { return Ok((0, 0)); }
    let mut runs = Vec::new();
    for entry in fs::read_dir(dir)? {
        let p = entry?.path();
        if p.extension().map_or(false, |e| e == "tsv") { runs.push(p); }
    }
    runs.sort();
    let Some(last) = runs.pop() else { return Ok((0, 0)) };
    let (mut done, mut failed) = (0, 0);
    for line in fs::read_to_string(&last)?.lines().rev() {
        let Some((from, to)) = line.split_once('\t') else { continue };
        let (from, to) = (Path::new(from), Path::new(to));
        if from.exists() && !to.exists() { continue; } // never moved
        // An archive removed by --cleanup is gone for good and must not block later undos.
        if !to.exists() && to.parent().map_or(false, |p| p.ends_with(".mediaflow/processed")) { continue; }
        match rename_new(to, from) { Ok(()) => done += 1, Err(_) => failed += 1 }
    }
    if failed == 0 { fs::rename(&last, last.with_extension("undone"))?; }
    Ok((done, failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_across_drives() {
        let root = std::env::temp_dir().join(format!("mf-copy-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let (a, b) = (root.join("a"), root.join("b"));
        fs::write(&a, "data").unwrap();
        fs::write(&b, "old").unwrap();
        assert!(copy_verified(&a, &b).is_err());
        assert!(a.exists() && fs::read_to_string(&b).unwrap() == "old");
        fs::remove_file(&b).unwrap();
        // A half-written copy left by an earlier interruption does not get in the way.
        fs::write(root.join("b.mfpart"), "half").unwrap();
        copy_verified(&a, &b).unwrap();
        assert!(!a.exists() && fs::read_to_string(&b).unwrap() == "data");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn move_and_undo() {
        let root = std::env::temp_dir().join(format!("mf-ops-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let (a, b, runs) = (root.join("a.mkv"), root.join("lib/a.mkv"), root.join("runs"));
        fs::write(&a, "new").unwrap();
        assert!(busy(&a).unwrap());
        apply(&a, &b, &runs.join("1.tsv")).unwrap();
        assert!(!a.exists() && b.exists());
        fs::write(&a, "other").unwrap();
        assert!(apply(&a, &b, &runs.join("2.tsv")).is_err());
        assert_eq!(fs::read_to_string(&b).unwrap(), "new");
        fs::remove_file(runs.join("2.tsv")).unwrap();
        assert_eq!(undo(&runs).unwrap(), (0, 1)); // original name is taken
        fs::remove_file(&a).unwrap();
        assert_eq!(undo(&runs).unwrap(), (1, 0));
        assert!(a.exists() && !b.exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
