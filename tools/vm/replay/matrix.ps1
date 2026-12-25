$ErrorActionPreference='Stop'
$port=[IO.Ports.SerialPort]::new("COM1",115200)
$port.Open()
function Note([string]$value) { $port.WriteLine($value) }
function ReportError($err) {
    $what=$err.Exception.GetBaseException().Message
    if ($what -notmatch '^(focus|capture|timeout|width|prematch|mismatch|erase|stride|home|same|offset|condition|grid|copy|text|missing|cleanup)[-0-9]*$'){$what=$err.Exception.GetBaseException().GetType().Name}
    if ($what -eq "InvalidOperationException" -or $what -eq "Exception"){if ($err.Exception.Message -match "CS[0-9]+"){ Note "stage compile $($Matches[0])"}}
    Note "error $what $($err.InvocationInfo.ScriptLineNumber) $(($err.ScriptStackTrace -split '\r?\n'|ForEach-Object { $_ -replace '\D','' }) -join '-')"
}
try {
    Note "begin"
    . D:\input.ps1
    Add-Type -AssemblyName System.Windows.Forms,System.Drawing
    $limit=[DateTime]::UtcNow.AddMinutes(2)
    while ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Height -ne 1200) {
        if ([DateTime]::UtcNow -gt $limit) { throw }
        Start-Sleep -Milliseconds 500
    }
    Note 'stage desktop'
    Add-Type -Path D:\perf.cs
    $typing=Test-Path D:\edit
    if($typing){
        $line='a'+('x'*48)
        foreach($bad in @(('a'+$line),($line+'x'),$line.Substring(1),($line+"`n"+$line))){
            if([ScreenBench]::DraftLine($bad,$line)){throw 'text'}
        }
    }
    [void][ScreenBench]::SetCaretBlinkTime([uint32]::MaxValue)
    $base=(New-Item -ItemType Directory "$HOME\TerminalLab").FullName
    Set-Location $base
    foreach($d in 'PS Tools','Git Tools','WT'){
        robocopy "D:\$d" "$base\$d" /E /R:2 /W:2 /NFL /NDL /NJH /NJS /NP |Out-Null
        if ($LASTEXITCODE -gt 7) {throw 'copy'}
    }
    New-Item -Type File "$base\WT\.portable" |Out-Null
    New-Item -Type Directory "$base\WT\settings"|Out-Null
    Copy-Item D:\aconsole.exe,D:\codex.exe,D:\*.dll .
    $env:LAB_ROOT=$base
    $env:PATH="$base;$env:PATH"
    $env:LANG="C.UTF-8"
    $env:TERM='xterm-256color'
    $startup=@'
Set-Location $env:LAB_ROOT
[IO.File]::WriteAllText("$env:CODEX_HOME\grid","$([Console]::WindowWidth) $([Console]::WindowHeight) ps$($PSVersionTable.PSVersion.Major)")
& .\codex.exe --no-daemon --no-alt-screen -m offline
'@
    [IO.File]::WriteAllText("$pwd\child.ps1",$startup)
    $bash=@'
cd "$LAB_ROOT"
read h w < <(/usr/bin/stty size)
echo "$w $h bash" > "$CODEX_HOME/grid"
./codex.exe --no-daemon --no-alt-screen -m offline
'@
    [IO.File]::WriteAllText("$pwd\child.sh",$bash)
    $svc=[Offline]::new()
    $offline=@"
model_provider="offline"
check_for_update_on_startup=false
[model_providers.offline]
name="Offline"
base_url="http://127.0.0.1:$($svc.Port)/v1"
wire_api="responses"
requires_openai_auth=false
[projects.'$base']
trust_level="trusted"
"@
    $auto=Test-Path D:\autocopy
    $quick=Test-Path D:\short
    $n=0
    foreach ($pair in ((Get-Content D:\order.txt) -split ',')){
        $n++
        Note "step $pair"
        $env:CODEX_HOME=(New-Item -Type Directory "$base\home$n").FullName
        [IO.File]::WriteAllText("$env:CODEX_HOME\config.toml",$offline)
        [IO.File]::WriteAllText("$pwd\child.ps1",("`$env:LAB_ROOT='$base'"+"`n"+"`$env:CODEX_HOME='$env:CODEX_HOME'"+"`n"+$startup))
        [IO.File]::WriteAllText("$pwd\child.sh",("export LAB_ROOT='$base'"+"`n"+"export CODEX_HOME='$env:CODEX_HOME'"+"`n"+$bash))
        $win=$pair.StartsWith("w")
        $shell=$pair.Substring(1)
        $program="$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
        $par=@("-NoLogo","-NoProfile","-ExecutionPolicy","Bypass","-File","child.ps1")
        if($shell -eq "7"){$program="$base\PS Tools\pwsh.exe"}
        if($shell -eq "b"){
            $program="$base\Git Tools\bin\bash.exe"
            $par=@("--noprofile","--norc","child.sh")
        }
        $app=$null
        $test=$null
        try {
            if($win){
                $id=[guid]::NewGuid().ToString('B')
                $profile=@{guid=$id;name='Test';commandline=('"'+$program+'" '+($par -join ' '));startingDirectory=$base;font=@{face='Consolas';size=14};cursorShape='filledBox';padding="8";historySize=10000}
                $wt=@{defaultProfile=$id;copyOnSelect=$auto;copyFormatting=$false;initialCols=120;initialRows=40;launchMode='default';showTerminalTitleInTitlebar=$false;disableAnimations=$true;profiles=@{list=@($profile)};firstWindowPreference='defaultProfile';actions=@(@{command='selectAll';keys='ctrl+shift+a'},@{command='copy';keys='ctrl+shift+c'},@{command='scrollToTop';keys='ctrl+shift+home'},@{command='scrollToBottom';keys='ctrl+shift+end'},@{command='scrollUpPage';keys='shift+pgup'},@{command='scrollDownPage';keys='shift+pgdn'},@{command='paste';keys='ctrl+shift+v'})}
                [IO.File]::WriteAllText("$base\WT\settings\settings.json",($wt|ConvertTo-Json -Depth 8))
                $app=Start-Process "$base\WT\WindowsTerminal.exe" -ArgumentList '-w new --size 120,40 new-tab -p Test' -PassThru
            }else{
                $config=@"
[shell]
program='$program'
args=$($par|ConvertTo-Json -Compress)
[font]
family="Consolas"
size=14.0
[window]
initial_columns=120
initial_rows=40
[tabs]
confirm_close=false
[cursor]
blink=false
[clipboard]
copy_on_select=$($auto.ToString().ToLowerInvariant())
[keys]
copy_tab="Ctrl+Shift+D"
"@
                [IO.File]::WriteAllText("$base\bench.toml",$config)
                $app=Start-Process ".\aconsole.exe" -ArgumentList '--config bench.toml' -PassThru
            }
            $null=$app.Handle
            if ($win) {
                $deadline=[datetime]::UtcNow.AddSeconds(45)
                do {
                    Start-Sleep -Milliseconds 250
                    $wtApp=Get-Process -Name WindowsTerminal -ErrorAction SilentlyContinue|Where-Object {$_.MainWindowHandle -ne 0 -and $_.Id -eq [LabInput]::Owner() }|Select-Object -First 1
                } until($wtApp -or [datetime]::UtcNow -gt $deadline)
                if(!$wtApp){throw 'focus'}
                $app.Dispose()
                $app=$wtApp
                $null=$app.Handle
            } else {
                Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and $app.Id -eq [LabInput]::Owner() } 40
            }
            if (![LabInput]::SetWindowPos((Window), [IntPtr]::Zero,12,12,0,0,5)) {throw 'move'}
            Wait-Condition {Test-Path "$env:CODEX_HOME\grid"} 40
            Start-Sleep -Seconds 21
            $grid=(Get-Content "$env:CODEX_HOME\grid").Trim()
            $dims=[LabInput]::Size((Window))
            Note "grid $grid $($dims[2]) $($dims[3])"
            Send-Key 83
            Start-Sleep -Milliseconds 600
            Send-Key 13
            if($grid -notmatch '^120 40 '){throw 'grid'}
            $test=[ScreenBench]::new((Window))
            Wait-Condition { $test.Ready() } 85
            Start-Sleep -Seconds 6
            Note "stage response $pair $($svc.hits)"
            $test.Distance=[int](Get-Content D:\distance.txt)
            $test.Bounds($win)
            $test.auto=$auto
            $test.loops=10
            if ($quick){$test.loops=2}
            if (!$auto -and !$typing){$test.All()}
            Note "calib $pair $($test.log)"
            $tasks=@("Highlight","Short","Edge","Jump","Range")
            if($auto){$tasks=@("Short","Jump")}
            if($typing){$tasks=@("Typing","Edit")}
            foreach ($op in $tasks){
                try{
                    switch ($op) {
                        "Typing" {$test.Typing()}
                        "Edit" {
                            $test.Down()
                            Start-Sleep -Seconds 2
                            [Windows.Forms.Clipboard]::SetText($test.Draft)
                            $test.Editing()
                        }
                        "Highlight" {$test.Highlight()}
                        "Edge" {$test.Drag($op, $(if ($quick){1}else{5}))}
                        "Range" {$test.Drag($op, $(if ($quick){1}else{6}))}
                        default {$test.Drag($op,$test.loops)}
                    }
                    Note "verify $pair $op $($test.log)"
                }catch{
                    Note "stage fail $pair $op $($test.log)"
                    throw
                }
            }
            foreach($label in $test.Metrics.Keys){
                Note "metric $pair $label $($test.Times($test.Metrics[$label]))"
            }
            Note "ok $pair"
        }catch{
            ReportError $_
            if ($test){Note "calib $($test.log)"}
            throw
        }finally {
            if ($test){$test.Dispose()}
            if ($app){
                if(!$app.HasExited){$app.Kill();$app.WaitForExit()}
                $app.Dispose()
            }
            Start-Sleep -Seconds 2
            if(Get-Process codex,WindowsTerminal,aconsole -ErrorAction SilentlyContinue){
                throw "cleanup"
            }
        }
    }
    Note "done"
} catch {
    ReportError $_
    Note "failure"
} finally {
    $port.Close()
    Start-Sleep -Seconds 2
}
