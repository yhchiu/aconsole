$mode=Get-Content D:\reclaim
$info=[Diagnostics.ProcessStartInfo]::new("$pwd\aconsole.exe")
$info.UseShellExecute=$false
$info.CreateNoWindow=$true
$info.RedirectStandardInput=$true
$info.RedirectStandardOutput=$true
$info.EnvironmentVariables['ACONSOLE_PROBE']=$mode
$app=[Diagnostics.Process]::Start($info)
$reason='samples'
try {
    $next=$app.StandardOutput.ReadLineAsync()
    if (!$next.Wait(30000) -or $next.Result -cnotmatch '^adapter (Gdi Cpu|unknown unknown)$') { throw }
    $port.WriteLine("env $($Matches[1]) 1600 1200 $([Environment]::OSVersion.Version.Build)")
    $last=if ($mode -eq "reclaim-long") { 17 } else { 10 }
    foreach ($i in 0..$last) {
        $next=$app.StandardOutput.ReadLineAsync()
        if (!$next.Wait(240000) -or $next.Result -cnotmatch '^retired( [0-9]+){9}$') { throw }
        $line=$next.Result
        if ($i -eq 15) { Start-Sleep -Seconds 240 }
        $stats=Sample 60
        $private=[long]($stats[0]*1024)
        $working=[long]($stats[1]*1024)
        $app.Refresh()
        $children=@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='cmd.exe'").Count
        $port.WriteLine("$line 60 $private $working $($app.HandleCount) $($app.Threads.Count) $children")
        $app.StandardInput.WriteLine('next')
    }
    if (!$app.WaitForExit(10000) -or $app.ExitCode) { throw }
} catch {
    $port.WriteLine("failure cycles $i $($_.InvocationInfo.ScriptLineNumber)")
    throw
} finally { Stop-Terminal }
