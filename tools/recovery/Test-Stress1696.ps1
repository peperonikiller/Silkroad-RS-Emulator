# Stress test on a scratch agent, gateway and database, all on 127.0.0.1.
# See docs/stress-test.md. Needs debug builds of --bins --examples.
param(
    [Parameter(Mandatory)] [string] $AssetDirectory,
    [int] $Players = 20,
    [int] $Seconds = 60,
    [uint64] $Seed = 1696,
    [string] $Phases = 'crowd,lines,hostile,gateway',
    # Lines of "OPCODE hex" for one player, with -Phases replay.
    [string] $Replay
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
$assets = (Resolve-Path -LiteralPath $AssetDirectory).Path.Replace('\', '/')
$run = Join-Path $repo ('target/stress-1696/' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
$pg = "$run/pg"
$bin = "$repo/target/debug"
New-Item -ItemType Directory -Path "$run/configs/cluster" -Force | Out-Null
Copy-Item "$repo/configs/cluster/region_bind_assoc.toml" "$run/configs/cluster/"
Copy-Item "$repo/configs/loot" "$run/configs/loot" -Recurse
if ($Phases -eq 'social') {
    # Weak monsters drop coins instead of gold. The party has to share both.
    $tokens = "$run/configs/loot/level-tokens.ron"
    $roll = '(pool: "monks-token",'
    $text = [IO.File]::ReadAllText($tokens)
    if (!$text.Contains($roll)) { throw 'No coins in level-tokens.ron' }
    [IO.File]::WriteAllText($tokens, $text.Replace($roll, "(pool: `"gold`", attempts: 1, chance: 1.0),`n            $roll"))
}
function Write-Plain([string] $Path, [string] $Text) { [IO.File]::WriteAllText($Path, $Text) }

$ports = @()
foreach ($p in (Get-Random -InputObject (21000..29000) -Count 100)) {
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $p)
    try { $listener.Start(); $ports += $p } catch {} finally { $listener.Stop() }
    if ($ports.Count -eq 5) { break }
}
if ($ports.Count -ne 5) { throw 'Five scratch ports required' }
$dbPort, $agentPort, $rpcPort, $gatewayPort, $noShardPort = $ports
$repoToml = $repo.Replace('\', '/')
$regions = 25000, 25254, 25255, 26265
$disabled = (0..65535 | Where-Object { $_ -notin $regions }) -join ','
$database = @"
[database]
host = "127.0.0.1"
port = $dbPort
user = "recovery_fixture"
password = ""
database = "postgres"
"@
Write-Plain "$run/configs/agent_server.toml" @"
listen-address = "127.0.0.1"
listen-port = $agentPort
external-address = "127.0.0.1:$agentPort"
rpc-address = "127.0.0.1"
rpc-listen-address = "127.0.0.1"
rpc-port = $rpcPort
max-player-count = $($Players + 20)
$database
[game]
data-location = "$assets"
persist-interval = 5
client-timeout = 60
unique-spawns-enabled = false
disabled-regions = [$disabled]
[game.loot]
directory = "$($run.Replace('\', '/'))/configs/loot"
rate = 1.0
[game.starter-gear]
directory = "$repoToml/configs/starter-gear"
"@
Write-Plain "$run/configs/gateway_server.toml" @"
listen-address = "127.0.0.1"
listen-port = $gatewayPort
agent-healthcheck-interval = 1
$database
"@

# The service reads "stop" from its input for a clean shutdown.
function Start-Service1696([string] $Name) {
    $info = [Diagnostics.ProcessStartInfo]::new('cmd.exe', "/c `"`"$bin/$Name.exe`" > `"$run/$Name.log`" 2>&1`"")
    $info.WorkingDirectory = $run
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    [Diagnostics.Process]::Start($info)
}
function Get-Server($Shell) {
    $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($Shell.Id)" | Where-Object Name -like 'silkroad-*' | Select-Object -First 1
    if ($child) { Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue }
}
function Wait-Ready([string] $Name, $Shell) {
    $end = (Get-Date).AddSeconds(120)
    while (!(Select-String -LiteralPath "$run/$Name.log" -Pattern 'SKRILLAX_SMC_READY' -Quiet -ErrorAction SilentlyContinue)) {
        if ($Shell.HasExited) { throw "$Name stopped at start, see $run/$Name.log" }
        if ((Get-Date) -gt $end) { throw "$Name did not start, see $run/$Name.log" }
        Start-Sleep -Milliseconds 300
    }
}

$agent = $gateway = $null
$failed = $false
try {
    cmd /c "initdb -D ""$pg"" -U recovery_admin -A trust --no-locale --encoding=UTF8 > ""$run/pg-init.log"" 2>&1"
    if ($LASTEXITCODE -ne 0) { throw 'initdb failed' }
    $pgArgs = '-D "{0}" -l "{1}" -o "-h 127.0.0.1 -p {2}" -w start' -f $pg, "$run/postgres.log", $dbPort
    $start = Start-Process (Get-Command pg_ctl).Source -ArgumentList $pgArgs -WindowStyle Hidden -PassThru
    $null = $start.Handle
    if (!$start.WaitForExit(20000) -or $start.ExitCode -ne 0) { throw 'Scratch PostgreSQL start failed' }
    $opts = @('-X', '-w', '-q', '-At', '-v', 'ON_ERROR_STOP=1', '-h', '127.0.0.1', '-p', "$dbPort", '-d', 'postgres', '-U', 'recovery_admin')
    if ([IO.Path]::GetFullPath((& psql @opts -c 'SHOW data_directory')) -ne [IO.Path]::GetFullPath($pg)) { throw 'Wrong PostgreSQL data directory' }
    $all = foreach ($file in Get-ChildItem "$repo/migrations" -File -Filter '*.sql' | Sort-Object Name) { "\i '$($file.FullName.Replace('\', '/'))'" }
    Write-Plain "$run/migrate.sql" (($all -join "`n") + "`n")
    cmd /c "psql $($opts -join ' ') -f ""$run/migrate.sql"" > ""$run/migrate.log"" 2>&1"
    if ($LASTEXITCODE -ne 0) { throw "Migration failed, see $run/migrate.log" }
    @'
CREATE ROLE recovery_fixture LOGIN;
GRANT USAGE ON SCHEMA public TO recovery_fixture;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO recovery_fixture;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO recovery_fixture;
'@ | & psql @opts
    if ($LASTEXITCODE -ne 0) { throw 'Role setup failed' }

    $env:SR_CLUSTER_SECRET = [guid]::NewGuid().ToString('N') + [guid]::NewGuid().ToString('N')
    $env:SKRILLAX_SMC_CHILD = '1'
    $env:RUST_LOG = 'info'
    # Nothing listens there. The default address belongs to a real local shard.
    $env:SR_SHARD_ADDR = "127.0.0.1:$noShardPort"
    # Backtraces of plain warnings would stall the game loop for seconds.
    Remove-Item Env:RUST_BACKTRACE -ErrorAction SilentlyContinue
    $agent = Start-Service1696 silkroad-agent
    Wait-Ready silkroad-agent $agent
    $gateway = Start-Service1696 silkroad-gateway
    Wait-Ready silkroad-gateway $gateway
    $memory = { param($shell) $p = Get-Server $shell; if ($p) { [math]::Round($p.PrivateMemorySize64 / 1MB) } else { 'gone' } }
    $before = "agent $(& $memory $agent) MB, gateway $(& $memory $gateway) MB"

    $env:SR_STRESS_AGENT = "$agentPort"; $env:SR_STRESS_GATEWAY = "$gatewayPort"; $env:SR_STRESS_RPC = "$rpcPort"; $env:SR_STRESS_DATABASE = "$dbPort"
    $env:SR_STRESS_PLAYERS = "$Players"; $env:SR_STRESS_SECONDS = "$Seconds"; $env:SR_STRESS_SEED = "$Seed"; $env:SR_STRESS_PHASES = $Phases
    $env:SR_STRESS_TRAIL = "$run/trail"; $env:SR_JOIN_MEDIA = "$assets/Media.pk2"
    if ($Replay) { $env:SR_STRESS_REPLAY = (Resolve-Path -LiteralPath $Replay).Path }
    & "$bin/examples/stress_probe.exe"
    if ($LASTEXITCODE -ne 0) { $failed = $true }
    Write-Output "MEMORY before: $before; after: agent $(& $memory $agent) MB, gateway $(& $memory $gateway) MB"

    foreach ($service in @{ Name = 'silkroad-agent'; Shell = $agent }, @{ Name = 'silkroad-gateway'; Shell = $gateway }) {
        if ($service.Shell.HasExited) {
            Write-Output "FAIL $($service.Name) ended during the test with code $($service.Shell.ExitCode)"
            $failed = $true
        } else {
            $service.Shell.StandardInput.WriteLine('stop')
            if (!$service.Shell.WaitForExit(60000)) { Write-Output "FAIL $($service.Name) did not stop within 60 s"; $failed = $true }
            elseif ($service.Shell.ExitCode -ne 0) { Write-Output "FAIL $($service.Name) stopped with code $($service.Shell.ExitCode)"; $failed = $true }
        }
        $panics = @(Select-String -LiteralPath "$run/$($service.Name).log" -Pattern 'panicked at' -Context 0, 1)
        if ($panics) {
            $failed = $true
            $panics | Group-Object { $_.Line -replace '^.*panicked at ', '' } | ForEach-Object {
                Write-Output "PANIC x$($_.Count) $($service.Name) $($_.Name) $($_.Group[0].Context.PostContext[0])"
            }
        }
        $lines = @(Get-Content "$run/$($service.Name).log" | Where-Object { $_ -match '\s(ERROR|WARN)\s' })
        $lines | ForEach-Object { ($_ -replace '\x1b\[[0-9;]*m', '' -replace '^\S+\s+', '' -replace '\d+', '#').Substring(0, [math]::Min(150, ($_ -replace '\x1b\[[0-9;]*m', '' -replace '^\S+\s+', '' -replace '\d+', '#').Length)) } |
            Group-Object | Sort-Object Count -Descending | Select-Object -First 12 | ForEach-Object { Write-Output "LOG x$($_.Count) $($_.Name)" }
    }
} finally {
    foreach ($shell in $agent, $gateway) {
        if ($shell -and !$shell.HasExited) {
            $server = Get-Server $shell
            if ($server) { Stop-Process -Id $server.Id -Force }
        }
    }
    if (Test-Path -LiteralPath "$pg/postmaster.pid") { cmd /c "pg_ctl -D ""$pg"" -m fast -w stop > ""$run/pg-stop.log"" 2>&1" }
    Write-Output "Evidence: $run"
}
if ($failed) { exit 1 }
Write-Output 'PASS stress test and clean shutdown'
