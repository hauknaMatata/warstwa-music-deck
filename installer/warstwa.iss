; Instalator Warstwa Music Deck (Inno Setup 6). Budowany w GitHub Actions.
#define AppName "Warstwa Music Deck"
#define AppExe "Warstwa Music Deck.exe"
#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

[Setup]
AppId={{8F3C2A51-6B7E-4D3B-9A11-5C2E7D4F9B21}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Warstwa
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; bez praw administratora - instaluje sie tylko dla biezacego uzytkownika
PrivilegesRequired=lowest
OutputDir=..\dist-ci\installer
OutputBaseFilename=Warstwa_Music_Deck_Setup
SetupIconFile=..\app-rs\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
WizardImageFile=art\wizard.bmp
WizardSmallImageFile=art\wizard_small.bmp
Compression=lzma2/ultra
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
pl.Autostart=Uruchamiaj razem z Windows
en.Autostart=Start with Windows
pl.Other=Inne:
en.Other=Other:

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:Autostart}"; GroupDescription: "{cm:Other}"

[Files]
Source: "..\dist-ci\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; ta sama wartosc, ktora ustawia przelacznik w apce
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "WarstwaMusicDeck"; ValueData: """{app}\{#AppExe}"" --tray"; Tasks: autostart
; przy odinstalowaniu usun autostart, nawet jesli wlaczono go w apce
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "WarstwaMusicDeck"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM ""{#AppExe}"" /F"; Flags: runhidden; RunOnceId: "KillApp"
