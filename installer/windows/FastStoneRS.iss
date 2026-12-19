; FastStoneRS Windows x64 Inno Setup Installer Script
; Packages FSResizer.exe, FSViewer.exe, FSCapture.exe, and faststone-cli.exe
; Supports Russian + English wizard, Desktop/Start Menu icons, Default Image Viewer (HKCU), and optional FSCapture autostart.

#define MyAppName "FastStoneRS"
#define MyAppVersion "0.1.1"
#define MyAppPublisher "FastStoneRS Open Source"
#define MyAppURL "https://github.com/Xuisuki/faststone-rs"

[Setup]
AppId={{8D4F63B2-6F1C-4C3B-9E12-4A9E7D55A101}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist-installer
OutputBaseFilename=FastStoneRS-Setup-x64-{#MyAppVersion}
SetupIconFile=..\..\assets\icons\fsresizer.ico
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
CloseApplications=yes
CloseApplicationsFilter=FSResizer.exe,FSViewer.exe,FSCapture.exe
RestartApplications=yes
UninstallDisplayIcon={app}\FSResizer.exe

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
russian.TaskDesktopIcons=Создать ярлыки на рабочем столе (Photo Resizer, Image Viewer, Capture)
english.TaskDesktopIcons=Create Desktop shortcuts (Photo Resizer, Image Viewer, Capture)
russian.TaskDefaultViewer=Зарегистрировать FSViewer как системный просмотрщик фото (.jpg, .png, .webp, .tif, .bmp, .gif, .jxl)
english.TaskDefaultViewer=Register FSViewer as Windows Default Image Viewer (.jpg, .png, .webp, .tif, .bmp, .gif, .jxl)
russian.TaskCaptureAutostart=Запускать виджет FastStone Capture при входе в Windows
english.TaskCaptureAutostart=Launch FastStone Capture widget on Windows startup
russian.CompResizer=FastStone Photo Resizer RS (Пакетное сжатие и ресайз)
english.CompResizer=FastStone Photo Resizer RS (Batch Compressor & Resizer)
russian.CompViewer=FastStone Image Viewer RS (Просмотрщик и галерея)
english.CompViewer=FastStone Image Viewer RS (Image Viewer & Gallery)
russian.CompCapture=FastStone Capture RS (Виджет скриншотов и редактор Draw)
english.CompCapture=FastStone Capture RS (Screenshot Widget & Draw Editor)
russian.CompCli=FastStone CLI (Консольный движок для серверов и скриптов)
english.CompCli=FastStone CLI (Headless Batch CLI)

[Components]
Name: "resizer"; Description: "{cm:CompResizer}"; Types: full compact custom; Flags: fixed
Name: "viewer"; Description: "{cm:CompViewer}"; Types: full custom
Name: "capture"; Description: "{cm:CompCapture}"; Types: full custom
Name: "cli"; Description: "{cm:CompCli}"; Types: full custom

[Tasks]
Name: "desktopicon"; Description: "{cm:TaskDesktopIcons}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "defaultviewer"; Description: "{cm:TaskDefaultViewer}"; Components: viewer
Name: "captureautostart"; Description: "{cm:TaskCaptureAutostart}"; Components: capture; Flags: unchecked

[Files]
Source: "..\..\dist\FSResizer.exe"; DestDir: "{app}"; Components: resizer; Flags: ignoreversion
Source: "..\..\dist\FSViewer.exe"; DestDir: "{app}"; Components: viewer; Flags: ignoreversion
Source: "..\..\dist\FSCapture.exe"; DestDir: "{app}"; Components: capture; Flags: ignoreversion
Source: "..\..\dist\faststone-cli.exe"; DestDir: "{app}"; Components: cli; Flags: ignoreversion
Source: "..\..\assets\icons\fsresizer.ico"; DestDir: "{app}\icons"; Flags: ignoreversion
Source: "..\..\assets\icons\fsviewer.ico"; DestDir: "{app}\icons"; Flags: ignoreversion
Source: "..\..\assets\icons\fscapture.ico"; DestDir: "{app}\icons"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion isreadme

[Icons]
; Start Menu
Name: "{group}\FastStone Photo Resizer RS"; Filename: "{app}\FSResizer.exe"; IconFilename: "{app}\icons\fsresizer.ico"; Components: resizer
Name: "{group}\FastStone Image Viewer RS"; Filename: "{app}\FSViewer.exe"; IconFilename: "{app}\icons\fsviewer.ico"; Components: viewer
Name: "{group}\FastStone Capture RS"; Filename: "{app}\FSCapture.exe"; IconFilename: "{app}\icons\fscapture.ico"; Components: capture
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"

; Desktop shortcuts
Name: "{autodesktop}\FastStone Photo Resizer RS"; Filename: "{app}\FSResizer.exe"; IconFilename: "{app}\icons\fsresizer.ico"; Components: resizer; Tasks: desktopicon
Name: "{autodesktop}\FastStone Image Viewer RS"; Filename: "{app}\FSViewer.exe"; IconFilename: "{app}\icons\fsviewer.ico"; Components: viewer; Tasks: desktopicon
Name: "{autodesktop}\FastStone Capture RS"; Filename: "{app}\FSCapture.exe"; IconFilename: "{app}\icons\fscapture.ico"; Components: capture; Tasks: desktopicon

[Registry]
; Optional HKCU Default Image Viewer registration (no admin required)
Root: HKCU; Subkey: "Software\Classes\FastStoneRS.Image"; ValueType: string; ValueName: ""; ValueData: "FastStoneRS Image"; Flags: uninsdeletekey; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\Classes\FastStoneRS.Image\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\fsviewer.ico"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\Classes\FastStoneRS.Image\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\FSViewer.exe"" ""%1"""; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "FastStone Image Viewer RS"; Flags: uninsdeletekey; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Pure-Rust 64-bit Image Viewer"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tif"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tiff"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\FastStoneRS\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jxl"; ValueData: "FastStoneRS.Image"; Tasks: defaultviewer
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "FastStoneRS"; ValueData: "Software\FastStoneRS\Capabilities"; Flags: uninsdeletevalue; Tasks: defaultviewer

; Optional Capture widget autostart
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "FastStoneCaptureRS"; ValueData: """{app}\FSCapture.exe"""; Flags: uninsdeletevalue; Tasks: captureautostart

[Run]
Filename: "{app}\FSResizer.exe"; Description: "{cm:LaunchProgram,FastStone Photo Resizer RS}"; Flags: nowait postinstall skipifsilent; Components: resizer
