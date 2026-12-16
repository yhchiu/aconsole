$ErrorActionPreference='Stop'
$dir=$env:LAB_DIR
$tab=[int][IO.File]::ReadAllText("$dir\next")
$n=0
$text='abcdef0123456789'*3
$beat="$dir\beat-$tab"
while ($true) {
    if ($n -lt 2500 -or [IO.File]::Exists("$dir\active-$tab")) {
        $batch=[Text.StringBuilder]::new()
        foreach ($i in 1..10) {
            $n++
            $null=$batch.AppendLine(('{0:D2}-{1:D10}-{2}' -f $tab,$n,$text))
        }
        [Console]::Write($batch.ToString())
        if ($n -eq 2500) { [IO.File]::WriteAllText($beat,[string]$PID) }
        if ($n -ge 2500) { [IO.File]::SetLastWriteTimeUtc($beat,[DateTime]::UtcNow) }
    }
    if ($n -ge 2500) { Start-Sleep -Milliseconds 100 }
    else { Start-Sleep -Milliseconds 10 }
}
