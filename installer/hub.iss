#ifndef HubVersion
  #define HubVersion "0.2.1"
#endif

[Setup]
AppId={{F8965276-3F53-440E-B354-47D88F6BF14D}
AppName=Hub AJAZZ + Delux
AppVersion={#HubVersion}
AppPublisher=Hub de periféricos
AppPublisherURL=https://github.com/liothehehehehe/hub-ajazz-delux
DefaultDirName={localappdata}\Programs\Hub AJAZZ + Delux
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\Hub-AJAZZ-Delux.exe
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
MinVersion=10.0
CloseApplications=yes
RestartApplications=no
SetupIconFile=..\assets\hub.ico
OutputDir=..\dist
OutputBaseFilename=Hub-AJAZZ-Delux-Setup
Compression=lzma2
SolidCompression=yes

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "Criar atalho na área de trabalho"
Name: "launchwithwindows"; Description: "Abrir o hub ao entrar no Windows"

[Files]
Source: "..\Hub-AJAZZ-Delux.exe"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{userdesktop}\Hub AJAZZ + Delux.lnk"; Tasks: not desktopicon

[Icons]
Name: "{userprograms}\Hub AJAZZ + Delux"; Filename: "{app}\Hub-AJAZZ-Delux.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Hub AJAZZ + Delux"; Filename: "{app}\Hub-AJAZZ-Delux.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Hub-AJAZZ-Delux"; ValueData: """{app}\Hub-AJAZZ-Delux.exe"" --hub"; Flags: uninsdeletevalue; Tasks: launchwithwindows
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Hub-AJAZZ-Delux"; Flags: deletevalue uninsdeletevalue; Tasks: not launchwithwindows
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Hub-AJAZZ-Delux-Bateria"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\Hub-AJAZZ-Delux.exe"; Description: "Abrir o hub"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\Hub-AJAZZ-Delux.exe"; Parameters: "--remover-atalho"; Flags: runhidden; RunOnceId: "DesktopShortcut"
