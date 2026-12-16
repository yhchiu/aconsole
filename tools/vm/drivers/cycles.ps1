. D:\input.ps1
$reason='process'
foreach ($shell in 'powershell.exe',$env:ACONSOLE_PWSH,$env:ACONSOLE_GIT_BASH) {
    if ($shell -eq $env:ACONSOLE_GIT_BASH) {
        $arguments = @('--noprofile','--norc','-c','printf "CHILD-%s" "$(</proc/$$/winpid)"; read -r answer')
    } else {
        $arguments = @('-NoProfile','-Command','[Console]::Write("CHILD-$PID"); [Console]::ReadLine()')
    }
    $config = @"
[shell]
program=$(ConvertTo-Json -Compress $shell)
args=$(ConvertTo-Json -Compress $arguments)
[window]
initial_columns=80
initial_rows=18
[tabs]
confirm_close=false
[keys]
copy_tab="Ctrl+Shift+D"
"@
    [IO.File]::WriteAllText("$pwd\cycle.toml",$config)
    $app = Start-Terminal cycle.toml
    try {
        Wait-Page '^CHILD-\d+$'
        $original = Copy-Page
        # First iteration is warm-up, followed by ten measured open/close pairs.
        foreach ($n in 0..10) {
            Send-Key 17,16,84
            Wait-Condition {
                $value = Copy-Page
                $value -ne $original -and $value -cmatch '^CHILD-\d+$'
            }
            $child = Get-Process -Id ([int](Copy-Page).Substring(6))
            try {
                Send-Key 13
                if (!$child.WaitForExit(15000)) { throw }
                Wait-Condition { (Copy-Page) -ceq $original }
            } finally { $child.Dispose() }
        }
        Send-Key 13
        if (!$app.WaitForExit(15000) -or $app.ExitCode) { throw }
        $port.WriteLine('cycles10')
    } finally { Stop-Terminal }
}
