. D:\input.ps1
$reason = 'artifact'
$media = ([IO.Path]::GetPathRoot((Get-PSDrive -Name D).Root))
$env:PATH = "$media;$env:PATH"
$env:CODEX_HOME = (New-Item -ItemType Directory (Join-Path $pwd ([IO.Path]::GetRandomFileName()))).FullName
$env:LAB_MEDIA = $env:CODEX_HOME
robocopy "$($media)nvim-win64" "$env:LAB_MEDIA\nvim-win64" /E /R:3 /W:2 /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -gt 7) { throw }
Copy-Item "$($media)*.dll" "$env:LAB_MEDIA\nvim-win64\bin"
Copy-Item "$($media)codex.exe" $env:LAB_MEDIA
$startup=@'
$ErrorActionPreference = 'Stop'
Add-Content starts.txt 'START'
& "$env:LAB_MEDIA\nvim-win64\bin\nvim.exe" --clean -n --cmd "autocmd VimEnter * call writefile(['ready'], 'nvim.ready')" sample.txt
if ($LASTEXITCODE) { [Console]::WriteLine("NVIM-$LASTEXITCODE"); exit 11 }
[Console]::WriteLine('EDITOR-DONE')
& "$env:LAB_MEDIA\codex.exe"
[Console]::Write('CLI-DONE')
[Console]::ReadLine()
'@
[IO.File]::WriteAllText("$pwd\program.ps1",$startup)
[IO.File]::WriteAllLines("$pwd\sample.txt",[string[]](1..200 | ForEach-Object { "ROW-$_" }))
[IO.File]::WriteAllText("$pwd\starts.txt",'')
$config=@'
[shell]
program="powershell.exe"
args=["-NoProfile","-ExecutionPolicy","Bypass","-File","program.ps1"]
[window]
initial_columns=80
initial_rows=24
[tabs]
confirm_close=false
[keys]
copy_tab="Ctrl+Shift+D"
'@
[IO.File]::WriteAllText("$pwd\tui.toml",$config)
$port.WriteLine('tui-tools')
$reason='guest'
$app=Start-Terminal tui.toml
try {
    Wait-Condition { Test-Path nvim.ready } 75
    $port.WriteLine('editor-ready')
    $reason='clipboard'
    Wait-Page 'ROW-1\b' 75
    $port.WriteLine('editor')
    $reason='failed'
    Send-Key 34
    Wait-Page 'ROW-30\b'
    Send-Key 17,16,123
    Send-Key 17,16,84
    Send-Key 17,16,123
    Send-Key 27
    Send-Key 16,186
    Send-Key 81
    Send-Key 16,49
    Send-Key 13
    Wait-Page '(?i)welcome to codex|sign in with chatgpt' 30
    $port.WriteLine('cli')
    Send-Key 40
    Send-Key 38
    Send-Key 17,16,123
    Send-Key 17,16,84
    Send-Key 17,16,123
    Start-Sleep -Milliseconds 700
    if (@(Get-Content starts.txt).Count -ne 1) { throw }
    Wait-Page '(?i)welcome to codex|sign in with chatgpt'
    Send-Key 17,67
    Wait-Page 'CLI-DONE'
    Send-Key 88
    Wait-Page 'CLI-DONEx'
    Send-Key 13
    if (!$app.WaitForExit(15000) -or $app.ExitCode) { throw }
    $port.WriteLine('tui2')
} finally { Stop-Terminal }
