. D:\input.ps1
$reason='failed'
$file="$pwd\tabs.toml"
$config=@'
[shell]
program="powershell.exe"
args=["-NoProfile","-Command","[Console]::Write('PAGE'); [Console]::ReadLine()"]
[window]
initial_columns=80
initial_rows=18
[tabs]
confirm_close=false
[keys]
copy_tab="Ctrl+Shift+D"
'@
[IO.File]::WriteAllText($file,$config)
$app=Start-Terminal tabs.toml
try {
    foreach ($i in 1..20) {
        if ($i -gt 1) { Send-Key 17,16,84 }
        Wait-Page '^PAGE$'
        foreach ($c in "$i".ToCharArray()) { Send-Key ([int]$c) }
        Wait-Page "^PAGE$i$"
    }
    foreach ($i in 1..20) {
        if ($i -le 10) { Send-Key 18,(48+($i%10)) }
        else { Send-Key 17,9 }
        Wait-Page "^PAGE$i$"
    }
    $changed=$config.Replace('Ctrl+Shift+D','F7') + "`n[keys.select_tab]`n19='F6'`n"
    [IO.File]::WriteAllText($file,$changed)
    Wait-Condition {
        Send-Key 117
        (Copy-Page @(118)) -ceq 'PAGE19'
    }
    Send-Key 18,49
    if ((Copy-Page @(118)) -cne 'PAGE1') { throw }
    Click-Point 65 16 8
    foreach ($n in 1..4) { Send-Key 40 }
    $before=[CopyDesktop]::GetClipboardSequenceNumber()
    Send-Key 13
    Wait-Condition { [CopyDesktop]::GetClipboardSequenceNumber() -ne $before }
    if ([CopyDesktop]::Read($false) -cne 'PAGE1') { throw }
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(20000)) { throw }
    $port.WriteLine('tabs20')
} finally { Stop-Terminal }
