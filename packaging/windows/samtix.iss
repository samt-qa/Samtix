; Samtix installer (Inno Setup 6).
;
; Built by scripts/package.ps1, which passes:
;   /DAppVersion=0.1.0  /DSourceDir=<staged files>  /DOutputDir=<output folder>
;
; Installs per user by default (no admin rights, %LOCALAPPDATA%\Programs\Samtix);
; the user can choose "install for all users" in the first dialog.
; The uninstaller runs `samtix.exe --uninstall`, which stops Samtix and removes
; what it registered (autostart entry, Explorer menus), then offers to delete
; the settings folder.

#ifndef AppVersion
  #error AppVersion must be defined (/DAppVersion=x.y.z)
#endif
#ifndef SourceDir
  #error SourceDir must be defined
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

#define AppName "Samtix"
#define AppPublisher "Samt Software Solutions"
#define AppUrl "https://github.com/samt-qa/Samtix"
#define RunnerExe "samtix.exe"

[Setup]
; Never change AppId: winget and upgrades identify Samtix by it.
AppId={{C56017EB-8403-4BC0-A76B-2CA01B4A5464}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases
AppCopyright=Copyright (c) {#AppPublisher} and Samtix contributors
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} Setup
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#OutputDir}
OutputBaseFilename=Samtix-{#AppVersion}-x64-setup
SetupIconFile=..\..\apps\settings\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\{#RunnerExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
WizardSizePercent=110
Compression=lzma2/ultra64
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
ShowLanguageDialog=auto
LicenseFile=..\..\LICENSE

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"

[CustomMessages]
en.DeleteSettings=Also delete your Samtix settings, color history and logs?
ar.DeleteSettings=هل تريد حذف إعدادات Samtix وسجلّ الألوان والسجلات أيضًا؟
en.WebView2Missing=Samtix needs the Microsoft Edge WebView2 Runtime for its settings, rename and utility windows, and it was not found.%n%nThe tools will still work. Install the runtime from https://go.microsoft.com/fwlink/p/?LinkId=2124703 to use those windows.%n%nContinue?
ar.WebView2Missing=تحتاج نافذتا الإعدادات وإعادة التسمية في Samtix إلى Microsoft Edge WebView2 Runtime، ولم يُعثر عليه.%n%nستعمل الأدوات رغم ذلك. ثبّته من https://go.microsoft.com/fwlink/p/?LinkId=2124703 لاستخدام هاتين النافذتين.%n%nهل تريد المتابعة؟
en.LaunchApp=Start Samtix
ar.LaunchApp=تشغيل Samtix

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\samtix.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\samtix-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\samtix-rename.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\samtix-utilities.exe"; DestDir: "{app}"; Flags: ignoreversion
; Windows 11 File Explorer menu: the handler DLL and its package (the runner
; registers it per user). Explorer loads the DLL in a COM Surrogate, which
; Restart Manager closes on upgrade. The msix exists only in signed builds.
Source: "{#SourceDir}\samtix_shell.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\samtix-shell.msix"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#SourceDir}\shell\*"; DestDir: "{app}\shell"; Flags: ignoreversion recursesubdirs
Source: "{#SourceDir}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
; The portable marker must never end up in an installed copy.
Type: files; Name: "{app}\portable.txt"

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#RunnerExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#RunnerExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#RunnerExe}"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM samtix-settings.exe"; Flags: runhidden; RunOnceId: "KillSettings"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM samtix-rename.exe"; Flags: runhidden; RunOnceId: "KillRename"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM samtix-utilities.exe"; Flags: runhidden; RunOnceId: "KillUtilities"
Filename: "{app}\{#RunnerExe}"; Parameters: "--uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "SamtixCleanup"

[Code]
function WebView2Installed(): Boolean;
var
  Version: String;
begin
  // Machine-wide or per-user Evergreen runtime (Windows 11 always has it).
  Result :=
    (RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) and (Version <> '') and (Version <> '0.0.0.0')) or
    (RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) and (Version <> '') and (Version <> '0.0.0.0'));
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
  if not WebView2Installed() then
    Result := WizardSilent() or
      (SuppressibleMsgBox(CustomMessage('WebView2Missing'), mbConfirmation, MB_YESNO, IDYES) = IDYES);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
  Runner: String;
begin
  // Upgrading: ask a running Samtix to exit so its exe can be replaced.
  Runner := ExpandConstant('{app}\{#RunnerExe}');
  if FileExists(Runner) then
    Exec(Runner, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Dir: String;
begin
  if (CurUninstallStep = usPostUninstall) and not UninstallSilent() then
  begin
    Dir := ExpandConstant('{userappdata}\Samt\Samtix');
    if DirExists(Dir) and
       (MsgBox(CustomMessage('DeleteSettings'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES) then
    begin
      DelTree(Dir, True, True, True);
      // Remove the vendor folder too if Samtix was its only product.
      RemoveDir(ExpandConstant('{userappdata}\Samt'));
    end;
  end;
end;
