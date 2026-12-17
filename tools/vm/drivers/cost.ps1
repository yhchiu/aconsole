& D:\windows-copy.ps1 -App "$pwd\aconsole.exe" -DefinitionsOnly
Add-Type -OutputAssembly "$pwd\lines.exe" -OutputType ConsoleApplication -TypeDefinition @'
using System;
using System.Threading;
using System.Diagnostics;
using System.IO;
using System.IO.MemoryMappedFiles;
class Lines {
    static void Output(int n,MemoryMappedViewAccessor state) {
        Console.WriteLine("#"+new string((char)(65+n%26),54)+n.ToString("D8")+"!");
        state.Write(0,n);
    }
    public static void Main() {
        var dir=Environment.GetEnvironmentVariable("LAB_DIR");
        var name=Environment.GetEnvironmentVariable("ACONSOLE_COST");
        using (var file=MemoryMappedFile.OpenExisting("Local\\aconsole-cost"))
        using (var state=file.CreateViewAccessor()) {
            File.WriteAllText(Path.Combine(dir,"worker"),Process.GetCurrentProcess().Id.ToString());
            int n=0;
            var clock=Stopwatch.StartNew();
            if(name!="idle") {
                while(n<1200) {
                    Thread.Sleep(Math.Max(0,n*10-(int)clock.ElapsedMilliseconds));
                    Output(++n,state);
                }
            }
            while(state.ReadInt32(4)==0) Thread.Sleep(10);
            clock.Restart();
            int step=name=="slow"?50:10;
            while(state.ReadInt32(4)==1 && name!="idle") {
                Thread.Sleep(Math.Max(0,(n-1200)*step-(int)clock.ElapsedMilliseconds));
                Output(++n,state);
            }
            state.Write(8,1);
            Thread.Sleep(60000);
        }
    }
}
'@
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class CostWindow {
    [DllImport("user32")] public static extern bool ShowWindowAsync(IntPtr h,int cmd);
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32")] public static extern bool IsIconic(IntPtr h);
}
'@
function Cost-Line {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        $reply=$reader.ReadLine()
        if ($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 5) { throw 'timeout' }
        if ($null -eq $reply) { Start-Sleep -Milliseconds 5 }
    } while ($null -eq $reply)
    return $reply
}
function Cost-Point {
    $row=Cost-Line
    if ($row -cnotmatch '^cost( [0-9]+){9}$') { throw }
    $v=[long[]]($row.Split(' ')[1..9])
    if ($v[6] -or $v[8] -gt 500) { throw }
    return $v
}
function Sample-Cost {
    $point=Cost-Point
    $app.Refresh(); $producer.Refresh()
    $hostTime=0
    foreach ($p in Get-Process -Name conhost,OpenConsole -ErrorAction SilentlyContinue) {
        $hostTime+=$p.TotalProcessorTime.Ticks
    }
    return [long[]]@($timer.ElapsedMilliseconds,$state.ReadInt32(0),$point[0],$point[1],$point[2],
        $app.TotalProcessorTime.Ticks,$producer.TotalProcessorTime.Ticks,$hostTime,
        (Get-Process -Id $PID).TotalProcessorTime.Ticks,$point[3],$point[4],$point[5],$point[7])
}
function Check-Rows {
    $screen=(Copy-Page).Trim() -split "\r?\n"
    if ($screen.Count -ne 1039) { throw }
    $expected=$state.ReadInt32(0)-1038
    foreach ($row in $screen) {
        if ($row -cnotmatch '^#[A-Z]{54}([0-9]{8})!$' -or [int]$Matches[1] -ne $expected) { throw }
        $expected++
    }
}
foreach ($mode in 'idle','slow','full','background','minimized','parse','static','short') {
    $env:ACONSOLE_COST=$mode
    $limit=if ($mode -eq 'short') {1} else {1000}
    $lines=ConvertTo-Json -Compress "$pwd\lines.exe"
    $shell=if ($mode -eq 'background') { $config.Substring(0,$config.IndexOf('[window]')) }
        else { "[shell]`nprogram=$lines`nargs=[]`n" }
    $cfg=$shell+@"
[window]
initial_columns=120
initial_rows=40
[scrollback]
max_lines_per_tab=$limit
[profiles.load]
program=$lines
args=[]
[keys]
copy_tab="Ctrl+Shift+D"
[keys.new_tab_profile]
load="Ctrl+Shift+G"
"@
    [IO.File]::WriteAllText("$pwd\cost.toml",$cfg)
    $file=[IO.MemoryMappedFiles.MemoryMappedFile]::CreateNew('Local\aconsole-cost',4096)
    $state=$file.CreateViewAccessor()
    $out="$pwd\$mode.txt"
    $app=Start-Process .\aconsole.exe -ArgumentList '--config cost.toml' -PassThru -NoNewWindow -RedirectStandardOutput $out
    $second=0
    try {
        Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and $app.MainWindowHandle -eq [LabInput]::GetForegroundWindow() } 40
        if (![LabInput]::SetWindowPos((Window),[IntPtr]::Zero,10,10,0,0,5)) { throw }
        if ($mode -eq 'background') {
            Wait-Condition { Test-Path open-* }
            Send-Key 17,16,71
        }
        Wait-Condition { Test-Path worker } 30
        $producer=Get-Process -Id ([int](Get-Content worker))
        $reader=[IO.StreamReader]::new([IO.File]::Open($out,'Open','Read','ReadWrite'))
        if ((Cost-Line) -cnotmatch '^adapter Gdi Cpu$') { throw }
        if ($mode -eq 'idle') { $port.WriteLine("env Gdi Cpu 1600 1200 $([Environment]::OSVersion.Version.Build)") }
        if ($mode -ne 'idle') {
            for ($j=0;$j -lt 35;$j++) {
                $point=Cost-Point
                if ($point[0] -eq 1200) { break }
            }
            if ($point[0] -ne 1200 -or $point[5] -ne $limit) { throw }
            if ($mode -notin 'short','parse','static') { Check-Rows }
        }
        if ($mode -eq 'background') { Send-Key 18,49 }
        if ($mode -eq 'minimized') {
            $hwnd=Window
            $null=[CostWindow]::ShowWindowAsync($hwnd,6)
            Wait-Condition { [CostWindow]::IsIconic($hwnd) }
        }
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $state.Write(4,[int]1)
        $null=Cost-Point
        $null=Cost-Point
        $before=Sample-Cost
        foreach ($second in 1..15) {
            $echo=0
            if ($mode -eq 'background') {
                [LabInput]::Keys((Window),[int[]]@(88))
                if ((Cost-Line) -cnotmatch '^verified_us ([0-9]+) ([0-9]+)$' -or [int]$Matches[1] -ne $second) { throw }
                $echo=[int]$Matches[2]
            }
            $after=Sample-Cost
            $delta=@(0..8 | ForEach-Object { $after[$_]-$before[$_] })
            $port.WriteLine("cost $mode $second $($delta -join ' ') $($after[9..12] -join ' ') $echo")
            $before=$after
        }
        $state.Write(4,[int]2)
        Wait-Condition { $state.ReadInt32(8) -eq 1 }
        if ($mode -eq 'minimized') {
            $second=16
            $null=[CostWindow]::ShowWindowAsync($hwnd,9)
            Wait-Condition { ![CostWindow]::IsIconic($hwnd) }
            $second=17
            $null=[LabInput]::SetWindowPos($hwnd,[IntPtr]::Zero,0,0,0,0,3)
            $null=[CostWindow]::SetForegroundWindow($hwnd)
            if ([LabInput]::GetForegroundWindow() -ne $hwnd) {
                $null=(New-Object -ComObject WScript.Shell).AppActivate($app.Id)
            }
            Wait-Condition { [LabInput]::GetForegroundWindow() -eq $hwnd }
            $second=18
        }
        if ($mode -eq 'background') { Send-Key 18,50 }
        $final=Cost-Point
        if ($final[0] -ne $state.ReadInt32(0) -or $final[3]) { throw }
        if ($mode -notin 'short','parse','static','idle') { Check-Rows }
    } catch {
        if ($_.Exception.Message -like '*focus*') { $reason='focus' }
        $port.WriteLine("failure $mode $second $($_.InvocationInfo.ScriptLineNumber)")
        throw
    } finally {
        if ($reader) { $reader.Dispose() }
        Stop-Terminal
        $state.Dispose(); $file.Dispose()
        Remove-Item worker,open-* -ErrorAction SilentlyContinue
    }
}
