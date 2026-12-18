. D:\address.ps1
$reason='samples'
foreach ($mode in 'minimal','app') {
    $info=[Diagnostics.ProcessStartInfo]::new("$pwd\aconsole.exe")
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    $info.RedirectStandardInput=$true
    $info.RedirectStandardOutput=$true
    $info.EnvironmentVariables['ACONSOLE_PROBE']="rebuild-$mode"
    $info.EnvironmentVariables['WGPU_BACKEND']='dx12'
    $app=[Diagnostics.Process]::Start($info)
    try {
        $next=$app.StandardOutput.ReadLineAsync()
        if (!$next.Wait(60000) -or $next.Result -cne 'adapter Dx12 Cpu') { throw }
        $port.WriteLine("env Dx12 Cpu 1600 1200 $([Environment]::OSVersion.Version.Build)")
        foreach ($i in 1..50) {
            $next=$app.StandardOutput.ReadLineAsync()
            if (!$next.Wait(120000) -or $next.Result -cnotmatch '^rebuild( [0-9]+){8}$') { throw }
            $values=$next.Result.Substring(8)
            $heap=$app.StandardOutput.ReadLine()
            if ($heap -cnotmatch '^heap( [0-9]+){3}$') { throw }
            $app.Refresh()
            $code=([AddressSpace]::Count($app.Handle))[5]
            $private=[long]($app.PrivateMemorySize64/1KB)
            $working=[long]($app.WorkingSet64/1KB)
            $port.WriteLine("rebuild $mode $values $($heap.Substring(5)) $private $code $working $($app.HandleCount) $($app.Threads.Count)")
            $app.StandardInput.WriteLine('next')
        }
        if (!$app.WaitForExit(10000) -or $app.ExitCode) { throw }
    } catch {
        $port.WriteLine("failure $mode $i $($_.InvocationInfo.ScriptLineNumber)")
        throw
    } finally { Stop-Terminal }
}
