. D:\input.ps1
$reason = 'failed'
$file = "$pwd\custom.toml"
foreach ($language in 'en','zh-TW') {
    $source = @"
# hand edited
[ui]
language="$language"
[colors]
background=[21,36,55]
[shell]
program="powershell.exe"
args=["-NoProfile","-Command","[Console]::Write('READY'); [Console]::ReadLine()"]
[window]
initial_columns=80
initial_rows=24
[keys]
settings="F9"
copy_tab="Ctrl+Shift+D"
"@
    [IO.File]::WriteAllText($file,$source)
    $app = Start-Terminal custom.toml
    try {
        Wait-Page '^READY$'
        Wait-Condition { [LabInput]::Background((Window)) }
        $port.WriteLine('terminal-pixel')
        Send-Key 17,16,77
        Send-Key 39
        Send-Key 27
        Send-Key 17,16,70
        Send-Key 88
        Send-Key 27
        Send-Key 65
        Wait-Page '^READYa$'
        Send-Key 17,16,87
        Send-Key 13
        Wait-Page '^READYa$'
        Send-Key 17,16,77
        Send-Key 37
        Send-Key 37
        Send-Key 13
        Wait-Settings $true
        Wait-Condition { ![LabInput]::Background((Window)) }
        $port.WriteLine('settings-pixel')
        $size = [LabInput]::Size((Window))
        Click-Point 65 226
        if (![LabInput]::SetWindowPos((Window), [IntPtr]::Zero,12,12,790,580,4)) { throw "resize" }
        Wait-Condition { [LabInput]::Size((Window))[2] -lt $size[2] }
        Send-Key 27
        Wait-Settings $false 0
        Wait-Condition { [LabInput]::Background((Window)) }
        $port.WriteLine('restored-pixel')
        Check-File $source

        Send-Key 120
        Wait-Settings $true
        Click-Point 60 123
        Click-Point 300 211
        Set-Clipboard -Value 'about'
        Send-Key 17,86
        Click-Point 588 286
        Set-Clipboard -Value 'Ctrl+Shift+C'
        Send-Key 17,86
        Send-Key 17,83
        Wait-Settings $true
        Check-File $source
        Send-Key 17,65
        Set-Clipboard -Value 'F8'
        Send-Key 17,86
        (Get-Item $file).IsReadOnly = $true
        Send-Key 17,83
        Wait-Settings $true
        Check-File $source
        (Get-Item $file).IsReadOnly = $false
        Click-Point 140 ($size[3]-20)
        Wait-Condition {
            $app.Refresh()
            $app.MainWindowTitle -in 'aconsole — Settings reloaded','aconsole — 設定已重新載入'
        }
        Wait-Settings $true
        $edited = [IO.File]::ReadAllText($file)
        if ($edited -notmatch 'about\s*=\s*"F8"') { throw }
        Click-Point 60 56
        Click-Point 517 169
        Send-Key 27
        Wait-Condition {
            $script:editor.Refresh()
            $script:editor.MainWindowTitle -in 'aconsole — Unsaved settings','aconsole — 尚未儲存的設定'
        }
        Send-Key 16,9
        Send-Key 13
        Wait-Settings $false 0
        Check-File $edited
        Send-Key 119
        Wait-Settings $true
        # This point is empty on About and would toggle a checkbox on General.
        Click-Point 517 169
        Send-Key 27
        Wait-Settings $false 0
        Check-File $edited

        Send-Key 120
        Wait-Settings $true
        # Escape leaves only the font list. Enter chooses the one match.
        Click-Point 60 192
        Set-Clipboard -Value 'jetbrains'
        Click-Point 868 195
        Send-Key 17,86
        Send-Key 27
        Wait-Settings $true
        Check-File $edited
        Click-Point 868 195
        Send-Key 17,86
        Send-Key 13
        Send-Key 17,83
        Wait-Settings $false 10
        if ([IO.File]::ReadAllText($file) -notmatch 'family\s*=\s*"JetBrains Mono NL"') { throw }
        [IO.File]::WriteAllText($file,$edited)
        Start-Sleep -Milliseconds 800

        Send-Key 120
        Wait-Settings $true
        Click-Point 517 169
        $external = $edited + "`n[font]`nsize = 15.0 # external`n"
        [IO.File]::WriteAllText($file,$external)
        Start-Sleep -Milliseconds 800
        Send-Key 17,83
        Wait-Settings $true
        Check-File $external
        Click-Point 300 ($size[3]-20)
        Click-Point 517 169
        Send-Key 17,83
        Wait-Settings $false 10
        $saved = [IO.File]::ReadAllText($file)
        if ($saved -notmatch 'show_menu_bar\s*=\s*true' -or !$saved.Contains('15.0 # external') -or !$saved.StartsWith('# hand edited')) { throw }
        # Switch from US English to Microsoft Bopomofo and select candidate one.
        $reason = 'environment'
        Send-Key 91,32
        Start-Sleep -Seconds 1
        Send-Key 83
        Send-Key 85
        Send-Key 51
        Send-Key 40
        Start-Sleep -Milliseconds 800
        Send-Key 49
        Send-Key 13
        Wait-Page '^READYa你$'
        Send-Key 91,32
        Start-Sleep -Seconds 1
        $reason = 'failed'
        Send-Key 90
        Wait-Page '^READYa你z$'
        Send-Key 17,16,87
        Send-Key 39
        Send-Key 13
        if (!$app.WaitForExit(15000) -or $app.ExitCode) { throw }
    } catch {
        if ($_.Exception.Message -like '*focus*') { $reason='focus' }
        $port.WriteLine('trace '+(($_.ScriptStackTrace -split '\r?\n' | ForEach-Object { ($_ -replace '\D','') }) -join '-'))
        throw
    } finally { Stop-Terminal }
}
$port.WriteLine('settings2')
