; PadMouse kurulum dosyası (Inno Setup 6)
; Derleme: build.ps1 ya da  ISCC.exe /DAppVersion=1.0.0 installer\padmouse.iss

#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif

[Setup]
AppId={{A32F7851-30FA-406A-9A84-F40860D4E746}
AppName=PadMouse
AppVersion={#AppVersion}
AppVerName=PadMouse {#AppVersion}
AppPublisher=sedatates
AppPublisherURL=https://github.com/sedatates/padmouse
AppSupportURL=https://github.com/sedatates/padmouse/issues
AppUpdatesURL=https://github.com/sedatates/padmouse/releases
; Yönetici izni gerektirmez: kullanıcının kendi klasörüne kurulur
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\PadMouse
DisableDirPage=yes
DefaultGroupName=PadMouse
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=PadMouse-Setup-{#AppVersion}
SetupIconFile=..\assets\padmouse.ico
UninstallDisplayIcon={app}\padmouse.ico
UninstallDisplayName=PadMouse
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
turkish.AutoStart=Windows açılınca başlat
english.AutoStart=Start with Windows
turkish.RunNow=PadMouse'u başlat
english.RunNow=Launch PadMouse

[Tasks]
Name: "autostart"; Description: "{cm:AutoStart}"; Flags: unchecked

[Files]
Source: "..\dist\PadMouse.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\padmouse.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PadMouse"; Filename: "{app}\PadMouse.exe"; IconFilename: "{app}\padmouse.ico"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "PadMouse"; ValueData: """{app}\PadMouse.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\PadMouse.exe"; Description: "{cm:RunNow}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\padmouse.ini"

[Code]
procedure KillPadMouse();
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM PadMouse.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

// Güncellerken çalışan PadMouse'u kapat (sessiz kurulumda da)
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  KillPadMouse();
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    KillPadMouse();
    // Uygulamanın kendi "Windows açılınca başlat" ayarını da temizle
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'PadMouse');
  end;
end;

