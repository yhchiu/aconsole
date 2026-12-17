$ErrorActionPreference = 'Stop'
$port = [IO.Ports.SerialPort]::new('COM1',115200)
$port.Open()
$nonce = Get-Content D:\nonce
$case = Get-Content D:\case
$reason = 'guest'
try {
    $port.WriteLine('ready')
    if ($env:USERNAME -ine (Get-Content D:\account)) { throw }
    $path = 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State'
    $reason = 'base'
    if ((Get-ItemProperty $path).UEFISecureBootEnabled -ne 1) { throw }
    if (-not (Get-PnpDevice -PresentOnly -Class SecurityDevices | Where-Object { $_.InstanceId -like 'ACPI\MSFT0101*' -and $_.Status -eq 'OK' })) { throw }
    $login = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
    if ($login.AutoAdminLogon -eq '1' -or $login.DefaultPassword) { throw }
    foreach ($file in @('C:\autounattend.xml','C:\Windows\Panther\unattend.xml','C:\Windows\Panther\Unattend\Unattend.xml','C:\Windows\System32\Sysprep\unattend.xml',"$HOME\.ssh\*",'C:\ProgramData\ssh\ssh_host_*')) {
        if (Test-Path $file) { throw }
    }
    $root = New-Item -ItemType Directory "$env:TEMP\aconsole lab"
    Set-Location $root.FullName
    $reason = 'artifact'
    if ($case -notin 'rdp','benchmark','steady','rotate') {
        foreach ($name in 'PS Tools','Git Tools') {
            robocopy "D:\$name" "$pwd\$name" /E /R:3 /W:2 /NFL /NDL /NJH /NJS /NP | Out-Null
            if ($LASTEXITCODE -gt 7) { throw }
        }
        $env:ACONSOLE_PWSH = "$pwd\PS Tools\pwsh.exe"
        $env:ACONSOLE_GIT_BASH = "$pwd\Git Tools\bin\bash.exe"
        if ($PSVersionTable.PSVersion.ToString() -notlike '5.1.*') { throw }
        & $env:ACONSOLE_PWSH -NoProfile -Command 'exit [int]($PSVersionTable.PSVersion.Major -ne 7)'
        if ($LASTEXITCODE) { throw }
        & $env:ACONSOLE_GIT_BASH --noprofile --norc -c 'exit 0'
        if ($LASTEXITCODE) { throw }
    }
    if ($case -eq 'desktop') { $port.WriteLine('tools') }
    if ($case -in 'steady','rotate') { . D:\soak.ps1 }
    elseif ($case -ne 'prepare') { . "D:\$case.ps1" }
    $reason = 'ok'
} catch {
    $port.WriteLine("trace "+(($_.ScriptStackTrace -split "\r?\n"|ForEach-Object { $_ -replace "\D","" }) -join "-"))
    $port.WriteLine("line $($_.InvocationInfo.ScriptLineNumber)")
} finally {
    $port.WriteLine("$nonce $reason")
    $port.Close()
    shutdown.exe /s /t 0
}
