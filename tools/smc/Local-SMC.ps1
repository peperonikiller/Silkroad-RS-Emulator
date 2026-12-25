# Start or stop the dashboard only. Timed restarts are opt-in.
[CmdletBinding()]
param([switch]$Stop, [switch]$Open, [ValidateRange(1,65535)][int]$Port=17888,
    [string]$ServerRoot=(Join-Path $PSScriptRoot '..\..'))
$ErrorActionPreference = 'Stop'
$entry = Join-Path $PSScriptRoot 'server.mjs'
$dir = Join-Path $env:LOCALAPPDATA 'SilkyRoad\SMC'
$base = "http://localhost:$Port/"
$state = "http://127.0.0.1:$Port/api/health"
function Find-LocalPanel {
    $listeners = @(Get-NetTCPConnection -State Listen -LocalPort $Port -ErrorAction SilentlyContinue)
    if (!$listeners.Count) {return}
    if ($listeners.Count -ne 1 -or $listeners[0].LocalAddress -ne '127.0.0.1') {throw "Port $Port is already in use."}
    $id = $listeners[0].OwningProcess
    $process = Get-CimInstance Win32_Process -Filter "ProcessId=$id"
    if ($process.Name -ne 'node.exe' -or !$process.CommandLine.Contains($entry) -or !$process.CommandLine.Contains('--local')) {
        throw "Port $Port belongs to another application."
    }
    $health = Invoke-RestMethod -Uri $state -TimeoutSec 3 -MaximumRedirection 0
    if ($health.service -ne 'silkroad-local-smc' -or $health.pid -ne $id) {throw 'Local panel identity check failed.'}
    return (Get-Process -Id $id)
}
$panel = Find-LocalPanel
if ($Stop) {
    if ($panel) {
        Stop-Process -InputObject $panel
        if (!$panel.WaitForExit(5000)) { throw 'Local panel did not exit.' }
    }
    return
}
if (!$panel) {
    $node = Get-Command node.exe -ErrorAction SilentlyContinue
    $exe = if ($node) { $node.Source } else { Join-Path $env:ProgramFiles 'nodejs\node.exe' }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $previousRoot = $env:SILKROAD_SMC_ROOT
    try {
        $env:SILKROAD_SMC_ROOT = (Resolve-Path -LiteralPath $ServerRoot).Path
        $child = Start-Process -FilePath $exe -ArgumentList ('"' + $entry + '"'),'--local','--port',"$Port" -WorkingDirectory $PSScriptRoot -WindowStyle Hidden -PassThru -RedirectStandardOutput "$dir\panel.log" -RedirectStandardError "$dir\panel.err"
    } finally { $env:SILKROAD_SMC_ROOT = $previousRoot }
    for ($i=0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 350
        if ($child.HasExited) { throw "Dashboard failed. Check $dir\panel.err" }
        $panel = Find-LocalPanel
        if ($panel -and $panel.Id -eq $child.Id) {break}
    }
    if (!$panel -or $panel.Id -ne $child.Id) { throw "Dashboard did not start. Check $dir\panel.err" }
}
Write-Host "Server dashboard $base"
if ($Open) { Start-Process -FilePath $base }
