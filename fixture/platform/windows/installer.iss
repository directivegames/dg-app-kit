; The fixture's installer, built by `cargo xtask dist` (dg-dist), which
; passes Version, FileVersion, Source, OutputDir and OutputName. Updates run
; it with /SILENT ... /CURRENTUSER|/ALLUSERS [/RELAUNCH=yes] (dg-update).

[Setup]
AppId={{5D0C2A51-7E4B-4C8A-9B1E-2F6A3D8C4E10}
AppName=Hello
AppVersion={#Version}
AppPublisher=Directive Games
VersionInfoVersion={#FileVersion}
DefaultDirName={autopf}\Hello
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename={#OutputName}
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Run]
Filename: "{app}\hello.exe"; Flags: nowait runasoriginaluser; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|no}') = 'yes';
end;
