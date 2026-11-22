; Instalador do AniGUI (Inno Setup 6). Compilar com:
;   iscc /DAppVersion=0.5.3 /DSourceDir=. anigui.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "."
#endif

[Setup]
AppId={{9A31B2C4-1F77-4C1E-9B0D-1C2A7E64F3A1}
AppName=AniGUI
AppVersion={#AppVersion}
AppPublisher=Bryan
AppPublisherURL=https://github.com/SouBryan/anigui-rust
DefaultDirName={autopf}\AniGUI
DefaultGroupName=AniGUI
UninstallDisplayIcon={app}\AniGUI-rust.exe
OutputBaseFilename=AniGUI-rust-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile={#SourceDir}\THIRD-PARTY.md

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\AniGUI-rust.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\AniGUI"; Filename: "{app}\AniGUI-rust.exe"
Name: "{group}\{cm:UninstallProgram,AniGUI}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\AniGUI"; Filename: "{app}\AniGUI-rust.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\AniGUI-rust.exe"; Description: "{cm:LaunchProgram,AniGUI}"; Flags: nowait postinstall skipifsilent
