; DiscFast, a private fork of Yapfast (https://github.com/yapfast/yapfast, GPL-3.0).
; Generated from yapfast.iss: compile it with build.bat.
; DiscFast's Windows installer. scripts/package-windows.py compiles it with
; Inno Setup 7 on Windows or under Wine, from the same files as the portable ZIP.
;
; It installs for the person running it, without administrator rights, and can
; start DiscFast in the tray when they sign in. That is the Run key value
; Settings > Advanced > "Start when you sign in" writes (src/autostart.rs), so
; the installer and the setting turn the same thing on and off.

#ifndef AppVersion
  #error Compile through build.bat, which defines AppVersion, VersionNumber and SourceDir
#endif
; The full preview defines Edition and FileSuffix; the Discord release neither.
; Both share the AppId, so installing one replaces the other.
#ifdef Edition
  #define DisplayName "DiscFast (" + Edition + ")"
#else
  #define DisplayName "DiscFast"
  #define FileSuffix ""
#endif

[Setup]
; Windows knows an installed DiscFast by this; never change it.
AppId={{3C078ADC-3CA9-47CF-B119-5D8C6BE59B49}
AppName=DiscFast
AppVersion={#AppVersion}
AppVerName={#DisplayName} {#AppVersion}
AppPublisher=Poxi
AppPublisherURL=https://github.com/yapfast/yapfast
VersionInfoVersion={#VersionNumber}
; Per user: %LOCALAPPDATA%\Programs\DiscFast, with no UAC prompt.
PrivilegesRequired=lowest
DefaultDirName={autopf}\DiscFast
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputBaseFilename=DiscFast-{#AppVersion}{#FileSuffix}-windows-x64-setup
SetupIconFile=..\..\assets\icons\app\yapfast.ico
UninstallDisplayIcon={app}\discfast.exe
UninstallDisplayName={#DisplayName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; DiscFast keeps running in the tray with its window closed, so an update or
; uninstall closes it rather than asking.
CloseApplications=force
RestartApplications=no
#ifdef LicenseFile
LicenseFile={#LicenseFile}
#endif

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
spanish.StartOnSignIn=Iniciar DiscFast automáticamente al arrancar Windows
spanish.StartOnSignInGroup=Inicio:

[Tasks]
Name: "startonsignin"; Description: "{cm:StartOnSignIn}"; GroupDescription: "{cm:StartOnSignInGroup}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; README.txt explains the ZIP; the installer needs no instructions.
Source: "{#SourceDir}\*"; Excludes: "README.txt"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\DiscFast"; Filename: "{app}\discfast.exe"
Name: "{autodesktop}\DiscFast"; Filename: "{app}\discfast.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "DiscFast"; ValueData: """{app}\discfast.exe"" --background"; Tasks: startonsignin
; Chosen here, it starts even if Task Manager had turned it off before.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "DiscFast"; Flags: deletevalue dontcreatekey; Tasks: startonsignin
; DiscFast's own links open here; claiming Discord's stays the person's choice.
Root: HKCU; Subkey: "Software\Classes\discfast"; ValueType: string; ValueName: ""; ValueData: "URL:DiscFast Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\discfast"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\discfast\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\discfast.exe"",0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\discfast\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\discfast.exe"" --open-link ""%1"""; Flags: uninsdeletekey
; Settings keeps the app discord:// links opened before claiming them here;
; uninstalling gives them back (below) and drops what was kept.
Root: HKCU; Subkey: "Software\DiscFast"; Flags: uninsdeletekeyifempty dontcreatekey
Root: HKCU; Subkey: "Software\DiscFast\DiscordProtocol"; Flags: uninsdeletekey dontcreatekey
; Each start registers DiscFast's name and icon for its notifications
; (src/notify.rs); uninstalling forgets them.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\io.github.yapfast.DiscFast"; Flags: uninsdeletekey dontcreatekey
; Uninstalling stops starting at sign-in, however it was turned on.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "DiscFast"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "DiscFast"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\discfast.exe"; Description: "{cm:LaunchProgram,DiscFast}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Before the files go: discord:// links open in the app that had them again,
; if Settings claimed them for this DiscFast.
Filename: "{app}\discfast.exe"; Parameters: "--release-discord-links"; Flags: runhidden waituntilterminated; RunOnceId: "ReleaseDiscordLinks"
