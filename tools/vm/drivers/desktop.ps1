. D:\smoke.ps1
$reason = 'artifact'
try {
    & .\windows-copy.ps1 -App "$pwd\aconsole.exe" -Pwsh "$pwd\missing.exe"
    throw 'Accepted missing shell'
} catch [System.Management.Automation.ItemNotFoundException] {}
$port.WriteLine('guard')
$reason = 'clipboard'
try {
    $results = @(& .\windows-copy.ps1 -App "$pwd\aconsole.exe" -CheckGuards)
    foreach ($width in 40,80,120) {
        foreach ($shell in 'windows','pwsh','bash') {
            if ($results -cnotcontains "$shell $width columns passed") { throw }
        }
    }
} catch {
    $port.WriteLine("line $($_.InvocationInfo.ScriptLineNumber)")
    if ($_.Exception.Message -eq 'Test window lost focus') { $reason = 'focus' }
    if ($_.Exception.Message -like '*scale desktop*') { $reason = 'environment' }
    throw
}
$port.WriteLine('copy9')
. D:\preferences.ps1
. D:\tabs.ps1
. D:\cycles.ps1
. D:\tui.ps1
