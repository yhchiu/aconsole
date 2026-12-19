. D:\measurement.ps1
if (Test-Path D:\rebuild) {
    . D:\rebuild.ps1
    return
}
if (Test-Path D:\reclaim) {
    . D:\reclaim.ps1
    return
}
if (Test-Path D:\startup) {
    . D:\startup.ps1
    return
}
if (Test-Path D:\footprint) {
    . D:\footprint.ps1
    return
}
[IO.File]::WriteAllText("$pwd\echo.ps1",@'
$n=0
[IO.File]::WriteAllText("$env:LAB_DIR\open-$PID",'')
while ($true) {
    $k=[Console]::ReadKey($true)
    if ($k.KeyChar -ceq 'x') {
        $n++
        [Console]::Write(([string][char]13)+([string][char]10)+('LAB{0:D8}!' -f $n))
    } elseif ($k.KeyChar -ceq 'y') {
        [Console]::Write('Y')
        [IO.File]::WriteAllText("$env:LAB_DIR\produced",[string]$PID)
    } elseif ($k.KeyChar -ceq 'q') { break }
}
'@)
function Stat($Name,$N,$Value) {
    $text=([double]$Value).ToString('R',[Globalization.CultureInfo]::InvariantCulture)
    $port.WriteLine("stat $Name $N $text")
}
function Cross-Check {
    foreach ($phase in 'off','on','closed') {
        if ($phase -ne 'off') { Send-Key 17,16,73; Start-Sleep -Milliseconds 1500 }
        $filter="IDProcess=$($app.Id)"
        $before=Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter $filter
        $stats=Sample 4
        $after=Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter $filter
        if (!$before -or !$after) { throw }
        $cpu=100.0*($after.PercentProcessorTime-$before.PercentProcessorTime)/($after.Timestamp_Sys100NS-$before.Timestamp_Sys100NS)
        $values=@($stats[0],($before.PrivateBytes/1MB),$stats[2],$cpu) | ForEach-Object {
            ([double]$_).ToString('R',[Globalization.CultureInfo]::InvariantCulture)
        }
        $port.WriteLine("cross $phase $($values -join ' ')")
    }
}
$script:ordinal=0
function Latency($Name) {
    $values=@()
    foreach ($j in 0..$count) {
        $script:step=$Name
        $script:position=$j
        $keys=if ($Name -eq 'menu') { 17,16,77 } else { 88 }
        [LabInput]::Keys((Window),[int[]]$keys)
        $script:ordinal++
        $timer=[Diagnostics.Stopwatch]::StartNew()
        do {
            $reply=$reader.ReadLine()
            if ($timer.Elapsed.TotalSeconds -ge 5) { throw 'timeout' }
            if ($app.HasExited) { throw 'missing' }
            if ($null -eq $reply) { Start-Sleep -Milliseconds 5 }
        } while ($null -eq $reply)
        if ($reply -cmatch '^sample_invalid (tab_change|overlap|redraw|timeout)$') {
            throw $Matches[1]
        }
        if ($tracing) {
            if ($reply -cnotmatch '^verified_us( [0-9]+){17}$') { throw 'missing' }
            if ($j) { $records.Add($reply) }
            $reply=($reply.Split(' ')[0..2] -join ' ')
        }
        if ($reply -cnotmatch '^verified_us ([0-9]+) ([0-9]+)$') { throw 'missing' }
        if ([long]$Matches[1] -lt $script:ordinal) { throw 'duplicate' }
        if ([long]$Matches[1] -gt $script:ordinal) { throw 'missing' }
        if ([long]$Matches[2] -ge 5000000) { throw 'timeout' }
        if ($j) { $values+=([int]$Matches[2]/1000) }
        if ($Name -eq 'menu') { Send-Key 27 }
    }
    $script:step='tabs'
    $script:position=0
    if ($diagnostic) { return $values }
    Stat $Name $count (@($values | Sort-Object)[[Math]::Ceiling(.95*$count)-1])
}
function Batch-Sample($Index) {
    $size=(Sample $window)[0]
    $value=([double]$size).ToString('R',[Globalization.CultureInfo]::InvariantCulture)
    $app.Refresh()
    $port.WriteLine("cycle $Index $value $($app.HandleCount) $($app.Threads.Count)")
    return $size
}
function Open-Extra {
    $before=@(Get-ChildItem open-*)
    Send-Key 17,16,84
    Wait-Condition { @(Get-ChildItem open-*).Count -eq $before.Count+1 }
    $after=Get-ChildItem open-* | Where-Object { $before.Name -notcontains $_.Name }
    return Get-Process -Id ([int]$after.Name.Substring(5))
}
function Close-Extra($Child,[bool]$Cycle=$false) {
    if ($Cycle) { [LabInput]::Keys((Window),[int[]]@(81)) }
    else { Send-Key 81 }
    if (!$Child.WaitForExit(10000)) { throw }
    Remove-Item ("open-"+$Child.Id)
    $Child.Dispose()
}
$config=@"
[shell]
program="powershell.exe"
args=["-NoProfile","-ExecutionPolicy","Bypass","-File",$(ConvertTo-Json -Compress "$pwd\echo.ps1")]
[window]
initial_columns=120
initial_rows=40
[font]
size=14.0
[cursor]
blink=false
[tabs]
confirm_close=false
[profiles.output]
program="powershell.exe"
args=["-NoProfile","-Command","while (1) { [Console]::WriteLine('OUTPUT'); Start-Sleep -Milliseconds 50 }"]
[keys.new_tab_profile]
output="Ctrl+Shift+G"
"@
$reason='samples'
if (Test-Path D:\idle) {
    . D:\idle.ps1
    return
}
if (Test-Path D:\cost) {
    . D:\cost.ps1
    return
}
if (Test-Path D:\menus) {
    . D:\menus.ps1
    return
}
if (Test-Path D:\timing) {
    $diagnostic=$true
    $tracing=$true
    . D:\timing.ps1
    return
}
if (Test-Path D:\background) {
    $diagnostic=$true
    . D:\background.ps1
    return
}
foreach ($visible in 'true','false') {
    $prefix=if ($visible -eq 'true') { 'visible_' } else { '' }
    [IO.File]::WriteAllText("$pwd\bench.toml","[ui]\nshow_menu_bar=$visible\n".Replace('\n',([string][char]10))+$config)
    $out="$pwd\$visible.txt"
    $app=Start-Process .\aconsole.exe -ArgumentList '--config bench.toml' -PassThru -NoNewWindow -RedirectStandardOutput $out
    Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and (Test-Path open-*) } 40
    if (![LabInput]::SetWindowPos((Window),[IntPtr]::Zero,10,10,0,0,5)) { throw }
    $size=[LabInput]::Size((Window))
    if ($size[2] -ne 1460 -or $size[3] -lt 1006) { throw }
    Start-Sleep -Seconds $warm
    $sample=Sample $seconds
    Stat ($prefix+'private') $seconds $sample[0]
    Stat ($prefix+'cpu') $seconds $sample[2]
    if ($quick -and $visible -eq 'true') { Cross-Check }
    if ($visible -eq 'true') { Stop-Terminal; Remove-Item open-* }
}
Stat working_set $seconds $sample[1]
$reader=[IO.StreamReader]::new([IO.File]::Open($out,'Open','Read','ReadWrite'))
try {
    if ($reader.ReadLine() -notmatch '^adapter (\w+) (\w+)$') { throw }
    $port.WriteLine("env $($Matches[1]) $($Matches[2]) 1600 1200 $([Environment]::OSVersion.Version.Build)")
    Latency echo
    Latency menu
    Latency after_menu
    Close-Extra (Open-Extra)
    $one=(Sample $window)[0]
    $children=@(1..9 | ForEach-Object { Open-Extra })
    Stat tab_delta $window (((Sample $window)[0]-$one)/9)
    for ($idx=8;$idx -ge 0;$idx--) { Close-Extra $children[$idx] }
    $base=Batch-Sample 0
    $high=0
    $increasing=$true; $previous=$null
    $script:step='cycles'
    foreach ($j in 1..$batches) {
        foreach ($k in 1..$batch) {
            $script:position=($j-1)*$batch+$k
            $child=Open-Extra
            # Only one extra tab. Synchronize on output and child exit instead
            # of adding two fixed delays per iteration.
            [LabInput]::Keys((Window),[int[]]@(89))
            $timer=[Diagnostics.Stopwatch]::StartNew()
            while (!(Test-Path produced)) {
                if ($child.HasExited -or $timer.Elapsed.TotalSeconds -ge 10) { throw }
                Start-Sleep -Milliseconds 10
            }
            Remove-Item produced
            Close-Extra $child $true
        }
        $high=[Math]::Max([double]$high,((Batch-Sample $j)-$base))
        $app.Refresh()
        if ($null -ne $previous -and $app.HandleCount -le $previous) { $increasing=$false }
        $previous=$app.HandleCount
    }
    if (!$quick -and $increasing) { $reason='failed'; throw }
    Stat cycles $batches $high
    $script:step='outputs'
    $script:position=0
    foreach ($j in 1..9) { Send-Key 17,16,71 }
    Wait-Condition { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='powershell.exe'").Count -eq 10 } 40
    Send-Key 18,49
    Latency background
} catch {
    if ($_.Exception.Message -in 'tab_change','overlap','redraw','missing','duplicate','timeout','focus') {
        $reason=$_.Exception.Message
    }
    if ($reason -eq 'focus') {
        $other=Get-Process -Id ([LabInput]::Owner()) -ErrorAction SilentlyContinue
        $state=if ($app.HasExited) { 'exited' }
            elseif (!$other -or !$other.Id) { 'none' }
            elseif ($other.Id -eq $app.Id) { 'self' }
            elseif ($other.Name -in 'explorer','ShellExperienceHost','SearchHost') { 'desktop' }
            elseif ($other.Name -in 'conhost','powershell','WindowsTerminal') { 'console' }
            elseif ($other.Name -in 'sppuinotify','slui','wlms') { 'activation' }
            else { 'other' }
        $port.WriteLine("foreground $state")
    }
    if ($script:step) { $port.WriteLine("failure $script:step $script:position $($_.InvocationInfo.ScriptLineNumber)") }
    throw
} finally { $reader.Dispose(); Stop-Terminal }
