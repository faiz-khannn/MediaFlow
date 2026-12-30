# MediaFlow database

File: `%APPDATA%\MediaFlow\mediaflow.db` (SQLite). The folders are the source of truth; the database is memory and can be rebuilt or deleted.

```sql
-- A series name from a filename, and the folder you confirmed for it.
CREATE TABLE series_aliases (alias TEXT PRIMARY KEY, folder TEXT NOT NULL);

-- Files currently in Incoming. status: waiting, review, failed, paused, cancelled, retry.
CREATE TABLE queue (path TEXT PRIMARY KEY, status TEXT NOT NULL, detail TEXT NOT NULL);

-- Video and subtitle files found in the libraries. Rebuilt in one transaction.
CREATE TABLE library_files (path TEXT PRIMARY KEY, library TEXT NOT NULL, title TEXT NOT NULL, season INTEGER, episode INTEGER);
CREATE INDEX library_title ON library_files (title, season, episode);
```

## Migrations
Tables are created when missing, in `src/store.rs`. There is no version number yet, so a change to an existing column needs a real migration step before release.

## Stored outside the database
- Settings, switches and logs: text files in `%APPDATA%\MediaFlow`
- Move history: `Incoming\.mediaflow\runs`
- Emby API key: Windows Credential Manager
