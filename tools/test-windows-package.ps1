# Verify the Windows downloads with Windows PowerShell 5.1 on a disposable, unlocked desktop.
# This installs and removes aconsole for the current user and sends keys to its windows.
param([string]$Dist = "$PSScriptRoot\..\target\dist")
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2
# Match the terminal window coordinates before the first screen capture.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;

public static class PackageDesktop {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    static EnumProc enumProc;
    static int findPid;
    static IntPtr found;

    [DllImport("user32")] public static extern bool SetProcessDPIAware();
    [DllImport("user32")] static extern bool EnumWindows(EnumProc callback, IntPtr param);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder text, int count);
    [DllImport("user32")] static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h, IntPtr z, int x, int y, int w, int b, int flags);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr h, int[] rect);
    [DllImport("user32")] static extern bool ClientToScreen(IntPtr h, int[] point);
    [DllImport("user32")] static extern void keybd_event(byte key, byte scan, int flags, UIntPtr extra);
    [DllImport("user32")] static extern uint MapVirtualKey(uint key, uint kind);

    // winit also shows a helper window. Use the titled terminal window instead.
    static bool Consider(IntPtr h, IntPtr unused) {
        uint pid;
        GetWindowThreadProcessId(h, out pid);
        if (pid != (uint)findPid || !IsWindowVisible(h)) return true;
        var size = new int[4];
        if (!GetClientRect(h, size) || size[2] <= 0 || size[3] <= 0) return true;
        var title = new StringBuilder(512);
        if (GetWindowText(h, title, title.Capacity) <= 0) return true;
        if (!title.ToString().StartsWith("aconsole")) return true;
        found = h;
        return false;
    }
    public static IntPtr Find(int pid) {
        findPid = pid;
        found = IntPtr.Zero;
        enumProc = Consider;
        EnumWindows(enumProc, IntPtr.Zero);
        return found;
    }
    public static bool Close(IntPtr h) {
        return PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero);
    }

    // Keep other windows from covering the capture without requesting a redraw.
    public static void Raise(IntPtr h) { SetWindowPos(h, new IntPtr(-1), 0, 0, 0, 0, 0x13); }
    public static bool Focus(IntPtr h) {
        if (GetForegroundWindow() == h) return true;
        // An Alt press lifts the lock that keeps background processes from changing focus.
        Key(0x12);
        SetForegroundWindow(h);
        return GetForegroundWindow() == h;
    }
    public static void Key(byte key) {
        byte scan = (byte)MapVirtualKey(key, 0);
        keybd_event(key, scan, 0, UIntPtr.Zero);
        keybd_event(key, scan, 2, UIntPtr.Zero);
    }
    // Count sampled pixels close to a color that only the test program prints.
    public static int Count(IntPtr h, int red, int green, int blue) {
        var size = new int[4];
        var origin = new int[2];
        if (!GetClientRect(h, size) || size[2] <= 0 || size[3] <= 0 || !ClientToScreen(h, origin)) return 0;
        int found = 0;
        using (var image = new Bitmap(size[2], size[3])) {
            using (var graphics = Graphics.FromImage(image))
                graphics.CopyFromScreen(origin[0], origin[1], 0, 0, image.Size);
            for (int y = 0; y < size[3]; y += 4)
                for (int x = 0; x < size[2]; x += 4) {
                    var pixel = image.GetPixel(x, y);
                    if (Math.Abs(pixel.R - red) + Math.Abs(pixel.G - green) + Math.Abs(pixel.B - blue) < 16) found++;
                }
        }
        return found;
    }
}
'@
[void][PackageDesktop]::SetProcessDPIAware()

function Assert($condition, [string]$message) {
    if (!$condition) { throw $message }
}

function Wait-Until([string]$stage, [int]$seconds, [scriptblock]$condition) {
    $limit = [DateTime]::UtcNow.AddSeconds($seconds)
    while (!(& $condition)) {
        if ([DateTime]::UtcNow -gt $limit) { throw "Timed out: $stage" }
        Start-Sleep -Milliseconds 100
    }
}

function Get-Hash([string]$path) { (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash }

function Install([string]$options = '', [int]$expected = 0) {
    $process = Start-Process $setup -ArgumentList "/S $options" -PassThru
    $null = $process.Handle  # Windows PowerShell loses the exit code without this.
    if (!$process.WaitForExit(120000)) { $process.Kill(); throw "Timed out: setup $options" }
    Assert ($process.ExitCode -eq $expected) "Setup $options exited with $($process.ExitCode)"
}

function Assert-Installed([bool]$desktop) {
    Assert ((Get-Hash $installed) -eq (Get-Hash $portable)) 'Installed and portable executables differ'
    $entry = Get-ItemProperty -LiteralPath $key
    Assert ($entry.DisplayVersion -eq $version) "Registered version is $($entry.DisplayVersion)"
    Assert ($entry.InstallLocation -eq $directory) "Registered directory is $($entry.InstallLocation)"
    foreach ($link in @($startMenu) + @($desktopLink | Where-Object { $desktop })) {
        $shortcut = $shell.CreateShortcut($link)
        Assert ($shortcut.TargetPath -eq $installed) "$link opens $($shortcut.TargetPath)"
        Assert ($shortcut.WorkingDirectory -eq $env:USERPROFILE) "$link starts in $($shortcut.WorkingDirectory)"
    }
    Assert ((Test-Path -LiteralPath $desktopLink) -eq $desktop) 'Unexpected desktop shortcut state'
}

# Launch, paint, accept input and close. The program in the terminal records what it received.
function Test-Application([string]$executable, [scriptblock]$whileRunning = {}) {
    Assert ((& $executable --version | Out-String).Trim() -eq "aconsole $version") "Wrong --version from $executable"
    $received = Join-Path $root 'received'
    Remove-Item -LiteralPath $received -ErrorAction SilentlyContinue
    $arguments = "--config `"$root\test.toml`" -e powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$root\guest.ps1`" `"$received`""
    $app = Start-Process $executable -ArgumentList $arguments -PassThru -NoNewWindow
    try {
        $null = $app.Handle
        Wait-Until 'main window' 40 {
            Assert (!$app.HasExited) 'The application exited early'
            [PackageDesktop]::Find($app.Id) -ne [IntPtr]::Zero -and $app.Responding
        }
        $window = [PackageDesktop]::Find($app.Id)
        [PackageDesktop]::Raise($window)
        Wait-Until 'first output on screen' 40 { [PackageDesktop]::Count($window, 255, 0, 255) -gt 100 }
        Assert ([PackageDesktop]::Count($window, 0, 255, 0) -eq 0) 'Unexpected color before input'
        & $whileRunning
        Wait-Until 'keyboard focus' 15 { [PackageDesktop]::Focus($window) }
        [PackageDesktop]::Key(0x58)
        [PackageDesktop]::Key(0x0d)
        Wait-Until 'input in the terminal program' 15 { Test-Path -LiteralPath $received }
        Wait-Until 'reply on screen' 15 { [PackageDesktop]::Count($window, 0, 255, 0) -gt 100 }
        Assert ((Get-Content -LiteralPath $received) -ceq 'x') 'The terminal program received different input'
        Assert ([PackageDesktop]::Close($window) -and $app.WaitForExit(15000)) 'The window did not close'
        Assert ($app.ExitCode -eq 0) "The application exited with $($app.ExitCode)"
    } finally {
        if (!$app.HasExited) { $app.Kill() }
        $app.Dispose()
    }
}

$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\aconsole'
$directory = "$env:LOCALAPPDATA\Programs\aconsole"
$installed = "$directory\aconsole.exe"
$settings = "$env:APPDATA\aconsole"
$startMenu = Join-Path ([Environment]::GetFolderPath('Programs')) 'aconsole.lnk'
$desktopLink = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'aconsole.lnk'
foreach ($path in $key, $directory, $settings, $startMenu, $desktopLink) {
    Assert (!(Test-Path -LiteralPath $path)) "Refusing to touch an existing installation: $path"
}

$setup = @(Get-ChildItem -LiteralPath $Dist -Filter 'aconsole-*-windows-x86_64-setup.exe' | ForEach-Object FullName)
Assert ($setup.Count -eq 1) "Expected one installer in $Dist"
$setup = $setup[0]
Assert ((Split-Path $setup -Leaf) -match '^aconsole-([0-9]+\.[0-9]+\.[0-9]+)-windows-x86_64-setup\.exe$') "Unexpected name $setup"
$version = $Matches[1]
$zip = Join-Path $Dist "aconsole-$version-windows-x86_64.zip"
$sums = Get-Content -LiteralPath (Join-Path $Dist 'SHA256SUMS')
foreach ($file in $setup, $zip) {
    $line = '{0}  {1}' -f (Get-Hash $file).ToLowerInvariant(), (Split-Path $file -Leaf)
    Assert ($sums -ccontains $line) "Checksum mismatch for $file"
}

$root = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
$null = New-Item -ItemType Directory -Path $root
$shell = New-Object -ComObject WScript.Shell
try {
    [IO.File]::WriteAllText("$root\test.toml", "[ui]`nlanguage = `"en`"`n[tabs]`nconfirm_close = false`n")
    [IO.File]::WriteAllText("$root\guest.ps1", @'
param([string]$received)
function Paint([string]$color) {
    $escape = [char]27
    1..3 | ForEach-Object { [Console]::WriteLine("$escape[48;2;${color}m" + (' ' * 40) + "$escape[0m") }
}
Paint '255;0;255'
$line = [Console]::ReadLine()
[IO.File]::WriteAllText("$received.part", $line)
Move-Item -LiteralPath "$received.part" -Destination $received
Paint '0;255;0'
[void][Console]::ReadLine()
'@)

    Expand-Archive -LiteralPath $zip -DestinationPath "$root\portable"
    $portable = "$root\portable\aconsole.exe"
    foreach ($file in $portable, $setup) {
        $info = (Get-Item -LiteralPath $file).VersionInfo
        Assert ($info.FileVersion.Trim() -eq $version -and $info.ProductVersion.Trim() -eq $version) "Wrong version resource in $file"
    }
    Test-Application $portable
    Write-Output 'Portable application passed'

    $null = New-Item -ItemType Directory -Path $settings
    [IO.File]::WriteAllText("$settings\aconsole.toml", '# synthetic settings')
    Install
    Assert-Installed $false
    Test-Application $installed { Install -expected 4 }  # A running copy blocks the upgrade.
    Assert-Installed $false
    Write-Output 'Installed application passed'

    # No earlier release has an installer yet, so age the installed files instead.
    [IO.File]::WriteAllText($installed, 'old')
    Set-ItemProperty -LiteralPath $key -Name DisplayVersion -Value 0.0.1
    Install '/DESKTOP=1'
    Assert-Installed $true
    Install
    Assert-Installed $true  # An upgrade keeps the shortcut.
    Install '/DESKTOP=0'
    Assert-Installed $false
    Install '/DESKTOP=1'
    Write-Output 'Upgrade passed'

    [IO.File]::WriteAllText("$directory\user.txt", 'not ours')
    $null = Start-Process "$directory\Uninstall.exe" -ArgumentList '/S' -PassThru
    Wait-Until 'removal' 60 { !(Test-Path -LiteralPath $key) }
    foreach ($path in $startMenu, $desktopLink) {
        Assert (!(Test-Path -LiteralPath $path)) "Left behind $path"
    }
    $left = @(Get-ChildItem -LiteralPath $directory -Force | ForEach-Object Name)
    Assert ($left.Count -eq 1 -and $left[0] -eq 'user.txt') "Unexpected files after removal: $left"
    Assert ([IO.File]::ReadAllText("$settings\aconsole.toml") -ceq '# synthetic settings') 'Removal changed the settings'
    Write-Output 'Removal passed'
} finally {
    if (Test-Path -LiteralPath "$directory\Uninstall.exe") {
        Start-Process "$directory\Uninstall.exe" -ArgumentList "/S _?=$directory" -Wait
    }
    foreach ($path in $root, $settings, $directory) {
        Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction SilentlyContinue
    }
}
