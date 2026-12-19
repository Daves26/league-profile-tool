param([int]$Seconds = 8)
$ErrorActionPreference = "Stop"
$exe = Get-Item -LiteralPath (Join-Path $PSScriptRoot "..\target\release\league-profile.exe")
$clock = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $exe.FullName -WorkingDirectory $exe.DirectoryName -WindowStyle Hidden -PassThru
try {
    $idle = $p.WaitForInputIdle(10000)
    $first = $clock.ElapsedMilliseconds
    Start-Sleep -Seconds 2
    $p.Refresh()
    if ($p.HasExited) { throw "The application exited with code $($p.ExitCode)" }
    $cpu = $p.TotalProcessorTime.TotalMilliseconds
    $start = $clock.Elapsed.TotalMilliseconds
    Start-Sleep -Seconds $Seconds
    $p.Refresh()
    $used = $p.TotalProcessorTime.TotalMilliseconds - $cpu
    [PSCustomObject]@{
        Ready = $idle
        InputIdleMs = $first
        Title = $p.MainWindowTitle
        Responding = $p.Responding
        ExeMiB = [Math]::Round($exe.Length / 1MB,2)
        WorkingSetMiB = [Math]::Round($p.WorkingSet64 / 1MB,2)
        PrivateMiB = [Math]::Round($p.PrivateMemorySize64 / 1MB,2)
        CPUms = $used
        CPUpercent = [Math]::Round(100 * $used / ($clock.Elapsed.TotalMilliseconds - $start) / [Environment]::ProcessorCount,3)
        SampleSeconds = $Seconds
    }
} finally {
    if (!$p.HasExited) {
        $null = $p.CloseMainWindow()
        if (!$p.WaitForExit(2000)) { $p.Kill() }
    }
    $p.Dispose()
}
