; VoxForge Windows installer. Build with Inno Setup 6:
;   ISCC /DAppVersion=0.2.0 installer\voxforge.iss
; The release workflow passes the version from the pushed tag.

#define AppName "VoxForge"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\target\release"
#endif

[Setup]
AppId={{B5F0C9C4-3C0B-4E53-9B3E-7E6C5B1A2F41}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Randy Northrup
AppPublisherURL=https://github.com/RandyNorthrup/voxforge
AppSupportURL=https://github.com/RandyNorthrup/voxforge/issues
AppUpdatesURL=https://github.com/RandyNorthrup/voxforge/releases
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Installs for the current user with no administrator prompt. The dialog
; offers an all-users install to anyone who wants one.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=VoxForge-Setup-{#AppVersion}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\voxforge-gui.exe
UninstallDisplayName={#AppName}
LicenseFile=..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
VersionInfoVersion={#AppVersion}
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\voxforge-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\voxforge-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\presets\*.json"; DestDir: "{app}\presets"; Flags: ignoreversion
Source: "..\assets\VoxForge.touchosc"; DestDir: "{app}\extras"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\voxforge-gui.exe"; Comment: "Live voice changer"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\voxforge-gui.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\voxforge-gui.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
