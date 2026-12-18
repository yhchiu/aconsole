. D:\measurement.ps1
$env:ACONSOLE_BENCH='budgets'
# Only emit whether Windows reports an active license. Never collect key data.
$activeOS=Get-CimInstance SoftwareLicensingProduct -Property LicenseStatus -Filter "Name LIKE 'Windows%' AND LicenseStatus=1"
$port.WriteLine("licensed "+[int][bool]$activeOS)
& D:\windows-copy.ps1 -App "$pwd\aconsole.exe" -DefinitionsOnly
$tabs=1; $blocks=6; $length=300; $keep=300
if ($quick) { $blocks=4; $length=3; $keep=3 }
if ($case -eq 'rotate') {
    $tabs=10; $blocks=72; $length=3600; $keep=60
    if ($quick) { $blocks=2; $length=12; $keep=2 }
}
$script:checkpoints=@()
function Snapshot($Tab) {
    $before=[CopyDesktop]::GetClipboardSequenceNumber()
    Send-Key 17,16,68
    Wait-Condition { [CopyDesktop]::GetClipboardSequenceNumber() -ne $before }
    $null=Window
    $rows=[CopyDesktop]::Read($false).Trim() -split "\r?\n"
    if ($rows.Length -lt 1039 -or $rows.Length -gt 1040) { throw }
    $first=[int]($rows[0].Split('-')[1])
    if ($first -le 1) { throw }
    for ($j=0;$j -lt 1039;$j++) {
        if (!$rows[$j].StartsWith(('{0:D2}-{1:D10}-' -f $Tab,($first+$j)))) { throw }
    }
    $record=Get-Content adapter -Tail 1
    if ($record -cnotmatch '^budget( [0-9]{1,10}){19,37}$') { throw }
    $port.WriteLine($record)
    $script:checkpoints+=($record.Split(' ')[8..11] -join ' ')
    return $first
}
function Set-Next($Number) {
    [IO.File]::WriteAllText("$pwd\next",[string]$Number)
    [IO.File]::WriteAllText("$pwd\active-$Number",'')
}
[IO.File]::WriteAllText("$pwd\soak.toml",@'
[shell]
program="powershell.exe"
args=["-NoProfile","-ExecutionPolicy","Bypass","-File","D:\\produce.ps1"]
[window]
initial_columns=120
initial_rows=40
[scrollback]
max_lines_per_tab=1000
[keys]
copy_tab="Ctrl+Shift+D"
'@)
Set-Next 1
$app=Start-Process .\aconsole.exe -ArgumentList '--config soak.toml' -PassThru -NoNewWindow -RedirectStandardOutput "$pwd\adapter"
try {
    Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and (Test-Path beat-1) } 60
    if (![LabInput]::SetWindowPos((Window),[IntPtr]::Zero,10,10,0,0,5)) { throw }
    $size=[LabInput]::Size((Window))
    if ($size[2] -ne 1460 -or $size[3] -lt 1006) { throw }
    if ((Get-Content adapter -First 1) -notmatch '^adapter (\w+) (\w+)$') { throw }
    $port.WriteLine("env $($Matches[1]) $($Matches[2]) 1600 1200 $([Environment]::OSVersion.Version.Build)")
    $reason='samples'
    $workers=@()
    foreach ($tab in 1..$tabs) {
        if ($tab -gt 1) {
            Set-Next $tab
            Send-Key 17,16,84
            Wait-Condition { Test-Path "beat-$tab" } 60
        }
        $workers+=Get-Process -Id ([int](Get-Content "beat-$tab"))
        Start-Sleep -Seconds 1
        $first=Snapshot $tab
        Start-Sleep -Milliseconds 500
        if ((Snapshot $tab) -le $first) { throw }
    }
    if (!$quick) {
        $a=(Sample 30)[0]
        $null=Snapshot $tabs
        $b=(Sample 30)[0]
        $null=Snapshot $tabs
        if ([Math]::Abs($b-$a) -gt [Math]::Max(10.0,$a*.05)) { throw }
        if ($checkpoints[-1] -ne $checkpoints[-2]) { throw }
    }
    $port.WriteLine("saturated $tabs")
    $duration=$length*$blocks
    $sizes=@(); $files=@(); $threads=@()
    $active=1
    if ($tabs -gt 1) { Remove-Item active-*; $active=0 }
    $clock=[Diagnostics.Stopwatch]::StartNew()
    for ($i=0;$i -lt $duration;$i++) {
        if ($tabs -gt 1) {
            $phase=if ($quick) { $i%12 } else { [int][Math]::Floor(($i%360)/30) }
            $target=if ($phase -lt 10) { $phase+1 } else { 0 }
            if ($active -ne $target) {
                if ($active) { Remove-Item "active-$active" }
                $active=$target
                if ($active) {
                    Set-Next $active
                    Send-Key 18,(48+$active%10)
                }
            }
        }
        $app.Refresh()
        foreach ($job in $workers) { if ($job.HasExited) { throw } }
        if ($app.HasExited -or $clock.Elapsed.TotalSeconds -ge ($i+.85)) { throw }
        if (($i%$length) -ge ($length-$keep)) {
            $sizes+=($app.PrivateMemorySize64/1MB).ToString('F3',[Globalization.CultureInfo]::InvariantCulture)
            $files+=$app.HandleCount
            $threads+=$app.Threads.Count
        }
        $end=$i+1
        if ($end%$length -eq 0) {
            $fd=[int](Median $files)
            $jobs=[int](Median $threads)
            $port.WriteLine("block $end $fd $jobs "+($sizes -join ' '))
            $sizes=@(); $files=@(); $threads=@()
        }
        Start-Sleep -Milliseconds ([Math]::Max(0,1000*$end-[int]$clock.ElapsedMilliseconds))
        if ($active -and ([DateTime]::UtcNow-[IO.File]::GetLastWriteTimeUtc("$pwd\beat-$active")).TotalSeconds -ge .85) { throw }
    }
    if ($clock.Elapsed.TotalSeconds -ge ($duration+1) -or (Snapshot $tabs) -le $first) { throw }
    $port.WriteLine("complete $duration")
} finally { Stop-Terminal }
