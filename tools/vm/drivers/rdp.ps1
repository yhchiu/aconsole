. D:\input.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SessionDesktop {
    [DllImport("user32")] public static extern int GetSystemMetrics(int index);
    [DllImport("user32")] public static extern bool ShowWindowAsync(IntPtr h,int command);
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
foreach ($name in 'aconsole.exe','windows-copy.ps1','clientkey','known_hosts') { Copy-Item "D:\$name" . }
& .\windows-copy.ps1 -App "$pwd\aconsole.exe" -DefinitionsOnly
icacls.exe clientkey /inheritance:r /grant:r "$($env:USERNAME):(R)" | Out-Null
if ($LASTEXITCODE) { throw }
$reason='session'
if ((Get-Clipboard -Raw) -match '^(server|client|leave)[0-9a-f]{32}') { throw }
if (Test-Path "$env:TEMP\rdp-session") { throw }
[IO.File]::WriteAllText("$env:TEMP\rdp-session",$nonce)
$reason='environment'
$cert=Get-ChildItem 'Cert:\LocalMachine\Remote Desktop' | Sort-Object NotBefore -Descending | Select-Object -First 1
if (!$cert) { throw }
$thumb=[BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($cert.RawData)).Replace("-","")
$port.WriteLine("cert $thumb")
$profile=@'
Set-Location $PSScriptRoot
$mode=Get-Content mode
[Console]::Title="LAB-$mode"
if ($mode -eq 'local') {
    [Console]::Write("LOCAL-$PID")
    [Console]::ReadLine()
} else {
    $cmd=if ($mode -eq 'shell') { "tmux new-session -s shell 'echo SHELL; exec bash'"  } else { "tmux new-session -s edit 'exec vim -Nu NONE -i NONE -n +set\ showmode +startinsert'"  }
    ssh.exe -F none -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=known_hosts -i clientkey -p 2222 -tt tester@192.0.2.2 "TERM=xterm-256color $cmd"
}
'@
[IO.File]::WriteAllText("$pwd\profile.ps1",$profile)
$config=@"
[shell]
program="powershell.exe"
args=["-NoProfile","-ExecutionPolicy","Bypass","-File",$(ConvertTo-Json -Compress "$pwd\profile.ps1")]
[window]
initial_columns=80
initial_rows=18
[keys]
copy_tab="Ctrl+Shift+D"
[tabs]
confirm_close=false
"@
[IO.File]::WriteAllText("$pwd\rdp.toml",$config)
function Geometry {
    $panes=@(& ssh.exe -F none -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=known_hosts -i clientkey -p 2222 tester@192.0.2.2 "tmux list-clients -F '#{session_name} #{client_pid} #{client_width} #{client_height}'; tmux list-panes -a -F 'pane #{pane_pid}'" | Sort-Object)
    if ($LASTEXITCODE -or $panes.Count -ne 4) { throw }
    $bounds=[LabInput]::Size((Window))
    $cols=[Math]::Floor(($bounds[2]-20)/12)
    $rows=[Math]::Floor(($bounds[3]-46)/24)
    if (@($panes -match '^pane ').Count -ne 2) { throw }
    foreach ($pane in $panes) {
        if ($pane -match '^pane (\d+)$') { $Matches[1]; continue }
        if ($pane -notmatch "^(edit|shell) (\d+) $cols $rows$") { throw }
        $Matches[2]
    }
    $port.WriteLine("size $cols $rows")
}
function Title($mode) {
    Wait-Condition { $app.Refresh(); $app.MainWindowTitle -ceq "aconsole — LAB-$mode" }
}
$typed=''
$session=[Diagnostics.Process]::GetCurrentProcess().SessionId
$app=$null
try {
    foreach ($i in 0..2) {
        $reason='timeout'
        $end=[DateTime]::UtcNow.AddSeconds(310)
        $width=@(1440,1024,1280)[$i]
        $height=@(900,688,800)[$i]
        do {
            if ([DateTime]::UtcNow -gt $end) { throw }
            Start-Sleep -Milliseconds 500
        } until ([SessionDesktop]::GetSystemMetrics(0) -eq $width -and [SessionDesktop]::GetSystemMetrics(1) -eq $height)
        $reason='session'
        if ([Diagnostics.Process]::GetCurrentProcess().SessionId -ne $session) { throw }
        $port.WriteLine("connected$i")
        $reason='guest'
        Start-Sleep -Seconds 3
        if ($i -eq 0) {
            'local' | Set-Content mode
            $app=Start-Terminal rdp.toml
            [void][SessionDesktop]::ShowWindowAsync((Window),3)
            Wait-Page '^LOCAL-\d+$'
            $local=Copy-Page
            'shell' | Set-Content mode
            Send-Key 17,16,84
            Wait-Page 'SHELL' 30
            'edit' | Set-Content mode
            Send-Key 17,16,84
            Wait-Page 'No Name|INSERT|vim|~' 30
        }
        $reason='process'
        if ($app.HasExited) { throw }
        [void][SessionDesktop]::SetForegroundWindow($app.MainWindowHandle)
        Start-Sleep -Milliseconds 500
        Send-Key (65+$i)
        $typed+=[char](97+$i)
        Wait-Page ("(?m)^"+$typed+'\s')
        $reason='clipboard'
        $end=[DateTime]::UtcNow.AddSeconds(60)
        do {
            if ([DateTime]::UtcNow -gt $end) { throw }
            Set-Clipboard -Value "server$nonce$i"
            # Poll for the response before advertising again. Do not overwrite a
            # delayed client reply while the clipboard channel is initializing.
            $next=[DateTime]::UtcNow.AddSeconds(4)
            do {
                Start-Sleep -Milliseconds 200
                $received=(Get-Clipboard -Raw) -ceq "client$nonce$i"
            } until ($received -or [DateTime]::UtcNow -gt $next)
        } until ($received)
        $reason='process'
        if ($i -eq 2) {
            Send-Key 17,16,86
            $typed+="client$nonce$i"
            Wait-Page ("(?m)^"+$typed+'\s')
            $reason='environment'
            Send-Key 91,32
            Start-Sleep -Seconds 1
            Send-Key 83
            Send-Key 85
            Send-Key 51
            Send-Key 40
            Start-Sleep -Milliseconds 800
            Send-Key 49
            Send-Key 13
            $typed+='你'
            Wait-Page ("(?m)^"+$typed+'\s')
            Send-Key 91,32
            Start-Sleep -Seconds 1
            Send-Key 90
            $typed+='z'
            Wait-Page ("(?m)^"+$typed+'\s')
            $reason='process'
        }
        Send-Key 18,49
        Title local
        Wait-Page ('^'+$local+'$')
        Send-Key 18,50
        Title shell
        Wait-Page 'SHELL'
        Send-Key 18,51
        Title edit
        Wait-Page ("(?m)^"+$typed+'\s')
        $ids=(Geometry) -join ','
        if ($i -eq 0) { $initial=$ids }
        if ($ids -ne $initial) { throw }
        if ($i -eq 1) { Set-Clipboard -Value "leave$nonce" }
        $port.WriteLine("phase$i")
    }
} catch {
    $port.WriteLine('trace '+(($_.ScriptStackTrace -split '\r?\n' | ForEach-Object { ($_ -replace '\D','') }) -join '-'))
    throw
} finally { if ($app) { Stop-Terminal } }
