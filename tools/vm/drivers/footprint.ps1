. D:\address.ps1
$device=$null
foreach ($mode in 'base','repeat','larger','font') {
    $info=[Diagnostics.ProcessStartInfo]::new("$pwd\aconsole.exe")
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    $info.RedirectStandardInput=$true
    $info.RedirectStandardOutput=$true
    $info.EnvironmentVariables['ACONSOLE_PROBE']=$mode
    $app=[Diagnostics.Process]::Start($info)
    $adapters=0
    try {
        while ($true) {
            $next=$app.StandardOutput.ReadLineAsync()
            if (!$next.Wait(30000)) { throw }
            $line=$next.Result
            if ($null -eq $line) { break }
            if ($line -cmatch '^adapter Dx12 (Cpu|DiscreteGpu|IntegratedGpu|VirtualGpu)$') {
                $adapters++
                if (!$device) {
                    $device=$Matches[1]
                    $port.WriteLine("env Dx12 $device 1600 1200 $([Environment]::OSVersion.Version.Build)")
                } elseif ($Matches[1] -ne $device) { throw }
                continue
            }
            if ($line -cnotmatch '^point ([a-z]+( [0-9]+){4})$') { throw }
            $point=$Matches[1]
            if ($point.StartsWith('released ')) { Start-Sleep -Seconds 2 }
            else { Start-Sleep -Milliseconds 120 }
            $app.Refresh()
            $mem=([AddressSpace]::Count($app.Handle))[0..4]
            $private=[long]($app.PrivateMemorySize64/1KB)
            $working=[long]($app.WorkingSet64/1KB)
            $port.WriteLine("footprint $mode $point $($mem -join ' ') $private $working $($app.HandleCount) $($app.Threads.Count)")
            $app.StandardInput.WriteLine('next')
        }
        if (!$app.WaitForExit(5000) -or $app.ExitCode -or $adapters -ne 2) { throw }
    } finally { Stop-Terminal }
}
