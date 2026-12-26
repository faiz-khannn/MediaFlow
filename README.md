# MediaFlow

A command-line core. It changes nothing unless you pass `--apply`.

    cargo test
    cargo run                 # dry run
    cargo run -- --apply      # asks before each move
    cargo run -- --undo       # reverses the last run (empty folders remain)

Move records are kept in `F:\Incoming\.mediaflow\runs`.

## Planned architecture
- `core` (now `src/lib.rs`): parsing, matching, planning
- `engine` (starting in `src/ops.rs`): watcher, stability checks, queue, file operations, 7-Zip
- `store`: SQLite, aliases, history
- `ui`: GPUI views, talking to the engine through channels

## Next, in order
1. SQLite index and saved aliases
2. Watcher and continuous completion detection
3. Archive extraction
4. GPUI interface and new-series review
5. Metadata, FFprobe, tray, Emby, installer
