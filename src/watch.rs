//! Polls Incoming and reports each item once, after it has stopped changing.
use crate::ops;
use std::{collections::HashMap, fs, io, path::{Path, PathBuf}, time::{Duration, Instant, SystemTime}};

pub struct Tracker { wait: Duration, seen: HashMap<PathBuf, (u64, SystemTime, Instant, bool)> }

/// On Windows, asking for exclusive access fails while another program has the file open.
fn locked(path: &Path) -> bool {
    let mut o = fs::OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 0);
    path.is_file() && o.open(path).is_err()
}

impl Tracker {
    pub fn new(wait: Duration) -> Tracker { Tracker { wait, seen: HashMap::new() } }

    pub fn retry(&mut self, path: &Path) {
        if let Some(s) = self.seen.get_mut(path) { s.2 = Instant::now(); s.3 = false; }
    }

    pub fn ready(&mut self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        let (mut ready, mut present) = (Vec::new(), HashMap::new());
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.file_name().map_or(false, |n| n == ".mediaflow") { continue; }
            // A file can vanish between listing and reading; skip it until the next pass.
            let Ok(meta) = fs::metadata(&path) else { continue };
            let (len, time) = (meta.len(), meta.modified()?);
            let mut s = match self.seen.remove(&path) {
                Some(s) if s.0 == len && s.1 == time => s,
                _ => (len, time, Instant::now(), false),
            };
            if !s.3 && s.2.elapsed() >= self.wait && !ops::busy(&path).unwrap_or(true) && !locked(&path) {
                s.3 = true;
                ready.push(path.clone());
            }
            present.insert(path, s);
        }
        self.seen = present;
        ready.sort();
        Ok(ready)
    }
}
