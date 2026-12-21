; The Windows installer, built by packaging/windows/build.ps1 with Inno Setup 6.
; Installs for the current user (no administrator rights) in %LOCALAPPDATA%\Programs\Separatron:
; separatron.exe, uv.exe beside it (where the engine looks first) and the Python workers in worker\.
; The engine installs Python and the models on first use, in %LOCALAPPDATA%\Separatron, which the
; uninstaller leaves in place (the library and its songs are there too).

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #error SourceDir must point at the folder with separatron.exe, uv.exe and worker\
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
AppId={{6F0C6E52-3B9B-4E0F-9C55-5E7A1D2B9A41}
AppName=Separatron
AppVersion={#AppVersion}
AppVerName=Separatron {#AppVersion}
AppPublisher=Thierry Leveque
AppPublisherURL=https://github.com/tleveque23/separatronRust
AppSupportURL=https://github.com/tleveque23/separatronRust/issues
DefaultDirName={autopf}\Separatron
DefaultGroupName=Separatron
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Separatron-{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\crates\separatron-app\icon\separatron.ico
UninstallDisplayIcon={app}\separatron.exe
UninstallDisplayName=Separatron
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
; Off: Setup's RedirectionGuard is inherited by the app it opens at the end, and then uv can't go
; through the links it makes for Python (os error 448). Everything is installed per user anyway.
RedirectionGuard=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\separatron.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\uv.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\worker\*"; DestDir: "{app}\worker"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs

[InstallDelete]
; Old workers go before the new ones are copied (a script removed in a new version must not stay).
Type: filesandordirs; Name: "{app}\worker"

[Icons]
Name: "{autoprograms}\Separatron"; Filename: "{app}\separatron.exe"
Name: "{autodesktop}\Separatron"; Filename: "{app}\separatron.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\separatron.exe"; Description: "{cm:LaunchProgram,Separatron}"; Flags: nowait postinstall skipifsilent
