; Per-user installer, no administrator rights needed. Built by build.ps1.
[Setup]
AppName=MediaFlow
AppVersion=0.2.0
SetupIconFile=mediaflow.ico
UninstallDisplayIcon={app}\MediaFlow.exe
DefaultDirName={localappdata}\Programs\MediaFlow
DefaultGroupName=MediaFlow
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AppMutex=MediaFlowWindow
OutputDir=output
OutputBaseFilename=MediaFlow-Setup

[Files]
Source: "..\gui\target\release\mediaflow-gui.exe"; DestDir: "{app}"; DestName: "MediaFlow.exe"; Flags: ignoreversion
Source: "..\target\release\mediaflow.exe"; DestDir: "{app}"; DestName: "mediaflow-engine.exe"; Flags: ignoreversion
Source: "..\USER_GUIDE.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\MediaFlow"; Filename: "{app}\MediaFlow.exe"
Name: "{userdesktop}\MediaFlow"; Filename: "{app}\MediaFlow.exe"

[Registry]
; Removes the Start with Windows entry on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "MediaFlow"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\MediaFlow.exe"; Description: "Open MediaFlow"; Flags: nowait postinstall skipifsilent
