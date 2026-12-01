; Installer ExtPeak — Inno Setup 6, Windows 10/11 x64.
; Explorer registry (HKCU) is written only by the app itself.
; After installation the installer runs the app with
; --set-integration-toggles (as the original user) so the task
; choices are saved to settings and applied immediately; the
; uninstaller runs --unregister-integration to clean up.

#define MyAppName "ExtPeak"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "ExtPeak"
#define MyAppExeName "extpeak.exe"

[Setup]
AppId={{B4C8E2A1-5F6D-4A9B-8C3E-1D2F3A4B5C6D}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=ExtPeak-Setup-{#MyAppVersion}-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
MinVersion=10.0
SetupIconFile=..\crates\extpeak-app\assets\extpeak.ico
UninstallDisplayIcon={app}\{#MyAppExeName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "contextmenu"; Description: "Add Explorer context menu (Open, Extract, Create archive)"; GroupDescription: "Explorer integration:"
Name: "associations"; Description: "Register as an app choice for archive files (does not force default)"; GroupDescription: "Explorer integration:"

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--set-integration-toggles {code:IntegrationParams}"; Flags: runhidden runasoriginaluser waituntilterminated

[UninstallRun]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--unregister-integration"; RunOnceId: "ExtPeakUnregisterIntegration"; Flags: runhidden waituntilterminated

[Code]
function IntegrationParams(Param: String): String;
var
  ContextMenu, Associations: String;
begin
  if WizardIsTaskSelected('contextmenu') then
    ContextMenu := 'on'
  else
    ContextMenu := 'off';
  if WizardIsTaskSelected('associations') then
    Associations := 'on'
  else
    Associations := 'off';
  Result := 'context-menu=' + ContextMenu + ' associations=' + Associations;
end;
