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
        long address=0, reserved=0, committed=0, privatePages=0, code=0;
        Region region;
        while (VirtualQueryEx(h, new IntPtr(address), out region, new UIntPtr(48))!=UIntPtr.Zero) {
            if (region.Bytes<=0 || region.Start+region.Bytes<=address) throw new Exception();
            if (region.State==0x2000) reserved+=region.Bytes;
            if (region.State==0x1000) committed+=region.Bytes;
            if (region.State==0x1000 && region.Type==0x20000 && (region.Protect & 0xf0)!=0) code+=region.Bytes;
            address=region.Start+region.Bytes;
        }
        if (Marshal.GetLastWin32Error()!=87 || committed==0) throw new Exception();
        long[] ws=new long[262145];
        if (!QueryWorkingSet(h,ws,(uint)ws.Length*8) || ws[0]>=ws.Length) throw new Exception();
        for(long i=1; i<=ws[0]; i++) if ((ws[i]&256)==0) privatePages++;
        return new long[]{reserved/1024,committed/1024,privatePages*Environment.SystemPageSize/1024,
                          GetGuiResources(h,0),GetGuiResources(h,1),code/1024};
    }
}
'@
