param([switch] $Interactive)

$ErrorActionPreference = 'Stop'
$runtime = Join-Path (Split-Path (Split-Path $PSScriptRoot)) 'target/public-client-test'
$statePath = Join-Path $runtime 'runtime-state.json'
$mutex = [Threading.Mutex]::new($false, 'Global\SkrillaxPublicServerStart')
$ownsMutex = $false
$started = @()
$logStamp = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
$exitCode = 0

function Get-ServerListener([int] $Port, [string] $Address) {
    $listeners = @(Get-NetTCPConnection -State Listen -LocalPort $Port -ErrorAction SilentlyContinue)
    if ($listeners.Count -eq 0) { return }
    if ($listeners.Count -ne 1 -or $listeners[0].LocalAddress -ne $Address) {
        throw "Port $Port is occupied by an unexpected listener."
    }
    $listeners[0]
}

function Start-GameService([string] $Service, [string] $Binary, [int] $Port) {
    if ([IO.Path]::GetFileName($Binary) -ne $Binary) { throw "Invalid $Service executable name." }
    $exe = (Resolve-Path -LiteralPath (Join-Path $runtime $Binary)).Path
    $listener = Get-ServerListener $Port $state.ip
    if ($listener) {
        $running = Get-Process -Id $listener.OwningProcess
        if ($running.Path -ne $exe) { throw "$Service port is owned by $($running.ProcessName)." }
        $state."${Service}Pid" = $running.Id
        Write-Host "$Service is already running."
        return
    }

    if ($Service -eq 'agent' -and (Get-ServerListener $state.rpcPort '127.0.0.1')) {
        throw "The Agent RPC port is already occupied."
    }

    $stdout = "$Service-shortcut-$logStamp.stdout.log"
    $stderr = "$Service-shortcut-$logStamp.stderr.log"
    Write-Host "Starting $Service..."
    $process = Start-Process -FilePath $exe -WorkingDirectory $runtime -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput (Join-Path $runtime $stdout) -RedirectStandardError (Join-Path $runtime $stderr)
    $script:started += $process
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    do {
        if ($process.HasExited) { throw "$Service exited ($($process.ExitCode)). See $stderr." }
        $listener = Get-ServerListener $Port $state.ip
        if ($listener -and $listener.OwningProcess -ne $process.Id) {
            throw "Another process took port $Port."
        }
        if ($listener) {
            $state."${Service}Pid" = $process.Id
            $state."${Service}Stdout" = $stdout
            $state."${Service}Stderr" = $stderr
            return
        }
        Start-Sleep -Milliseconds 400
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "$Service did not listen on $Port. See $stderr."
}

try {
    try {
        $ownsMutex = $mutex.WaitOne(0)
    } catch [Threading.AbandonedMutexException] {
        $ownsMutex = $true
    }
    if (!$ownsMutex) {
        Write-Host 'A server launch is already in progress.'
        return
    }

    $state = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json
    if (!(Get-NetIPAddress -AddressFamily IPv4 -IPAddress $state.ip -ErrorAction SilentlyContinue)) {
        throw "The server IP $($state.ip) is unavailable on this computer."
    }

    $cluster = (Resolve-Path -LiteralPath $state.cluster).Path
    $hba = (Resolve-Path -LiteralPath (Join-Path $runtime 'pg-hba.conf')).Path.Replace('\', '/')
    $pgCtl = (Get-Command pg_ctl.exe).Source
    $pgReady = Join-Path (Split-Path $pgCtl) 'pg_isready.exe'
    $pgListener = Get-ServerListener $state.postgresPort '127.0.0.1'
    if (!$pgListener) {
        Write-Host 'Starting PostgreSQL...'
        $pgArguments = '-D "{0}" -l "{1}" -o "-h 127.0.0.1 -p {2} -c hba_file=\"{3}\"" -t 30 -w start' -f `
            $cluster, (Join-Path $runtime 'postgres.log'), $state.postgresPort, $hba
        $pgLaunch = Start-Process -FilePath $pgCtl -ArgumentList $pgArguments -WindowStyle Hidden -PassThru `
            -RedirectStandardOutput (Join-Path $runtime "postgres-shortcut-$logStamp.stdout.log") `
            -RedirectStandardError (Join-Path $runtime "postgres-shortcut-$logStamp.stderr.log")
        if (!$pgLaunch.WaitForExit(35000) -or $pgLaunch.ExitCode -ne 0) {
            throw "PostgreSQL did not start. See postgres-shortcut-$logStamp.stderr.log and postgres.log."
        }
        $pgListener = Get-ServerListener $state.postgresPort '127.0.0.1'
    }
    $clusterPid = Get-Content -LiteralPath (Join-Path $cluster 'postmaster.pid') -TotalCount 1
    if (!$pgListener -or $pgListener.OwningProcess -ne [int] $clusterPid) {
        throw 'PostgreSQL listener does not belong to the configured cluster.'
    }
    & $pgReady -h 127.0.0.1 -p $state.postgresPort -U baseline_app -d $state.database -t 3
    if ($LASTEXITCODE -ne 0) { throw 'PostgreSQL is not accepting connections.' }
    $state.postgresPid = $pgListener.OwningProcess

    $env:PGPORT = [string] $state.postgresPort
    $env:NO_PROXY = '127.0.0.1,localhost'
    $env:RUST_LOG = 'info'
    Start-GameService 'agent' $state.agentBinary $state.agentPort
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    do {
        $agent = Get-Process -Id $state.agentPid
        $rpc = Get-ServerListener $state.rpcPort '127.0.0.1'
        if ($rpc) {
            if ($rpc.OwningProcess -ne $agent.Id) { throw 'Another process took the Agent RPC port.' }
            $status = Invoke-RestMethod -Uri "http://127.0.0.1:$($state.rpcPort)/status" -TimeoutSec 5
            if ($status.healthy -ne $true) { throw 'The Agent reports an unhealthy status.' }
            break
        }
        Start-Sleep -Milliseconds 400
    } while ([DateTime]::UtcNow -lt $deadline)
    if (!$rpc) { throw "Agent RPC did not start. See $($state.agentStderr)." }

    Start-GameService 'gateway' 'gateway-v657.exe' $state.gatewayPort

    $state.rpcHealthy = $true
    $state | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath "$statePath.tmp" -Encoding UTF8
    Move-Item -LiteralPath "$statePath.tmp" -Destination $statePath -Force
    Write-Host "Server ready at $($state.ip):$($state.gatewayPort)"
} catch {
    foreach ($process in $started) {
        if (!$process.HasExited) { Stop-Process -InputObject $process -ErrorAction SilentlyContinue }
    }
    Write-Host $_.Exception.Message -ForegroundColor Red
    Write-Host "Logs: $runtime"
    $exitCode = 1
} finally {
    if ($ownsMutex) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
if ($Interactive) { Read-Host 'Press Enter to close this window' | Out-Null }
exit $exitCode
