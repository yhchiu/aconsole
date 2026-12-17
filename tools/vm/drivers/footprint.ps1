# Use a fresh process per variant. All address-space sampling is external.
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AddressSpace {
    [StructLayout(LayoutKind.Sequential)]
    struct Region {
        public long Start, AllocationBase;
        public uint AllocationProtect;
        public ushort Partition;
        public long Bytes;
        public uint State, Protect, Type;
    }
    [DllImport("kernel32", SetLastError=true)]
    static extern UIntPtr VirtualQueryEx(IntPtr process, IntPtr address, out Region region, UIntPtr length);
    [DllImport("psapi", SetLastError=true)]
    static extern bool QueryWorkingSet(IntPtr process, [Out] long[] entries, uint bytes);
    [DllImport("user32")]
    static extern uint GetGuiResources(IntPtr process, uint flags);
    public static long[] Count(IntPtr h) {
        if (IntPtr.Size != 8 || Marshal.SizeOf(typeof(Region)) != 48) throw new Exception();
        long address=0, reserved=0, committed=0, privatePages=0;
        Region region;
        while (VirtualQueryEx(h, new IntPtr(address), out region, new UIntPtr(48))!=UIntPtr.Zero) {
            if (region.Bytes<=0 || region.Start+region.Bytes<=address) throw new Exception();
            if (region.State==0x2000) reserved+=region.Bytes;
            if (region.State==0x1000) committed+=region.Bytes;
            address=region.Start+region.Bytes;
        }
        if (Marshal.GetLastWin32Error()!=87 || committed==0) throw new Exception();
        long[] ws=new long[262145];
        if (!QueryWorkingSet(h,ws,(uint)ws.Length*8) || ws[0]>=ws.Length) throw new Exception();
        for(long i=1; i<=ws[0]; i++) if ((ws[i]&256)==0) privatePages++;
        return new long[]{reserved/1024,committed/1024,privatePages*Environment.SystemPageSize/1024,
                          GetGuiResources(h,0),GetGuiResources(h,1)};
    }
}
'@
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
            $mem=[AddressSpace]::Count($app.Handle)
            $private=[long]($app.PrivateMemorySize64/1KB)
            $working=[long]($app.WorkingSet64/1KB)
            $port.WriteLine("footprint $mode $point $($mem -join ' ') $private $working $($app.HandleCount) $($app.Threads.Count)")
            $app.StandardInput.WriteLine('next')
        }
        if (!$app.WaitForExit(5000) -or $app.ExitCode -or $adapters -ne 2) { throw }
    } finally { Stop-Terminal }
}
