; Inno Setup script: a per-user installer that adds Clean Gitty to Start menu and Apps & features.
#define AppVersion GetEnv("APP_VERSION")
#if AppVersion == ""
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{6B7C2F1E-3D54-4B0A-9C21-5E0A1D7A4C11}
AppName=Clean Gitty
AppVersion={#AppVersion}
AppPublisher=Clean Gitty
DefaultDirName={autopf}\Clean Gitty
DefaultGroupName=Clean Gitty
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UninstallDisplayIcon={app}\clean-gitty.exe
UninstallDisplayName=Clean Gitty
SetupIconFile=..\assets\icon.ico
OutputDir=..\target
OutputBaseFilename=Clean-Gitty-windows-x64-setup
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\release\clean-gitty.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Clean Gitty"; Filename: "{app}\clean-gitty.exe"
Name: "{autodesktop}\Clean Gitty"; Filename: "{app}\clean-gitty.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\clean-gitty.exe"; Description: "Launch Clean Gitty"; Flags: nowait postinstall skipifsilent
