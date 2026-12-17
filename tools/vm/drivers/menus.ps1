$env:ACONSOLE_MENUS='1'
$cycles=(Get-Content D:\menus) -eq 'cycles'
$rounds=if ($cycles) { 1000 } else { 100 }
function Next-Record {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        $line=$reader.ReadLine()
        if ($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 5) { throw 'timeout' }
        if ($null -eq $line) { Start-Sleep -Milliseconds 5 }
    } while ($null -eq $line)
    return $line
}
function Menu-State($Root) {
    $line=Next-Record
    if ($line -cnotmatch '^menu_state( [0-9]+){12}$') { throw }
    $v=[int[]]($line.Split(' ')[1..12])
    if ($v[1] -ne $Root -or $v[2] -ne 120 -or $v[3] -ne 40) { throw }
    return $v
}
$roots=[ordered]@{panel=11;bar=0;terminal=9;tab=8;profile=6}
foreach ($mode in $roots.Keys) {
    $root=$roots[$mode]
    $i=0
    $visible=if ($mode -eq 'bar') { 'true' } else { 'false' }
    [IO.File]::WriteAllText("$pwd\bench.toml","[ui]`nshow_menu_bar=$visible`n"+$config)
    $out="$pwd\$mode.txt"
    $app=Start-Process .\aconsole.exe -ArgumentList '--config bench.toml' -PassThru -NoNewWindow -RedirectStandardOutput $out
    try {
        Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and (Test-Path open-*) } 40
        if (![LabInput]::SetWindowPos((Window),[IntPtr]::Zero,10,10,0,0,5)) { throw }
        $reader=[IO.StreamReader]::new([IO.File]::Open($out,'Open','Read','ReadWrite'))
        if ((Next-Record) -cnotmatch '^adapter (Gdi|Dx12) Cpu$') { throw }
        $port.WriteLine("env $($Matches[1]) Cpu 1600 1200 $([Environment]::OSVersion.Version.Build)")
        $state=Menu-State 99
        Start-Sleep -Seconds 3
        $values=@()
        foreach ($i in 0..$rounds) {
            switch ($mode) {
                'terminal' { [LabInput]::Click((Window),420,300,8,15,15) }
                'profile' { [LabInput]::Click((Window),$state[8],$state[9],8,15,15) }
                'tab' { [LabInput]::Click((Window),$state[10],$state[11],8,15,15) }
                default { [LabInput]::Keys((Window),[int[]]@(17,16,77)) }
            }
            if ((Next-Record) -cnotmatch '^verified_us ([0-9]+) ([0-9]+)$' -or [int]$Matches[1] -ne ($i+1) -or [int]$Matches[2] -ge 5000000) { throw }
            $elapsed=[int]$Matches[2]
            $opened=Menu-State $root
            if (!$i) { $cold=$elapsed; Start-Sleep -Seconds 3 }
            else { $values+=$elapsed }
            [LabInput]::Keys((Window),[int[]]@(27))
            $closed=Menu-State 99
            if (!$i) { $idle=$closed[0]-$opened[0]-1 }
            if ($cycles -and $i%100 -eq 0) {
                $app.Refresh()
                $port.WriteLine("menu_point $mode $i $($closed[7]) $([long]($app.PrivateMemorySize64/1KB)) $($app.HandleCount) $($app.Threads.Count)")
            }
        }
        if ($cycles) {
            $script:ordinal=$rounds+1
            $diagnostic=$true
            $replies=Latency after_menu
            $p95=($values | Sort-Object)[949]
            $echo=[int](1000*($replies | Sort-Object)[949])
            $port.WriteLine("menu_check $mode $($values.Count) $p95 $($replies.Count) $echo $idle")
            continue
        }
        $p95=($values | Sort-Object)[94]
        $port.WriteLine("menus $mode $($state[2..7] -join ' ') $($opened[7]) $cold $($values[0]) $p95 $idle")
    } catch {
        if ($_.Exception.Message -like '*focus*') { $reason='focus' }
        if ($_.Exception.Message -eq 'timeout') { $reason='timeout' }
        $port.WriteLine("failure $mode $i $($_.InvocationInfo.ScriptLineNumber)")
        throw
    } finally {
        if ($reader) { $reader.Dispose() }
        Stop-Terminal
        Remove-Item open-* -ErrorAction SilentlyContinue
    }
}
