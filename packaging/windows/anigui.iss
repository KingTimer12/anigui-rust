; Instalador do AniGUI (Inno Setup 6.3+, que suporta arm64). Compilar com:
;   iscc /DAppVersion=0.5.5 /DSuffix=x64 /DArch=x64 /DSourceDir=. anigui.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "."
#endif
#ifndef Suffix
  #define Suffix "x64"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
; AppId por arquitetura: x64 e arm64 podem conviver na mesma máquina.
#if Arch == "arm64"
  #define AppGuid "{{B7F1C0D2-3A4E-4B59-8C11-6D2E9F0A1B23}"
#else
  #define AppGuid "{{9A31B2C4-1F77-4C1E-9B0D-1C2A7E64F3A1}"
#endif

[Setup]
AppId={#AppGuid}
AppName=AniGUI
AppVersion={#AppVersion}
AppPublisher=Bryan
AppPublisherURL=https://github.com/SouBryan/anigui-rust
DefaultDirName={autopf}\AniGUI
DefaultGroupName=AniGUI
UninstallDisplayIcon={app}\AniGUI-rust.exe
OutputBaseFilename=AniGUI-rust-windows-{#Suffix}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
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
