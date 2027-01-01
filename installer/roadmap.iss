; Roadmap's installer, for Inno Setup 7: a normal Windows setup for the current user, with no
; admin rights needed. WinUI comes along, so nothing else has to be installed first.
; installer\build.ps1 builds the app and then this.

#ifndef Bin
  #define Bin "..\target\installer\release"
#endif
#define Version GetStringFileInfo(AddBackslash(Bin) + "roadmap.exe", "ProductVersion")

[Setup]
; Never change the id: it's how an update finds the version it replaces.
AppId={{8C0B7E1D-6A52-4F0E-9D3B-5E6B1F2A7C94}
AppName=Roadmap
AppVersion={#Version}
AppVerName=Roadmap {#Version}
AppPublisher=Issa Al Jawad
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Roadmap
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 11: WinUI for Rust uses parts of Windows that 10 doesn't have.
MinVersion=10.0.22000
DisableProgramGroupPage=yes
DisableDirPage=yes
WizardStyle=modern dynamic
WizardSmallImageFile=..\data\icons\sketch.png
WizardSmallImageFileDynamicDark=..\data\icons\sketch.png
SetupIconFile=..\data\icon.ico
UninstallDisplayIcon={app}\roadmap.exe
UninstallDisplayName=Roadmap
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Roadmap-{#Version}-windows-x64-setup

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Bin}\roadmap.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\fonts\*"; DestDir: "{app}\fonts"; Flags: ignoreversion
; WinUI: its libraries, resources, and words in each language.
Source: "{#Bin}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\*.pri"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\Microsoft.UI.Xaml\*"; DestDir: "{app}\Microsoft.UI.Xaml"; Flags: ignoreversion recursesubdirs
Source: "{#Bin}\*.mui"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs; Excludes: "\build,\deps"

[Icons]
Name: "{autoprograms}\Roadmap"; Filename: "{app}\roadmap.exe"
Name: "{autodesktop}\Roadmap"; Filename: "{app}\roadmap.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\roadmap.exe"; Description: "{cm:LaunchProgram,Roadmap}"; Flags: nowait postinstall skipifsilent
