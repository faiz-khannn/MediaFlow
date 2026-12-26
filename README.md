# MediaFlow

A Windows app that files downloaded movies and TV episodes into an existing Emby library, and asks you when it isn't sure.

## Why
Sorting downloads by hand means finding the right series and season folder, unpacking archives and avoiding duplicates. MediaFlow does the routine part. Its rule is that a wrong move is worse than no move.

## How it works
1. Watches one Incoming folder and waits until a file stops changing (60 s by default).
2. Reads the title, year, season and episode from the filename.
3. Matches them against your movie, Turkish series and other series folders. Turkish accents are ignored when comparing.
4. Moves clear matches. New series, missing seasons, duplicates and unsupported files go to review.
5. Records every move so it can be undone, then optionally asks Emby to scan.

## Features
- Movies, episodes and subtitles; ZIP, RAR and 7z through 7-Zip, with unsafe paths rejected
- Review screen with similar-folder suggestions and TVmaze / TMDb matches
- Remembered series names (SQLite), history and undo, preview
- Tray icon, notifications, start with Windows, Emby refresh, log file

## Code
Two programs, so the window stays separate from the code that moves files.

| File | Role |
|---|---|
| `src/lib.rs` | Filename parsing, matching, planning. Never writes |
| `src/main.rs` | Engine commands: preview, `--apply`, `--watch`, `--undo`, `--names`, `--forget` |
| `src/ops.rs` | Moves without overwriting; journal and undo |
| `src/watch.rs` | Detects finished downloads |
| `src/archive.rs` | 7-Zip listing and extraction |
| `src/store.rs` | SQLite table of remembered names |
| `src/metadata.rs` | TVmaze and TMDb lookups |
| `gui/src/main.rs` | Window state; runs the engine and reads its output |
| `gui/src/ui.rs` | Sidebar and screens |
| `gui/src/data.rs` | Settings, history, library scan, log |
| `gui/src/system.rs` | Tray, notifications, start-up, single instance |
| `gui/src/emby.rs` | Emby requests; key in Windows Credential Manager |

## Technology choices
- **Rust**: one native program with strong error handling for file work.
- **GPUI 0.2.2**: the native UI framework of the Zed editor, so no browser runtime.
- **SQLite** (`rusqlite`): a local database with nothing to set up.
- **7-Zip command line**: reliable archive support without bundling decoders.
- **Polling** rather than `notify`: every finished-download check needs repeated looks anyway.
- **Windows `curl`** rather than `reqwest`: fewer dependencies for a few small requests.

## Install
Get `MediaFlow-Setup.exe` from the latest successful run under **Actions → Build installer** (artifact `MediaFlow-Setup`). Install 7-Zip for archives. See [USER_GUIDE.md](USER_GUIDE.md).

To build locally (Rust, Visual Studio C++ Build Tools with Windows SDK, Inno Setup 6):

    powershell -ExecutionPolicy Bypass -File installer\build.ps1

Default folders are `F:\Incoming` and `F:\Download here\{mm,tv,mtv}`; change them in Settings.

## Not built yet
Library index and pending queue in the database; pause, cancel and retry per item; replace or rename choices for duplicates; confidence scores and custom rules; FFprobe inspection; cross-drive moves; configurable archive retention; nested archives. Automated tests cover parsing, planning, moving, undo, name storage, path safety and metadata parsing, not the window.
