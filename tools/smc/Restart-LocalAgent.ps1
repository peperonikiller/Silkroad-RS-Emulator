# Only a matching local game agent may exit, and only through its atomic idle check.
param([Parameter(Mandatory=$true)][int]$AgentPid)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if ($env:SILKROAD_SMC_ROOT) { $root = (Resolve-Path -LiteralPath $env:SILKROAD_SMC_ROOT).Path }
$exe = (Resolve-Path (Join-Path $root 'target\debug\silkroad-agent.exe')).Path
$dir = Join-Path $env:LOCALAPPDATA 'SilkyRoad\SMC'
function Test-AgentPorts([int]$Expected) {
    # Windows can also forward the LAN game port to this loopback listener.
    $listeners = @(Get-NetTCPConnection -State Listen -LocalAddress 127.0.0.1 -LocalPort 15780,15337 -ErrorAction SilentlyContinue)
    return ($listeners.Count -ge 2 -and $listeners.LocalPort -contains 15780 -and
        $listeners.LocalPort -contains 15337 -and !($listeners | Where-Object OwningProcess -ne $Expected))
}
$agent = Get-Process -Id $AgentPid
if ($agent.Path -ne $exe -or !(Test-AgentPorts $AgentPid)) { exit 2 }
$rpc = 'http://127.0.0.1:15337'
$state = Invoke-RestMethod "$rpc/status" -TimeoutSec 4 -MaximumRedirection 0
$hunters = if ($null -eq $state.offline_hunters) { 0 } else { $state.offline_hunters }
if ($null -eq $state.sessions -or $state.sessions -lt 0 -or $state.sessions -ne $hunters -or $state.reservations -ne 0 -or !$state.accepting -or !$state.healthy) { exit 2 }
$key = [IO.File]::ReadAllText((Join-Path $dir 'agent.key'))
if ($key -cnotmatch '^[0-9a-f]{64}$' -or $agent.HasExited) { exit 2 }
$reply = Invoke-RestMethod "$rpc/smc/restart" -Method Post -TimeoutSec 5 -MaximumRedirection 0 -ContentType 'application/json' -Headers @{Authorization="Bearer $key"} -Body (@{pid=$AgentPid} | ConvertTo-Json -Compress)
if ($reply.pid -ne $AgentPid -or !$agent.WaitForExit(90000)) { exit 3 }
if (Get-NetTCPConnection -State Listen -LocalAddress 127.0.0.1 -LocalPort 15780,15337 -ErrorAction SilentlyContinue) { exit 3 }
# Return to the console before spawning the replacement so it inherits no helper pipes.
exit 0
