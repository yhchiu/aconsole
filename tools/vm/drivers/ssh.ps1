. D:\input.ps1
$reason='artifact'
$media=(Get-PSDrive -Name D).Root
foreach ($name in 'aconsole.exe','windows-copy.ps1','clientkey','known_hosts') {
    Copy-Item "$media$name" . -Force
}
if (!("CopyDesktop" -as [type])) { & .\windows-copy.ps1 -App "$pwd\aconsole.exe" -DefinitionsOnly }
icacls.exe clientkey /inheritance:r /grant:r "$($env:USERNAME):(R)" | Out-Null
if ($LASTEXITCODE) { throw }
$startup=@'
Set-Location $PSScriptRoot
if (Test-Path receiver) {
    [Console]::Write('LOCAL')
    [Console]::ReadLine()
} else {
    ssh.exe -F none -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=known_hosts -o ServerAliveInterval=2 -o ServerAliveCountMax=2 -i clientkey -p 2222 -tt tester@192.0.2.2 /usr/local/bin/lab
    [Console]::Write("LINK-END-$LASTEXITCODE")
    [Console]::ReadLine()
}
'@
[IO.File]::WriteAllText("$pwd\connect.ps1",$startup)
$config=@"
[shell]
program="powershell.exe"
args=["-NoProfile","-ExecutionPolicy","Bypass","-File",$(ConvertTo-Json -Compress "$pwd\connect.ps1")]
[window]
initial_columns=80
initial_rows=24
[keys]
copy_tab="Ctrl+Shift+D"
[tabs]
confirm_close=false
"@
[IO.File]::WriteAllText("$pwd\ssh.toml",$config)
function Wait-Transfer($expected,$key) {
    $before=[CopyDesktop]::GetClipboardSequenceNumber()
    Send-Key $key
    Wait-Condition { [CopyDesktop]::GetClipboardSequenceNumber() -ne $before }
    if ([CopyDesktop]::Read($false) -cne $expected) { throw 'clipboard' }
}
$reason='guest'
$app=Start-Terminal ssh.toml
try {
    Wait-Page 'REMOTE' 30
    $port.WriteLine('remote')
    $row='0123456789'*8
    $first=$row+$row+'Z'
    $both=$first+[char]10+$row+'B'
    $reason='clipboard'
    $null=Window
    [LabInput]::Shift($false)
    try { [CopyDesktop]::Drag(12,52,20,100) } finally { [LabInput]::Shift($true) }
    Wait-Transfer $first @(17,16,67)
    Send-Key 27
    [IO.File]::WriteAllText("$pwd\receiver",'')
    Send-Key 17,16,84
    Wait-Page '^LOCAL$'
    Send-Key 18,49
    Wait-Page 'REMOTE'
    Wait-Transfer $first 65
    Send-Key 18,50
    Send-Key 17,16,86
    Send-Key 88
    $expected='LOCAL'+$first+'x'
    Wait-Page "^$expected$"
    Send-Key 18,49
    Wait-Transfer $both 66
    Send-Key 18,50
    Send-Key 17,16,86
    Send-Key 27
    Wait-Page "^$expected$"
    $port.WriteLine('osc')
    Send-Key 18,49
    Send-Key 66
    $reason='failed'
    Wait-Page 'ROW-1\b'
    Send-Key 34
    Wait-Page 'ROW-30\b'
    Send-Key 27
    Send-Key 16,186
    Send-Key 81
    Send-Key 13
    Wait-Page 'ROW-1\b'
    Send-Key 32
    Wait-Page 'ROW-30\b'
    Send-Key 81
    Wait-Page 'F10|Help'
    Send-Key 40
    Send-Key 81
    Wait-Page 'pick [a-f0-9]+ change-'
    Send-Key 16,186
    Send-Key 67
    Send-Key 81
    Send-Key 13
    Wait-Page 'REBASE-CANCELLED'
    $port.WriteLine('disconnect')
    Wait-Page 'LINK-END-255' 40
    Send-Key 18,50
    Send-Key 90
    Wait-Page ('^'+$expected+'z$')
    $port.WriteLine('isolated')
} catch {
    $port.WriteLine("line $($_.InvocationInfo.ScriptLineNumber)")
    if ($_.Exception.Message -like '*focus*') { $reason='focus' }
    throw
} finally { Stop-Terminal }
