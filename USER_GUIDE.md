# MediaFlow user guide

## Install
You need Windows 10 or 11 and 7-Zip (7-zip.org, default location) for archives.
Run `MediaFlow-Setup.exe`. Turn **Start with Windows** off and on again in Settings if you had enabled it before installing.

To build the installer: install Rust, the Visual Studio C++ Build Tools with the Windows SDK, and Inno Setup 6, then run
`powershell -ExecutionPolicy Bypass -File installer\build.ps1`

## First run
Open **Settings**, check the four folders, and save. Use **Activity → Preview** to see what would happen.

## Daily use
- **Start monitoring** moves recognised downloads without asking.
- **Activity → Review and move** handles new series, passwords and anything uncertain, one question at a time.
- **History → Undo last run** puts files back. Take them out of Incoming before monitoring again.
- Closing the window keeps MediaFlow in the tray. Choose **Exit** there to quit.

## Emby and TMDb (optional)
Enter the Emby address and API key in Settings and test the connection.
For TMDb matches, run `setx TMDB_API_KEY "your-v3-key"` and restart MediaFlow.

## Where things are kept
- `%APPDATA%\MediaFlow`: settings and remembered series names
- `Incoming\.mediaflow`: move records, extracted files and processed archives. It is never emptied for you.
- The Emby key is in Windows Credential Manager. Uninstalling keeps your data and key.

## Troubleshooting
| Problem | What to do |
|---|---|
| File stays in Incoming | Wait at least a minute, then check Activity for the reason |
| "new series" | Use Review and move |
| "duplicate" | The library already has it. Compare the two and delete or move one yourself |
| Archive fails | Check that 7-Zip is installed, the password is right and the disk has space |
| App will not open | It is probably already in the tray |
| Build cannot replace the .exe | Exit MediaFlow from the tray first |
