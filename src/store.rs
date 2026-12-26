//! SQLite memory of the series folders the user has confirmed.
use rusqlite::{Connection, OptionalExtension};
use std::{fs, io, path::{Path, PathBuf}};

pub struct Store(Connection);

impl Store {
    pub fn open(db: &Path) -> io::Result<Store> {
        if let Some(dir) = db.parent() { fs::create_dir_all(dir)?; }
        let c = Connection::open(db).map_err(io::Error::other)?;
        c.execute("CREATE TABLE IF NOT EXISTS series_aliases (alias TEXT PRIMARY KEY, folder TEXT NOT NULL)", [])
            .map_err(io::Error::other)?;
        Ok(Store(c))
    }
    pub fn folder(&self, alias: &str) -> io::Result<Option<PathBuf>> {
        self.0.query_row("SELECT folder FROM series_aliases WHERE alias = ?1", [alias], |r| r.get::<_, String>(0))
            .optional().map(|f| f.map(PathBuf::from)).map_err(io::Error::other)
    }
    pub fn names(&self) -> io::Result<Vec<(String, String)>> {
        let mut q = self.0.prepare("SELECT alias, folder FROM series_aliases ORDER BY alias").map_err(io::Error::other)?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(io::Error::other)?;
        rows.collect::<Result<_, _>>().map_err(io::Error::other)
    }
    pub fn forget(&self, alias: &str) -> io::Result<()> {
        self.0.execute("DELETE FROM series_aliases WHERE alias = ?1", [alias]).map(|_| ()).map_err(io::Error::other)
    }
    pub fn remember(&self, alias: &str, folder: &Path) -> io::Result<()> {
        self.0.execute("INSERT OR REPLACE INTO series_aliases VALUES (?1, ?2)", [alias, &folder.to_string_lossy()])
            .map(|_| ()).map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_across_restarts() {
        let db = std::env::temp_dir().join(format!("mf-db-{}/a.db", std::process::id()));
        Store::open(&db).unwrap().remember("tle ", Path::new("tv/The Last Empire")).unwrap();
        let s = Store::open(&db).unwrap();
        assert_eq!(s.folder("tle ").unwrap(), Some("tv/The Last Empire".into()));
        assert_eq!(s.folder("other ").unwrap(), None);
        drop(s);
        fs::remove_dir_all(db.parent().unwrap()).unwrap();
    }
}
