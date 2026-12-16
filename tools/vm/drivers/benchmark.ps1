. D:\input.ps1
Add-Type -AssemblyName System.Windows.Forms
$reason='environment'
$limit=[DateTime]::UtcNow.AddMinutes(2)
while ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Height -ne 1200) {
    if ([DateTime]::UtcNow -gt $limit) { throw }
    Start-Sleep -Milliseconds 500
}
Start-Sleep -Seconds 2
$quick=Test-Path D:\quick
$warm=60; $seconds=300; $window=60; $count=1000; $batches=10; $batch=100
if ($quick) { $warm=3; $seconds=3; $window=2; $count=5; $batches=1; $batch=2 }
Copy-Item D:\aconsole.exe .
$env:ACONSOLE_BENCH='verified'
$env:LAB_DIR=$pwd.Path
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
        [IO.File]::WriteAllText("$env:LAB_DIR\produced",'')
    } elseif ($k.KeyChar -ceq 'q') { break }
}
'@)
function Stat($Name,$N,$Value) {
    $text=([double]$Value).ToString('R',[Globalization.CultureInfo]::InvariantCulture)
    $port.WriteLine("stat $Name $N $text")
}
function Median($Values) {
    $list=@($Values | Sort-Object)
    return ($list[[Math]::Floor(($list.Count-1)/2)]+$list[[Math]::Floor($list.Count/2)])/2
}
function Sample($N) {
    $app.Refresh()
    $before=$app.TotalProcessorTime
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $private=@(); $working=@()
    foreach ($j in 1..$N) {
        $app.Refresh()
        if ($app.HasExited -or $clock.Elapsed.TotalSeconds -gt $j-.15) { throw }
        $private+=($app.PrivateMemorySize64/1MB)
        $working+=($app.WorkingSet64/1MB)
        Start-Sleep -Milliseconds ([Math]::Max(0,1000*$j-[int]$clock.ElapsedMilliseconds))
    }
    $app.Refresh()
    return @((Median $private),(Median $working),(100*($app.TotalProcessorTime-$before).TotalSeconds/$clock.Elapsed.TotalSeconds))
}
function Latency($Name) {
    $values=@()
    foreach ($j in 0..$count) {
        $keys=if ($Name -eq 'menu') { 17,16,77 } else { 88 }
        [LabInput]::Keys((Window),[int[]]$keys)
        $end=[DateTime]::UtcNow.AddSeconds(5)
        do {
            $reply=$reader.ReadLine()
            if ([DateTime]::UtcNow -gt $end) { throw }
            if ($null -eq $reply) { Start-Sleep -Milliseconds 5 }
        } while ($null -eq $reply)
        if ($reply -notmatch '^verified_us (\d+)$') { throw }
        if ($j) { $values+=([int]$Matches[1]/1000) }
        if ($Name -eq 'menu') { Send-Key 27 }
    }
    Stat $Name $count (@($values | Sort-Object)[[Math]::Ceiling(.95*$count)-1])
}
function Open-Extra {
    $before=@(Get-ChildItem open-*)
    Send-Key 17,16,84
    Wait-Condition { @(Get-ChildItem open-*).Count -eq $before.Count+1 }
    $after=Get-ChildItem open-* | Where-Object { $before.Name -notcontains $_.Name }
    return Get-Process -Id ([int]$after.Name.Substring(5))
}
function Close-Extra($Child) {
    Send-Key 81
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
[tabs]
confirm_close=false
[profiles.output]
program="powershell.exe"
args=["-NoProfile","-Command","while (1) { [Console]::WriteLine('OUTPUT'); Start-Sleep -Milliseconds 50 }"]
[keys.new_tab_profile]
output="Ctrl+Shift+G"
"@
$reason='samples'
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
    $base=(Sample $window)[0]
    $high=0
    $increasing=$true; $previous=$null
    foreach ($j in 1..$batches) {
        foreach ($k in 1..$batch) {
            $child=Open-Extra
            Send-Key 89
            Wait-Condition { Test-Path produced }
            Remove-Item produced
            Close-Extra $child
        }
        $high=[Math]::Max([double]$high,((Sample $window)[0]-$base))
        $app.Refresh()
        if ($null -ne $previous -and $app.HandleCount -le $previous) { $increasing=$false }
        $previous=$app.HandleCount
    }
    if (!$quick -and $increasing) { $reason='failed'; throw }
    Stat cycles $batches $high
    foreach ($j in 1..9) { Send-Key 17,16,71 }
    Wait-Condition { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='powershell.exe'").Count -eq 10 } 40
    Send-Key 18,49
    Latency background
} finally { $reader.Dispose(); Stop-Terminal }
