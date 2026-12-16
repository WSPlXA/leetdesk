param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Verify
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$exePath = (Resolve-Path -LiteralPath $Exe).Path
$iss = Join-Path $root 'packaging/windows/LeetDesk.iss'
$version = [regex]::Match((Get-Content -Raw (Join-Path $root 'Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
if (!$version) { throw 'No stable package version in Cargo.toml' }
$iscc = @(
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6/ISCC.exe')
) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (!$iscc) { throw 'Inno Setup 6 compiler not found' }
& $iscc "/DAppVersion=$version" "/DBuildExe=$exePath" $iss
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed: $LASTEXITCODE" }
$setup = Join-Path $root 'dist-setup/LeetDesk-Setup-x64.exe'
if (!(Test-Path -LiteralPath $setup)) { throw 'Setup executable is missing' }

if (!$Verify) { return }
if (!$env:GITHUB_ACTIONS) { throw 'Run install verification only on a disposable GitHub Actions runner' }

# Do not let a Windows loader/crash dialog hang a non-interactive runner.
# This changes error reporting for this test process, not Windows security settings.
Add-Type @'
using System.Runtime.InteropServices;
public static class SetupTestErrorMode {
    [DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);
}
'@
[void][SetupTestErrorMode]::SetErrorMode(3)

function Run-Checked([string]$Program, [string[]]$Arguments, [int]$Expected = 0, [string]$WorkingDir = $root) {
    Write-Host "Running $Program $Arguments"
    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $Program
    $info.WorkingDirectory = $WorkingDir
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($arg in $Arguments) { $info.ArgumentList.Add($arg) }
    $proc = [System.Diagnostics.Process]::Start($info)
    $stdout = $proc.StandardOutput.ReadToEndAsync()
    $stderr = $proc.StandardError.ReadToEndAsync()
    if (!$proc.WaitForExit(120000)) {
        $proc.Refresh()
        Write-Host "PID $($proc.Id); window: $($proc.MainWindowTitle)"
        try { $proc.Modules | Select-Object -ExpandProperty ModuleName | Out-Host } catch {}
        $proc.Kill($true)
        throw "$Program $Arguments timed out"
    }
    $code = $proc.ExitCode
    Write-Host "Exit $code (0x$('{0:X8}' -f $code))"
    if ($stdout.IsCompletedSuccessfully) { Write-Host $stdout.Result }
    if ($stderr.IsCompletedSuccessfully) { Write-Host $stderr.Result }
    if ($code -ne $Expected) { throw "$Program $Arguments exited $code; expected $Expected" }
}

$app = Join-Path $env:LOCALAPPDATA 'Programs/LeetDesk'
$data = Join-Path $env:LOCALAPPDATA 'LeetDesk/data'
$installed = Join-Path $app 'leetdesk.exe'
$portable = Join-Path $env:RUNNER_TEMP 'LeetDesk Portable Test'
$oldData = Join-Path $portable 'data'
$db = 'leetdesk.sqlite3'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'LeetDesk.lnk'
$argsQuiet = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-')
if ((Test-Path $app) -or (Test-Path $data)) { throw 'Verification requires a clean runner' }
New-Item -Type Directory -Path $portable -Force | Out-Null
Copy-Item $exePath (Join-Path $portable 'leetdesk.exe')
$catalog = Join-Path $portable 'empty catalog.json'
Set-Content -LiteralPath $catalog -Value '[]' -Encoding ascii
Run-Checked (Join-Path $portable 'leetdesk.exe') @('--help') 0 $portable
Run-Checked (Join-Path $portable 'leetdesk.exe') @('--import-catalog', $catalog) 0 $portable
$oldHash = (Get-FileHash (Join-Path $oldData $db)).Hash
Set-Content (Join-Path $oldData 'note-fixture.md') 'portable note'
Run-Checked $setup $argsQuiet
if (!(Test-Path $link)) { throw 'Start menu shortcut not found' }
$shell = New-Object -ComObject WScript.Shell
if ($shell.CreateShortcut($link).TargetPath -ne $installed) { throw 'Incorrect shortcut target' }
Run-Checked $installed @('--migrate-portable-data', $oldData)
if ((Get-FileHash (Join-Path $data $db)).Hash -ne $oldHash) { throw 'Database not migrated intact' }
if ((Get-Content (Join-Path $data 'note-fixture.md')) -ne 'portable note') { throw 'Note not migrated' }
if ((Get-Content (Join-Path $oldData 'note-fixture.md')) -ne 'portable note') { throw 'Portable copy was changed' }
Set-Content (Join-Path $data 'note-fixture.md') 'modified installed note'
Run-Checked $installed @('--migrate-portable-data', $oldData) 1
Run-Checked $installed @('--import-catalog', $catalog)
if (Test-Path (Join-Path $app 'data')) { throw 'Installed application wrote into its binary directory' }
Run-Checked $setup $argsQuiet
if ((Get-Content (Join-Path $data 'note-fixture.md')) -ne 'modified installed note') { throw 'Reinstall changed user data' }
Run-Checked (Join-Path $app 'unins000.exe') $argsQuiet
if ((Test-Path $installed) -or (Test-Path $link)) { throw 'Uninstall left executable or shortcut' }
if ((Get-Content (Join-Path $data 'note-fixture.md')) -ne 'modified installed note') { throw 'Uninstall deleted or changed user data' }
