if (!("LabInput" -as [type])) {
# All input targets the window belonging to the exact process started by this run.
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class LabInput {
    [DllImport("user32")] public static extern bool SetWindowPos(IntPtr h,IntPtr z,int x,int y,int w,int b,int flags);
    [DllImport("user32")] static extern bool ClientToScreen(IntPtr h,ref long xy);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr h,int[] rect);
    [DllImport("user32")] static extern bool SetCursorPos(int x,int y);
    [DllImport("user32")] static extern void mouse_event(int flags,int x,int y,int data,UIntPtr extra);
    [DllImport("user32")] static extern void keybd_event(byte key,byte scan,int flags,UIntPtr extra);
    [DllImport("user32")] static extern uint MapVirtualKey(uint key,uint kind);
    [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
    public static int Owner() {
        int pid;
        GetWindowThreadProcessId(GetForegroundWindow(),out pid);
        return pid;
    }
    [DllImport("user32")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
    [DllImport("gdi32")] static extern uint GetPixel(IntPtr dc,int x,int y);
    public static bool Background(IntPtr h) {
        long xy=0;
        if (!ClientToScreen(h,ref xy)) return false;
        IntPtr dc=GetDC(IntPtr.Zero);
        try {
            return GetPixel(dc,(int)xy+400,(int)(xy>>32)+300)==0x00372415;
        } finally { ReleaseDC(IntPtr.Zero,dc); }
    }
    public static int[] Size(IntPtr h) {
        var rect=new int[4];
        if (!GetClientRect(h,rect)) throw new Exception("bounds");
        return rect;
    }
    static void Key(int k,bool up) {
        keybd_event((byte)k,(byte)MapVirtualKey((uint)k,0),(up?2:0) | ((k>=33 && k<=40)?1:0),UIntPtr.Zero);
    }
    public static void Keys(IntPtr h,int[] keys) {
        int n=0;
        try {
            foreach(int k in keys) {
                if (GetForegroundWindow()!=h) throw new Exception("focus");
                Key(k,false); n++; Thread.Sleep(15);
            }
        } finally { while(n>0) Key(keys[--n],true); }
    }
    public static void Shift(bool up) { Key(16,up); }
    public static void Click(IntPtr h,int x,int y,int button) {
        Click(h,x,y,button,100,70);
    }
    public static void Click(IntPtr h,int x,int y,int button,int before,int after) {
        long point=0;
        if (!ClientToScreen(h,ref point) || !SetCursorPos((int)point+x,(int)(point>>32)+y)) throw new Exception("cursor");
        Thread.Sleep(before);
        if (GetForegroundWindow()!=h) throw new Exception("focus");
        mouse_event(button,0,0,0,UIntPtr.Zero);
        Thread.Sleep(after);
        mouse_event(button*2,0,0,0,UIntPtr.Zero);
    }
}
'@
}
function Wait-Condition([scriptblock]$Check, [int]$Seconds=10) {
    $until = [DateTime]::UtcNow.AddSeconds($Seconds)
    while (!(& $Check)) {
        if ([DateTime]::UtcNow -gt $until -or $app.HasExited) { throw 'condition' }
        Start-Sleep -Milliseconds 100
    }
}
function Window {
    $target = if ($script:editor) { $script:editor } else { $app }
    $target.Refresh()
    $h = $target.MainWindowHandle
    if ($target.HasExited -or !$h -or [LabInput]::GetForegroundWindow() -ne $h) { throw 'focus' }
    return $h
}
function Send-Key([int[]]$Keys) {
    [LabInput]::Keys((Window),$Keys)
    Start-Sleep -Milliseconds 150
}
function Click-Point($X,$Y,$Button=2) {
    [LabInput]::Click((Window),$X,$Y,$Button)
    Start-Sleep -Milliseconds 250
}
function Copy-Page([int[]]$Keys=@(17,16,68)) {
    $before = [CopyDesktop]::GetClipboardSequenceNumber()
    Wait-Condition {
        Send-Key $Keys
        [CopyDesktop]::GetClipboardSequenceNumber() -ne $before
    }
    $null = Window
    return [CopyDesktop]::Read($false)
}
function Wait-Page([string]$Pattern,[int]$Seconds=15) {
    # Use one deadline even while the first non-empty screen is pending.
    Wait-Condition {
        $before=[CopyDesktop]::GetClipboardSequenceNumber()
        Send-Key 17,16,68
        if ([CopyDesktop]::GetClipboardSequenceNumber() -eq $before) { return $false }
        $null=Window
        return [CopyDesktop]::Read($false) -cmatch $Pattern
    } $Seconds
}
function Wait-Settings([bool]$Visible, [int]$ExitCode=0) {
    $label = if ($language -eq 'en') { 'Settings' } else { '設定' }
    if ($Visible) {
        Wait-Condition {
            $owner = [LabInput]::Owner()
            if ($owner -eq $app.Id) { return $false }
            $child = Get-CimInstance Win32_Process -Filter "ProcessId=$owner"
            if ($child.ParentProcessId -ne $app.Id -or $child.Name -ne 'aconsole.exe') { return $false }
            if (!$script:editor) {
                $script:editor = Get-Process -Id $owner
                # Retain the process handle so ExitCode survives the parent reaping the editor.
                $null = $script:editor.Handle
            }
            $script:editor.Refresh()
            $script:editor.Id -eq $owner -and $script:editor.MainWindowTitle -ceq "aconsole — $label"
        }
    } else {
        Wait-Condition { $script:editor.HasExited -and [LabInput]::Owner() -eq $app.Id }
        if ($script:editor.ExitCode -ne $ExitCode) { throw 'settings exit' }
        $script:editor.Dispose()
        $script:editor = $null
    }
    Start-Sleep -Milliseconds 350
}
function Start-Terminal($Config) {
    $app = Start-Process .\aconsole.exe -ArgumentList "--config $Config" -PassThru -NoNewWindow
    Wait-Condition { $app.Refresh(); $app.MainWindowHandle -ne 0 -and $app.MainWindowHandle -eq [LabInput]::GetForegroundWindow() } 30
    if (![LabInput]::SetWindowPos((Window), [IntPtr]::Zero,12,12,0,0,5)) { throw "position" }
    Start-Sleep -Milliseconds 750
    return $app
}
function Stop-Terminal {
    if ($script:editor) {
        if (!$script:editor.HasExited) { $script:editor.Kill(); $script:editor.WaitForExit() }
        $script:editor.Dispose()
        $script:editor = $null
    }
    if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
    $app.Dispose()
}
function Check-File($Expected) {
    if ([IO.File]::ReadAllText($file) -cne $Expected) { throw 'config changed' }
}
