# One desktop per run. The main terminal and its echo process stay alive.
$mode=Get-Content D:\idle
$visible=if ($mode.EndsWith('-bar')) { 'true' } else { 'false' }
$language='en'
$env:ACONSOLE_SETTINGS_FRAME='1'
$prefix=@"
[ui]
language="en"
show_menu_bar=$visible
[keys]
settings="F9"
"@
[IO.File]::WriteAllText("$pwd\bench.toml",$prefix+[Environment]::NewLine+$config)
$out="$pwd\idle.txt"
$app=Start-Process .\aconsole.exe -ArgumentList '--config bench.toml' -PassThru -NoNewWindow -RedirectStandardOutput $out
function Next-Record {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        $line=$reader.ReadLine()
        if ($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 20) { throw 'timeout' }
        if ($null -eq $line) { Start-Sleep -Milliseconds 10 }
    } while ($null -eq $line)
    return $line
}
function Measure-Editor {
    $before=(Sample 10 -CheckFocus)[0]
    Send-Key 120
    if ((Next-Record) -cne 'settings_frame') { throw 'missing' }
    Wait-Settings $true
    $null=$script:editor.Handle
    $terminal=@(); $settings=@(); $total=@()
    $timer=[Diagnostics.Stopwatch]::StartNew()
    foreach ($j in 0..29) {
        $null=Window
        $app.Refresh()
        $terminal+=($app.PrivateMemorySize64/1MB)
        $settings+=($script:editor.PrivateMemorySize64/1MB)
        $total+=($terminal[-1]+$settings[-1])
        if ([Math]::Abs($timer.Elapsed.TotalMilliseconds-100*$j) -ge 50) { throw 'timeout' }
        Start-Sleep -Milliseconds ([Math]::Max(0,100*($j+1)-[int]$timer.ElapsedMilliseconds))
    }
    Send-Key 27
    Wait-Settings $false 0
    $values=@($before,(Median $terminal),(Median $settings),(Median $total),($total | Measure-Object -Maximum).Maximum)
    $text=$values | ForEach-Object { ([double]$_).ToString('R',[Globalization.CultureInfo]::InvariantCulture) }
    $port.WriteLine("editor 10 $($total.Count) $($text -join ' ')")
}
try {
    $script:step='idle'; $script:position=0
    Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and (Test-Path open-*) } 40
    if (![LabInput]::SetWindowPos((Window),[IntPtr]::Zero,10,10,0,0,5)) { throw }
    $size=[LabInput]::Size((Window))
    if ($size[2] -ne 1460 -or $size[3] -lt 1006) { throw }
    $shell=Get-Process -Id ([int](Get-Item open-*).Name.Substring(5))
    $reader=[IO.StreamReader]::new([IO.File]::Open($out,'Open','Read','ReadWrite'))
    if ((Next-Record) -cnotmatch '^adapter (\w+) (\w+)$') { throw }
    $port.WriteLine("env $($Matches[1]) $($Matches[2]) 1600 1200 $([Environment]::OSVersion.Version.Build)")
    if ($mode.StartsWith('settings')) { Measure-Editor }
    Start-Sleep -Seconds $warm
    $sample=Sample $seconds -CheckFocus
    Stat private $seconds $sample[0]
    Stat working_set $seconds $sample[1]
    Stat cpu $seconds $sample[2]
    Latency echo
    if ($shell.HasExited) { throw 'missing' }
} catch {
    if ($_.Exception.Message -in 'missing','duplicate','timeout','focus','tab_change','overlap','redraw') {
        $reason=$_.Exception.Message
    }
    $port.WriteLine("failure $script:step $script:position $($_.InvocationInfo.ScriptLineNumber)")
    throw
} finally {
    if ($reader) { $reader.Dispose() }
    if ($shell) { $shell.Dispose() }
    Stop-Terminal
}
