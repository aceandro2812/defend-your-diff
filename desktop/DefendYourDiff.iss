#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{7A08CAF6-F85E-459E-A1CF-A67216957004}
AppName=Defend Your Diff
AppVersion={#AppVersion}
AppPublisherURL=https://github.com/aceandro2812/defend-your-diff
DefaultDirName={localappdata}\Programs\DefendYourDiff
DisableDirPage=yes
UsePreviousAppDir=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=DefendYourDiff-Setup-x64
UninstallDisplayIcon={app}\DefendYourDiff.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "..\dist\DefendYourDiff\DefendYourDiff.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\DefendYourDiff\engine\*"; DestDir: "{app}\engine"; Flags: ignoreversion recursesubdirs
Source: "..\dist\DefendYourDiff\runtime\*"; DestDir: "{app}\runtime"; Flags: ignoreversion recursesubdirs
Source: "..\dist\DefendYourDiff\models\*"; DestDir: "{app}\models"; Flags: ignoreversion recursesubdirs
Source: "..\dist\DefendYourDiff\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\Defend Your Diff"; Filename: "{app}\DefendYourDiff.exe"; WorkingDir: "{app}"; Tasks: startmenu

[Tasks]
Name: "startmenu"; Description: "Add a Start menu shortcut"

[Run]
Filename: "{app}\DefendYourDiff.exe"; Description: "Open Defend Your Diff"; Flags: postinstall nowait skipifsilent
