//! Moves files without overwriting, and records each move so a run can be undone.
use std::{fs::{self, OpenOptions}, io::{self, Write}, path::Path, time::Duration};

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

/// Rename only, so it fails across drives instead of copying.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    if to.try_exists()? { return Err(refuse("destination already exists")); }
    fs::rename(from, to)
}

/// The journal line is written before the move, so a crash cannot lose the record.
pub fn apply(from: &Path, to: &Path, journal: &Path) -> io::Result<()> {
    let (Some(a), Some(b)) = (from.to_str(), to.to_str()) else { return Err(refuse("unreadable file name")) };
    for dir in [to.parent(), journal.parent()].into_iter().flatten() { fs::create_dir_all(dir)?; }
    let mut log = OpenOptions::new().create(true).append(true).open(journal)?;
    writeln!(log, "{a}\t{b}")?;
    log.sync_all()?;
    rename_new(from, to)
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
        match rename_new(to, from) { Ok(()) => done += 1, Err(_) => failed += 1 }
    }
    if failed == 0 { fs::rename(&last, last.with_extension("undone"))?; }
    Ok((done, failed))
}

#[cfg(test)]
mod tests {
    use super::*;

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
