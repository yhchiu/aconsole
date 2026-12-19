# Test the initial rendering path with a live PTY in each fresh process.
$port.WriteLine("env Dx12 Cpu 1600 1200 $([Environment]::OSVersion.Version.Build)")
foreach ($mode in 'pixels','legacy','native','native','legacy','pixels','gl','vulkan') {
    $info=[Diagnostics.ProcessStartInfo]::new("$pwd\aconsole.exe")
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    $info.RedirectStandardInput=$true
    $info.RedirectStandardOutput=$true
    $info.EnvironmentVariables['ACONSOLE_PROBE']=$mode
    if ($mode -in 'gl','vulkan') { $info.EnvironmentVariables['WGPU_BACKEND']=$mode }
    $app=[Diagnostics.Process]::Start($info)
    $result=@()
    try {
        while ($true) {
            $next=$app.StandardOutput.ReadLineAsync()
            if (!$next.Wait(30000)) { throw }
            $line=$next.Result
            if ($null -eq $line) { break }
            if ($line -ceq 'unavailable') {
                $result+=@('unavailable',0,0,0,0,0)
            } elseif ($line -cmatch '^adapter (Dx12|Gdi|Gl|Vulkan) Cpu$') {
                $result+=$Matches[1]
            } elseif ($line -cmatch '^first ([0-9]+)$') {
                $result+=$Matches[1]
            } elseif ($line -cmatch '^point (initial|zoom|recovered) 0 0 [01] 1$') {
                if ($Matches[1] -ne @{2='initial';4='zoom';5='recovered'}[$result.Count]) { throw }
                Start-Sleep -Milliseconds 150
                $app.Refresh()
                $result+=[long]($app.PrivateMemorySize64/1KB)
                if ($Matches[1] -eq 'initial') { $result+=[long]($app.PeakPagedMemorySize64/1KB) }
                $app.StandardInput.WriteLine('next')
            } else { throw }
        }
        if (!$app.WaitForExit(5000) -or $app.ExitCode -or $result.Count -ne 6) { throw }
        $port.WriteLine("startup $mode $($result -join ' ')")
    } finally { Stop-Terminal }
}
