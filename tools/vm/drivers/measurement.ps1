. D:\input.ps1
Add-Type -AssemblyName System.Windows.Forms
$reason='environment'
$limit=[DateTime]::UtcNow.AddMinutes(2)
$height=1200
if ((Test-Path D:\timing) -and (Get-Content D:\timing) -like 'console*') { $height=800 }
while ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Height -ne $height) {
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
function Assert-BenchmarkGrid([bool]$ShowMenuBar=$false) {
    # Accept the current 14 pt grid and the fixed-ratio reference build.
    $size=[LabInput]::Size((Window))
    $row=switch ($size[2]) {
        1340 { 26 } # 120 columns of 11 px plus padding
        1460 { 24 } # 120 columns of 12 px plus padding
        default { throw 'Unexpected terminal width' }
    }
    $height=41*$row+22
    if ($ShowMenuBar) { $height+=$row+8 }
    if ($size[3] -ne $height) { throw 'Unexpected terminal height' }
}
function Median($Values) {
    $list=@($Values | Sort-Object)
    return ($list[[Math]::Floor(($list.Count-1)/2)]+$list[[Math]::Floor($list.Count/2)])/2
}
function Sample($N,[switch]$CheckFocus) {
    $app.Refresh()
    $before=$app.TotalProcessorTime
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $private=@(); $working=@()
    foreach ($j in 1..$N) {
        if ($CheckFocus) { $null=Window }
        $app.Refresh()
        if ($app.HasExited -or $clock.Elapsed.TotalSeconds -gt $j-.15) { throw }
        $private+=($app.PrivateMemorySize64/1MB)
        $working+=($app.WorkingSet64/1MB)
        Start-Sleep -Milliseconds ([Math]::Max(0,1000*$j-[int]$clock.ElapsedMilliseconds))
    }
    $app.Refresh()
    return @((Median $private),(Median $working),(100*($app.TotalProcessorTime-$before).TotalSeconds/$clock.Elapsed.TotalSeconds))
}
