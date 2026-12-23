$reason = 'artifact'
foreach ($name in 'aconsole.exe','conpty.exe','aconsole.toml','windows-copy.ps1') {
    Copy-Item "D:\$name" .
}
if (Test-Path "$env:TEMP\isolation-marker") { throw }
New-Item -ItemType File "$env:TEMP\isolation-marker" | Out-Null
$port.WriteLine('payload')
$reason = 'failed'
$tests = & .\conpty.exe --include-ignored --test-threads=1
if ($LASTEXITCODE -or !($tests -match 'test result: ok\. 3 passed; 0 failed; 0 ignored;')) { throw }
$port.WriteLine('conpty')
$reason = 'process'
(Get-Content .\aconsole.toml) -replace 'confirm_close = true','confirm_close = false' | Set-Content -Encoding Ascii smoke.toml
$app = Start-Process .\aconsole.exe -ArgumentList '--config smoke.toml' -PassThru -NoNewWindow
try {
    $limit = [DateTime]::UtcNow.AddSeconds(40)
    # The initial window can respond before the terminal sets its first title.
    do {
        Start-Sleep -Milliseconds 250
        $app.Refresh()
        if ($app.HasExited -or [DateTime]::UtcNow -gt $limit) { throw }
    } until ($app.MainWindowHandle -ne 0 -and $app.MainWindowTitle -clike 'aconsole — *' -and $app.Responding)
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(15000) -or $app.ExitCode) { throw }
} finally {
    if (!$app.HasExited) { $app.Kill() }
    $app.Dispose()
}
$port.WriteLine('window')
