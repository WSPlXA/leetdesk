#ifndef AppVersion
  #error AppVersion must match Cargo.toml
#endif
#ifndef BuildExe
  #error BuildExe must be the absolute path to leetdesk.exe
#endif

[Setup]
AppId=LeetDesk.WindowsSetup
AppName=LeetDesk
AppVersion={#AppVersion}
AppPublisher=LeetDesk
AppPublisherURL=https://github.com/WSPlXA/leetdesk
AppUpdatesURL=https://github.com/WSPlXA/leetdesk/releases/latest
DefaultDirName={localappdata}\Programs\LeetDesk
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
UninstallDisplayIcon={app}\leetdesk.exe
SetupIconFile=..\..\assets\leetdesk.ico
OutputDir=..\..\dist-setup
OutputBaseFilename=LeetDesk-Setup-x64
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#BuildExe}"; DestDir: "{app}"; DestName: "leetdesk.exe"; Flags: ignoreversion
Source: "installed.marker"; DestDir: "{app}"; DestName: "leetdesk-setup.marker"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\LeetDesk"; Filename: "{app}\leetdesk.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\leetdesk.exe"; Description: "Launch LeetDesk"; Flags: nowait postinstall skipifsilent

[Code]
var
  MigrationChoice: TInputOptionWizardPage;
  MigrationPage: TInputDirWizardPage;

procedure InitializeWizard;
begin
  MigrationChoice := CreateInputOptionPage(wpSelectDir, 'LeetDesk data',
    'Choose how to start with the installed edition.',
    'Setup keeps user files separate from the app itself.', True, False);
  MigrationChoice.Add('Start with a new data folder');
  MigrationChoice.Add('Copy data from an existing portable version');
  MigrationChoice.SelectedValueIndex := 0;
  MigrationPage := CreateInputDirPage(MigrationChoice.ID, 'Move portable data (optional)',
    'Import your existing LeetDesk data before the first launch.',
    'Close the portable app, then select its data folder (the one containing leetdesk.sqlite3).',
    False, '');
  MigrationPage.Add('Portable data folder:');
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result :=
    ((PageID = MigrationChoice.ID) or (PageID = MigrationPage.ID)) and
    (DirExists(ExpandConstant('{localappdata}\LeetDesk\data')) or
     ((PageID = MigrationPage.ID) and (MigrationChoice.SelectedValueIndex <> 1)));
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Source: String;
begin
  Result := True;
  if CurPageID <> MigrationPage.ID then
    Exit;
  Source := Trim(MigrationPage.Values[0]);
  if not FileExists(AddBackslash(Source) + 'leetdesk.sqlite3') then
  begin
    MsgBox('Select the portable data folder containing leetdesk.sqlite3.', mbError, MB_OK);
    Result := False;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Source: String;
  Code: Integer;
begin
  if (CurStep <> ssPostInstall) or WizardSilent then
    Exit;
  Source := Trim(MigrationPage.Values[0]);
  if (Source = '') or (MigrationChoice.SelectedValueIndex <> 1) then
    Exit;
  if not Exec(ExpandConstant('{app}\leetdesk.exe'),
      '--migrate-portable-data ' + AddQuotes(RemoveBackslashUnlessRoot(Source)),
      ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    SuppressibleMsgBox('Data was not imported. The original folder was not changed. See the LeetDesk README for manual migration and troubleshooting.',
      mbError, MB_OK, IDOK);
end;
