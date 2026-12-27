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
        c.execute_batch("CREATE TABLE IF NOT EXISTS queue (path TEXT PRIMARY KEY, status TEXT NOT NULL, detail TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS library_files (path TEXT PRIMARY KEY, library TEXT NOT NULL, title TEXT NOT NULL, season INTEGER, episode INTEGER);
            CREATE INDEX IF NOT EXISTS library_title ON library_files (title, season, episode);").map_err(io::Error::other)?;
        Ok(Store(c))
    }
    pub fn folder(&self, alias: &str) -> io::Result<Option<PathBuf>> {
        self.0.query_row("SELECT folder FROM series_aliases WHERE alias = ?1", [alias], |r| r.get::<_, String>(0))
            .optional().map(|f| f.map(PathBuf::from)).map_err(io::Error::other)
    }
    /// The queue mirrors Incoming: new files are "waiting", vanished ones are dropped.
    pub fn queue_sync(&self, files: &[String]) -> io::Result<()> {
        for (path, _, _) in self.queue()? {
            if !files.contains(&path) { self.run("DELETE FROM queue WHERE path = ?1", &[&path])?; }
        }
        for f in files { self.run("INSERT OR IGNORE INTO queue VALUES (?1, 'waiting', '')", &[f])?; }
        Ok(())
    }
    pub fn queue_set(&self, path: &str, status: &str, detail: &str) -> io::Result<()> {
        self.run("INSERT OR REPLACE INTO queue VALUES (?1, ?2, ?3)", &[path, status, detail])
    }
    /// (path, status, detail)
    pub fn queue(&self) -> io::Result<Vec<(String, String, String)>> {
        let mut q = self.0.prepare("SELECT path, status, detail FROM queue ORDER BY path").map_err(io::Error::other)?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(io::Error::other)?;
        rows.collect::<Result<_, _>>().map_err(io::Error::other)
    }
    /// Replaces the library index in one transaction: (path, library, title, season, episode).
    pub fn reindex(&self, rows: &[(String, &str, String, Option<u32>, Option<u32>)]) -> io::Result<()> {
        let tx = self.0.unchecked_transaction().map_err(io::Error::other)?;
        tx.execute("DELETE FROM library_files", []).map_err(io::Error::other)?;
        for r in rows {
            tx.execute("INSERT OR REPLACE INTO library_files VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![r.0, r.1, r.2, r.3, r.4])
                .map_err(io::Error::other)?;
        }
        tx.commit().map_err(io::Error::other)
    }
    fn run(&self, sql: &str, values: &[&str]) -> io::Result<()> {
        self.0.execute(sql, rusqlite::params_from_iter(values)).map(|_| ()).map_err(io::Error::other)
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
