; codix installer for Windows (Inno Setup 6).
;
; Build codix first, then from the repository root:
;   iscc packaging\windows\codix.iss
; The installer lands in dist\codix-windows-setup.exe.
;
; Installs for the current user by default: no administrator rights, no UAC prompt.
; IT staff can install for every user of the machine with:  codix-windows-setup.exe /ALLUSERS
; Silent install:  codix-windows-setup.exe /VERYSILENT /SUPPRESSMSGBOXES

#define AppName "codix"
#define Exe "..\..\target\release\codix.exe"
#ifndef AppVersion
  #define AppVersion GetStringFileInfo(Exe, "ProductVersion")
#endif

[Setup]
; Never change AppId: it is how Windows recognises codix for updates and uninstall.
AppId={{1F4C5304-2455-4302-BBDA-6E3E25E4E2E3}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Helix
AppPublisherURL=https://github.com/org-helix
AppSupportURL=https://github.com/org-helix/codix/issues
AppUpdatesURL=https://github.com/org-helix/codix/releases
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} setup

DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableReadyPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0

CloseApplications=yes
UninstallDisplayIcon={app}\codix.exe
UninstallDisplayName={#AppName}

WizardStyle=modern
SetupIconFile=..\..\assets\icon\codix.ico
WizardImageFile=wizard-100.bmp,wizard-125.bmp,wizard-150.bmp,wizard-200.bmp
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-125.bmp,wizard-small-150.bmp,wizard-small-200.bmp
ShowLanguageDialog=auto

OutputDir=..\..\dist
OutputBaseFilename=codix-windows-setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\fonts\OFL-*.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\codix.exe"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\codix.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\codix.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
