# Every row gets a new terminal and foreground echo helper.
[IO.File]::WriteAllText("$pwd\output.ps1",@'
$rate=[int]$env:PROBE_RATE
$birth=[Diagnostics.Process]::GetCurrentProcess().StartTime.ToUniversalTime()
$clock=[Diagnostics.Stopwatch]::StartNew()
$checking=$false
$n=0; $last=0; $gap=0; $windows=0; $low=100000; $high=0; $lines=0
while ($true) {
    $sleep=[Math]::Floor(1000*$n/$rate-$clock.Elapsed.TotalMilliseconds)
    if ($sleep -gt 0) { [Threading.Thread]::Sleep([int]$sleep) }
    if ([IO.File]::Exists("$env:LAB_DIR\finish")) {
        $age=$clock.ElapsedMilliseconds-$last
        [IO.File]::WriteAllText("$env:LAB_DIR\stats-$PID","$first $gap $age $windows $low $high")
        break
    }
    if (!$checking -and $n -and [IO.File]::Exists("$env:LAB_DIR\begin")) {
        $checking=$true
        $clock.Restart()
        $n=0; $last=0; $gap=0; $lines=0
    }
    [Console]::WriteLine('OUTPUT')
    $now=$clock.ElapsedMilliseconds
    if (!$checking) {
        if (!$n) {
            $first=[int]([DateTime]::UtcNow-$birth).TotalMilliseconds
            [IO.File]::WriteAllText("$env:LAB_DIR\first-$PID","$first")
        }
        $n++
        continue
    }
    $gap=[Math]::Max([long]$gap,($now-$last))
    $last=$now
    while ($now -ge 1000*($windows+1)) {
        $low=[Math]::Min([int]$low,$lines)
        $high=[Math]::Max([int]$high,$lines)
        $windows++
        if ($windows -eq 3) { [IO.File]::WriteAllText("$env:LAB_DIR\ready-$PID","$gap $low $high") }
        $lines=0
    }
    $lines++
    $n++
}
'@)

function Probe($Name,$Pages,$Rate) {
    $script:ordinal=0
    $env:PROBE_RATE=$Rate
    $file="$pwd\probe.toml"
    $cfg=$config
    if ($Rate) {
        $cfg=$config.Substring(0,$config.IndexOf('[profiles.output]'))+@"
[profiles.output]
program="powershell.exe"
args=["-NoProfile","-ExecutionPolicy","Bypass","-File",$(ConvertTo-Json -Compress "$pwd\output.ps1")]
[keys.new_tab_profile]
output="Ctrl+Shift+G"
"@
    }
    [IO.File]::WriteAllText($file,$cfg)
    $out="$pwd\$Name.txt"
    $app=Start-Process .\aconsole.exe -ArgumentList '--config probe.toml' -PassThru -NoNewWindow -RedirectStandardOutput $out
    try {
        Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and (Test-Path open-*) } 40
        if (![LabInput]::SetWindowPos((Window),[IntPtr]::Zero,10,10,0,0,5)) { throw }
        $homeMarker=(Get-ChildItem open-*).Name.Substring(5)
        $size=[LabInput]::Size((Window))
        if ($size[2] -ne 1460 -or $size[3] -lt 1006) { throw }
        Start-Sleep -Seconds 3
        $reader=[IO.StreamReader]::new([IO.File]::Open($out,'Open','Read','ReadWrite'))
        if ($reader.ReadLine() -notmatch '^adapter (Dx12|Gdi) Cpu$') { throw }
        if ($Name -eq 'single') { $port.WriteLine("env $($Matches[1]) Cpu 1600 1200 $([Environment]::OSVersion.Version.Build)") }
        if ($Name -eq 'ordered') {
            $count=5
            $null=Latency echo
            $null=Latency menu
            $null=Latency after_menu
            Close-Extra (Open-Extra)
            $null=Sample 2
            $children=@(1..9 | ForEach-Object { Open-Extra })
            $null=Sample 2
            for ($idx=8;$idx -ge 0;$idx--) { Close-Extra $children[$idx] }
            $null=Sample 2
            foreach ($k in 1..2) {
                $child=Open-Extra
                Send-Key 89
                Wait-Condition { Test-Path produced }
                Remove-Item produced
                Close-Extra $child
            }
            $null=Sample 2
        }
        $steady=$Rate -and $Name -ne 'immediate'
        if ($Name -eq 'idle') {
            foreach ($i in 1..9) { $null=Open-Extra }
        } elseif ($Pages) {
            foreach ($i in 1..$Pages) { Send-Key 17,16,71 }
            Wait-Condition { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='powershell.exe'").Count -eq $Pages+1 } 40
            if ($steady) {
                Wait-Condition { @(Get-ChildItem first-*).Count -eq $Pages } 8
                Start-Sleep -Seconds 2
                [IO.File]::WriteAllText("$pwd\begin",'')
                Wait-Condition { @(Get-ChildItem ready-*).Count -eq $Pages } 6
                foreach ($row in Get-ChildItem ready-*) {
                    $birthFile=$row.FullName.Replace('ready-','first-')
                    if ([int][IO.File]::ReadAllText($birthFile) -gt 5000) { throw 'late' }
                    $gap,$low,$high=[IO.File]::ReadAllText($row.FullName).Split(' ')
                    if ([int]$gap -gt 500) { throw 'stopped' }
                    if (10*[int]$low -lt 9*$Rate -or 10*[int]$high -gt 11*$Rate) { throw 'rate' }
                }
            }
        }
        if ($Pages) { Send-Key 18,49 }
        if ($steady -or $Name -in 'single','idle') {
            Send-Key 89
            Wait-Condition { Test-Path produced }
            if ((Get-Content produced) -ne $homeMarker) { throw 'focus' }
            Remove-Item produced
        }
        $count=100
        $values=Latency background
        if ($steady) {
            [IO.File]::WriteAllText("$pwd\finish",'')
            Wait-Condition { @(Get-ChildItem stats-*).Count -eq $Pages } 3
            $index=0
            foreach ($record in Get-ChildItem stats-*) {
                if (!(Test-Path ($record.Name.Replace('stats-','ready-')))) { throw }
                $index++
                $port.WriteLine("rate $index $([IO.File]::ReadAllText($record.FullName))")
            }
        }
        $early=[int](1000*(@($values[0..4] | Sort-Object)[4]))
        $p95=[int](1000*(@($values | Sort-Object)[94]))
        $port.WriteLine("probe $Name $early $p95")
    } finally {
        if ($reader) { $reader.Dispose() }
        Stop-Terminal
    }
    Start-Sleep -Seconds 1
    Remove-Item open-*,stats-*,ready-*,first-*,begin,finish -ErrorAction SilentlyContinue
}

try {
    Probe single 0 0
    Probe idle 9 0
    Probe one 1 20
    Probe three 3 20
    Probe five 5 20
    Probe nine 9 20
    Probe total1 1 180
    Probe total3 3 60
    Probe total5 5 36
    Probe total9 9 20
    Probe immediate 9 20
    Probe legacy 9 0
    Probe ordered 9 0
} catch {
    if ($_.Exception.Message -in 'rate','late','stopped','focus') { $reason=$_.Exception.Message }
    $port.WriteLine("failure background 0 $($_.InvocationInfo.ScriptLineNumber)")
    throw
}
