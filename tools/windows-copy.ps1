# Run in a disposable, unlocked desktop. This sends input and overwrites the clipboard.
param(
    [string]$App = "$PSScriptRoot\..\target\release\aconsole.exe",
    [string]$Pwsh = $env:ACONSOLE_PWSH,
    [string]$GitBash = $env:ACONSOLE_GIT_BASH,
    [switch]$CheckGuards,
    [switch]$DefinitionsOnly
)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class CopyDesktop {
    // Embedded regular face at the fixture's 14 pt and 100% scale.
    public const int CellWidth = 11;
    public const int CellHeight = 26;
    public const int FirstRow = CellHeight + 16 + CellHeight / 2;
    [DllImport("user32")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr h, int[] rect);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, int[] rect);
    [DllImport("user32")] static extern bool ClientToScreen(IntPtr h, ref long xy);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h, IntPtr z, int x, int y, int w, int b, int flags);
    [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32")] static extern void mouse_event(int flags, int x, int y, int data, UIntPtr extra);
    [DllImport("user32")] static extern void keybd_event(byte key, byte scan, int flags, UIntPtr extra);
    [DllImport("user32")] static extern uint MapVirtualKey(uint key, uint kind);
    [DllImport("user32")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32")] static extern bool OpenClipboard(IntPtr h);
    [DllImport("user32")] static extern bool CloseClipboard();
    [DllImport("user32")] static extern IntPtr GetClipboardData(uint format);
    [DllImport("user32")] static extern uint RegisterClipboardFormat(string format);
    [DllImport("kernel32")] static extern UIntPtr GlobalSize(IntPtr h);
    [DllImport("kernel32")] static extern IntPtr GlobalLock(IntPtr h);
    [DllImport("kernel32")] static extern bool GlobalUnlock(IntPtr h);

    public static bool Active(int expected) {
        int pid;
        GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        return pid == expected;
    }
    public static void Place(int columns) {
        var h = GetForegroundWindow();
        var size = new int[4];
        var outer = new int[4];
        if (!GetWindowRect(h, outer) || !GetClientRect(h, size))
            throw new Exception("Cannot read window bounds");
        // Only the first 82 columns receive pointer input. Windows can clamp
        // the initial width when the last columns extend beyond the monitor.
        int w = outer[2] - outer[0] - size[2] + columns * CellWidth + 20;
        if (!SetWindowPos(h, IntPtr.Zero, 12, 12, w, outer[3] - outer[1], 4) || !GetClientRect(h, size) ||
            size[2] != columns * CellWidth + 20 || size[3] != 19 * CellHeight + 22)
            throw new Exception("Expected a 100% scale desktop with 11 x 26 cells");
    }
    static void Key(int k, bool up) {
        keybd_event((byte)k, (byte)MapVirtualKey((uint)k, 0), up ? 2 : 0, UIntPtr.Zero);
    }
    public static void Copy(char key) {
        Key(17, false); Key(16, false); Key(key, false);
        Thread.Sleep(15);
        Key(key, true); Key(16, true); Key(17, true);
    }
    static void Move(int x, int y) {
        long point = 0;
        if (!ClientToScreen(GetForegroundWindow(), ref point) ||
            !SetCursorPos((int)point + x, (int)(point >> 32) + y))
            throw new Exception("Cannot position the cursor");
        Thread.Sleep(70);
    }
    public static void Drag(int x, int y, int endX, int endY) {
        Move(x, y);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero);
        try { Thread.Sleep(60); Move(endX, endY); }
        finally { mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
        Thread.Sleep(90);
    }
    public static void TripleClick() {
        Move(10 + 9 * CellWidth, FirstRow + CellHeight);
        for (int i = 0; i < 3; i++) {
            mouse_event(2, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(20);
            mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(45);
        }
    }
    // Read CF_UNICODETEXT or the ASCII HTML fixture without OLE format conversion.
    public static string Read(bool html) {
        uint format = html ? RegisterClipboardFormat("HTML Format") : 13;
        for (int i = 0; i < 40; i++) {
            if (!OpenClipboard(IntPtr.Zero)) { Thread.Sleep(25); continue; }
            try {
                var h = GetClipboardData(format);
                if (h == IntPtr.Zero) return "";
                var p = GlobalLock(h);
                if (p == IntPtr.Zero) throw new Exception("Cannot lock clipboard data");
                try {
                    int n = checked((int)GlobalSize(h).ToUInt64());
                    string text = html ? Marshal.PtrToStringAnsi(p, n) : Marshal.PtrToStringUni(p, n / 2);
                    return text.Split('\0')[0].Replace("\r\n", "\n");
                } finally { GlobalUnlock(h); }
            } finally { CloseClipboard(); }
        }
        throw new Exception("Clipboard unavailable");
    }
}
'@

if ($DefinitionsOnly) { return }

$App = (Resolve-Path -LiteralPath $App).Path
if (!$Pwsh) { $Pwsh = (Get-Command pwsh.exe).Source }
if (!$GitBash) { $GitBash = "$env:ProgramFiles\Git\bin\bash.exe" }
$shells = [ordered]@{
    windows = (Get-Command powershell.exe).Source
    pwsh = (Resolve-Path -LiteralPath $Pwsh).Path
    bash = (Resolve-Path -LiteralPath $GitBash).Path
}

function Assert-Focus([int]$expected = $appProcess.Id) {
    if ($appProcess.HasExited -or ![CopyDesktop]::Active($expected)) {
        throw 'Test window lost focus'
    }
}

function Read-Copy([char]$key, [switch]$SkipInput) {
    Assert-Focus
    $before = [CopyDesktop]::GetClipboardSequenceNumber()
    if (!$SkipInput) { [CopyDesktop]::Copy($key) }
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 50
        Assert-Focus
        if ($before -ne [CopyDesktop]::GetClipboardSequenceNumber()) {
            return [CopyDesktop]::Read($false)
        }
    }
    return $null
}

function Assert-Drag($x, $y, $endX, $endY, $expected, $label) {
    Assert-Focus
    [CopyDesktop]::Drag($x, $y, $endX, $endY)
    if ((Read-Copy C) -cne $expected) { throw "Selection mismatch ($label)" }
}

function Test-Selection($width) {
    $row = '0123456789' * 8
    $long = $row + $row + 'Z'
    $lf = [char]10
    $all = $long + $lf + $row + $lf + 'B'
    $deadline = [DateTime]::UtcNow.AddSeconds(40)
    while (![CopyDesktop]::Active($appProcess.Id)) {
        if ($appProcess.HasExited -or [DateTime]::UtcNow -gt $deadline) { throw 'Window unavailable' }
        Start-Sleep -Milliseconds 100
    }
    Start-Sleep -Milliseconds 600
    Assert-Focus
    [CopyDesktop]::Place($width)
    if ($CheckGuards -and $width -eq 80 -and $shell -eq 'windows') {
        try {
            Assert-Focus -expected -1
            throw 'Unexpected focus accepted'
        } catch {
            if ($_.Exception.Message -ne 'Test window lost focus') { throw }
        }
        if ($null -ne (Read-Copy D -SkipInput)) { throw 'Stale clipboard accepted' }
    }
    do {
        $value = Read-Copy D
        if ([DateTime]::UtcNow -gt $deadline) { throw 'Timed out waiting for output' }
    } until ($value -and $value.EndsWith('B'))
    if ($value -cne $all) { throw 'Copy tab mismatch' }

    # Start in the left half of a cell and finish in the right half (reverse for a backwards drag).
    $cw = [CopyDesktop]::CellWidth
    $ch = [CopyDesktop]::CellHeight
    $first = [CopyDesktop]::FirstRow
    $left = 10 + 2
    $right = 10 + $cw - 2
    $end = [math]::Floor(160 / $width) * $ch + $first
    $last = $end + $ch + $ch * [math]::Ceiling(80 / $width)
    Assert-Drag $left $first ((160 % $width) * $cw + $right) $end $long 'soft wrap'
    $x = (78 % $width) * $cw + $left
    $y = [math]::Floor(78 / $width) * $ch + $first
    $toX = (81 % $width) * $cw + $right
    $toY = [math]::Floor(81 / $width) * $ch + $first
    Assert-Drag $x $y $toX $toY '8901' 'forward'
    Assert-Drag $toX $toY $x $y '8901' 'backward'
    Assert-Drag $left ($end + $ch) $right $last ($row + $lf + 'B') 'hard break'
    Assert-Drag $left $first $right $last $all 'all lines'
    Assert-Focus
    [CopyDesktop]::TripleClick()
    if ((Read-Copy '1') -cne $long) { throw 'Triple click mismatch' }
    $ansi = Read-Copy '2'
    if (!$ansi.Contains([char]27) -or ($ansi -creplace '\x1b\[[0-9;]*m', '') -cne $long) {
        throw 'ANSI mismatch'
    }
    if ((Read-Copy '3') -cne $long -or ![CopyDesktop]::Read($true).Contains($long)) {
        throw 'HTML or alternate text mismatch'
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
$null = New-Item -ItemType Directory -Path $root
try {
    [IO.File]::WriteAllText("$root\rows.ps1", @'
$row = '0123456789' * 8
[Console]::WriteLine($row + $row + 'Z')
[Console]::WriteLine($row)
[Console]::WriteLine('B')
[void][Console]::ReadLine()
'@)
    $bash = @'
part=0123456789
row="$part$part$part$part$part$part$part$part"
printf '%s%sZ\n%s\nB\n' "$row" "$row" "$row"
read -r answer
'@
    [IO.File]::WriteAllText("$root\rows.sh", $bash.Replace([string][char]13, ''))
    foreach ($width in 80, 40, 120) {
        foreach ($shell in $shells.Keys) {
            $arguments = if ($shell -eq 'bash') {
                '--noprofile', '--norc', "$root\rows.sh"
            } else {
                '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$root\rows.ps1"
            }
            $config = @"
[window]
initial_columns = $width
initial_rows = 18
[font]
size = 14.0
[shell]
program = $(ConvertTo-Json -Compress -InputObject $shells[$shell])
args = $(ConvertTo-Json -Compress -InputObject $arguments)
[keys]
copy_tab = "Ctrl+Shift+D"
"@
            [IO.File]::WriteAllText("$root\test.toml", $config)
            $appProcess = Start-Process $App -WorkingDirectory $root -ArgumentList '--config test.toml' -NoNewWindow -PassThru
            try {
                Test-Selection $width
                Write-Output "$shell $width columns passed"
            } finally {
                if (!$appProcess.HasExited) { $appProcess.Kill() }
                $appProcess.WaitForExit()
                $appProcess.Dispose()
            }
        }
    }
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
