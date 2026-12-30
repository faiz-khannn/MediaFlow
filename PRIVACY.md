# Privacy

MediaFlow has no account, analytics or server of its own. Your files stay on your PC.

What leaves your PC:
- **TVmaze:** the series title from a filename, when a new series is reviewed or you search.
- **TMDb:** the same title and your API key, only if you save a key.
- **Emby:** a library scan request with your key, only to the server address you enter. Over `http://` it is not encrypted.

What is stored locally: settings, remembered series names and logs (which contain file names and paths) in `%APPDATA%\MediaFlow`; move records in `Incoming\.mediaflow`; API keys in Windows Credential Manager. Uninstalling does not delete these.
