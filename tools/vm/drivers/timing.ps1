# Each record preserves the timestamps from one real submission at rank 950.
$env:ACONSOLE_TRACE='1'
$variant=Get-Content D:\timing
$minimal=$variant -like '*minimal'
if ($minimal) {
    Add-Type -OutputAssembly "$pwd\echo.exe" -OutputType ConsoleApplication -TypeDefinition @'
using System;
using System.Diagnostics;
using System.IO;
class Echo {
    public static void Main() {
        int n=0;
        File.WriteAllText(Path.Combine(Environment.GetEnvironmentVariable("LAB_DIR"),
            "open-"+Process.GetCurrentProcess().Id),"");
        while(true) {
            if (Console.ReadKey(true).KeyChar=='x') Console.Write("\r\nLAB{0:D8}!",++n);
        }
    }
}
'@
    $config="[shell]`nprogram="+(ConvertTo-Json -Compress "$pwd\echo.exe")+"`n"+$config.Substring($config.IndexOf('[window]'))
}
[IO.File]::WriteAllText("$pwd\trace.toml",$config)

function Times {
    $app.Refresh()
    $cpu=@($app.TotalProcessorTime.TotalMilliseconds,(Get-Process -Id $PID).TotalProcessorTime.TotalMilliseconds,0.0,0.0,0.0)
    foreach ($p in Get-Process -Name powershell,echo,conhost,OpenConsole -ErrorAction SilentlyContinue) {
        if ($p.Id -eq $PID) { continue }
        $index=if ($p.ProcessName -in 'conhost','OpenConsole') { 2 } elseif ($p.Id -eq $helper) { 3 } else { 4 }
        $cpu[$index]+=$p.TotalProcessorTime.TotalMilliseconds
    }
    return $cpu
}

function Measure-Keys($Label) {
    $records=[Collections.Generic.List[string]]::new()
    $count=1000
    $before=Times
    $elapsed=[Diagnostics.Stopwatch]::StartNew()
    $values=Latency $Label
    $elapsed.Stop()
    $after=Times
    if ($records.Count -ne $count -or $values.Count -ne $count) { throw 'missing' }
    $cpu=foreach ($i in 0..4) { [int]($after[$i]-$before[$i]) }
    $sorted=@($records | Sort-Object { [int]$_.Split(' ')[2] })
    $sample=$sorted[949].Split(' ')
    $last=$records[999].Split(' ')
    $slow=@($values | Where-Object { $_ -ge 100 }).Count
    $over=@($values | Where-Object { $_ -gt 16.7 }).Count
    # Count slow samples by their own intervals. A key can exceed more than
    # one bound, so these are independent counts rather than a partition.
    $readLate=0; $gpuLate=0; $gpuStall=0; $submitStall=0
    foreach ($record in $records) {
        $t=$record.Split(' ')
        if ([int]$t[6]-[int]$t[5] -gt 16700) { $readLate++ }
        if ([int]$t[12]-[int]$t[11] -gt 16700) { $gpuLate++ }
        if ([int]$t[12]-[int]$t[11] -ge 100000) { $gpuStall++ }
        if ([int]$t[2]-[int]$t[12] -ge 100000) { $submitStall++ }
    }
    $point=($sample[1..12] -join ' ')
    $counters=($last[13..16] -join ' ')
    $app.Refresh()
    $size=[int]($app.PrivateMemorySize64/1024)
    $port.WriteLine("timing $Label $point $counters $over $slow $($elapsed.ElapsedMilliseconds) $($cpu -join ' ') $size $($app.HandleCount) $readLate $gpuLate $gpuStall $submitStall")
    $script:runtime=$elapsed.ElapsedMilliseconds
}

function Run-Timing($Mode) {
    $script:ordinal=0
    $out="$pwd\$Mode.txt"
    $app=Start-Process .\aconsole.exe -ArgumentList '--config trace.toml' -PassThru -NoNewWindow -RedirectStandardOutput $out
    try {
        Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and (Test-Path open-*) } 40
        if (![LabInput]::SetWindowPos((Window),[IntPtr]::Zero,10,10,0,0,5)) { throw }
        $size=[LabInput]::Size((Window))
        if ($size[2] -ne 1460 -or $size[3] -lt 1006) { throw }
        $helper=[int](Get-ChildItem open-*).Name.Substring(5)
        $reader=[IO.StreamReader]::new([IO.File]::Open($out,'Open','Read','ReadWrite'))
        if ($reader.ReadLine() -notmatch '^adapter (Dx12|Gdi) Cpu$') { throw }
        if ($Mode -eq 'menu') {
            $bounds=[Windows.Forms.Screen]::PrimaryScreen.Bounds
            $port.WriteLine("env $($Matches[1]) Cpu $($bounds.Width) $($bounds.Height) $([Environment]::OSVersion.Version.Build)")
        }
        Start-Sleep -Seconds 5
        if ($Mode -eq 'menu') {
            Measure-Keys echo
            Measure-Keys menu
            $script:pause=$script:runtime
            Measure-Keys after_menu
        } elseif ($Mode -eq 'idle') {
            Measure-Keys control
            Start-Sleep -Milliseconds $script:pause
            Measure-Keys after_idle
        } else {
            foreach ($i in 1..9) { Send-Key 17,16,71 }
            Wait-Condition { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)").Count -ge 10 } 40
            Send-Key 18,49
            Start-Sleep -Seconds 8
            Measure-Keys background
        }
    } finally {
        if ($reader) { $reader.Dispose() }
        Stop-Terminal
        Remove-Item open-* -ErrorAction SilentlyContinue
    }
}
try {
    Run-Timing menu
    Run-Timing idle
    Run-Timing output
} catch {
    if ($_.Exception.Message -in 'tab_change','overlap','redraw','missing','duplicate','timeout','focus') {
        $reason=$_.Exception.Message
    }
    if (!$script:step) { $script:step="echo" }
    $port.WriteLine("failure $script:step $([int]$script:position) $($_.InvocationInfo.ScriptLineNumber)")
    throw
}
