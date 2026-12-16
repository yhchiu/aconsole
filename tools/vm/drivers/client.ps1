$ErrorActionPreference='Stop'
$port=[IO.Ports.SerialPort]::new('COM1',115200)
$port.Open()
$nonce=Get-Content D:\nonce
try {
    Add-Type -AssemblyName System.Windows.Forms
    $target='192.0.2.2'
    $name=Get-Content D:\account
    $thumb=Get-Content D:\cert
    [byte[]]$hash=for($i=0;$i -lt $thumb.Length;$i+=2){[Convert]::ToByte($thumb.Substring($i,2),16)}
    $key="HKCU:\Software\Microsoft\Terminal Server Client\Servers\$target"
    New-Item $key -Force | Out-Null
    New-ItemProperty -LiteralPath $key -Name CertHash -Value $hash -PropertyType Binary -Force | Out-Null
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ClientLogin {
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct Credential {
        public uint Flags, Type;
        public string TargetName, Comment;
        public long LastWritten;
        public uint Size;
        public IntPtr Blob;
        public uint Persist, Count;
        public IntPtr Attributes;
        public string Alias, User;
    }
    [DllImport("advapi32",CharSet=CharSet.Unicode,SetLastError=true)]
    static extern bool CredWrite(ref Credential c, uint flags);
    public static void Store(string target,string user,string value) {
        var c=new Credential();
        c.Type=1; c.Persist=1; c.TargetName="TERMSRV/"+target;
        c.User=user; c.Size=(uint)(2*value.Length);
        c.Blob=Marshal.StringToCoTaskMemUni(value);
        try {
            if (!CredWrite(ref c,0)) throw new Exception("credential");
        } finally { Marshal.ZeroFreeCoTaskMemUnicode(c.Blob); }
    }
}
'@
    [ClientLogin]::Store($target,$name,(Get-Content D:\login))
    $p=Start-Process mstsc.exe -ArgumentList "/v:$target /w:1024 /h:688" -PassThru
    $port.WriteLine("started")
    $end=[DateTime]::UtcNow.AddSeconds(100)
    do {
        if ($p.HasExited -or [DateTime]::UtcNow -gt $end) { throw }
        Start-Sleep -Milliseconds 500
    } until ([Windows.Forms.Clipboard]::GetText() -ceq "server$($nonce)1")
    Set-Clipboard -Value "client$($nonce)1"
    do {
        if ($p.HasExited -or [DateTime]::UtcNow -gt $end) { throw }
        Start-Sleep -Milliseconds 500
    } until ([Windows.Forms.Clipboard]::GetText() -ceq "leave$nonce")
    $p.Kill()
    $p.WaitForExit()
    $port.WriteLine('left1')
} catch {
    $port.WriteLine("line $($_.InvocationInfo.ScriptLineNumber)")
    $port.WriteLine("$nonce session")
} finally {
    $port.Close()
    shutdown.exe /s /t 0
}
