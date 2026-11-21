@echo off
setlocal
set "SQU_INSTALL_FROM=%~dp0squ.exe"
powershell.exe -NoLogo -NoProfile -NonInteractive -Command ^
  "$ErrorActionPreference = 'Stop';" ^
  "$bin = Join-Path $env:LOCALAPPDATA 'Programs\Squirrel';" ^
  "$exe = Join-Path $bin 'squ.exe';" ^
  "if (-not [IO.File]::Exists($env:SQU_INSTALL_FROM)) { throw 'Extract install.cmd and squ.exe into the same folder.' };" ^
  "[void][IO.Directory]::CreateDirectory($bin);" ^
  "if ($env:SQU_INSTALL_FROM -ne $exe) {" ^
  "  $stage = Join-Path $bin ([guid]::NewGuid().ToString());" ^
  "  try {" ^
  "    [IO.File]::Copy($env:SQU_INSTALL_FROM, $stage);" ^
  "    if ([IO.File]::Exists($exe)) { [IO.File]::Replace($stage, $exe, [System.Management.Automation.Language.NullString]::Value) } else { [IO.File]::Move($stage, $exe) }" ^
  "  } finally { [IO.File]::Delete($stage) }" ^
  "};" ^
  "$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment');" ^
  "try {" ^
  "  $raw = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames');" ^
  "  $current = [string]$key.GetValue('Path', '');" ^
  "  $entries = @($current.Split(';') | ForEach-Object { $_.Trim().Trim([char]34).TrimEnd('\') });" ^
  "  if ($entries -notcontains $bin) {" ^
  "    $expand = $key.GetValueNames() -contains 'Path' -and $key.GetValueKind('Path') -eq 'ExpandString';" ^
  "    $new = (@($current, $bin) -ne '') -join ';';" ^
  "    [Environment]::SetEnvironmentVariable('Path', $new, 'User');" ^
  "    if ($expand) { $key.SetValue('Path', ((@($raw, $bin) -ne '') -join ';'), 'ExpandString') }" ^
  "  }" ^
  "} finally { $key.Dispose() };" ^
  "Write-Output 'Squirrel is installed. Open a new PowerShell or Command Prompt and type squ.'"
exit /b %errorlevel%
