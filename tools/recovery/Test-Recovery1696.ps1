param(
    [string] $AssetDirectory,
    [switch] $Closed,
    [switch] $Market,
    [switch] $ReturnItems,
    [switch] $CityTravel,
    [switch] $Quests,
    [switch] $QuestItems,
    [switch] $MonsterSync,
    [switch] $Macro,
    [switch] $Proximity,
    [switch] $Party,
    [switch] $Attendance,
    [switch] $PartyLoot,
    [switch] $Outfit
)
$ErrorActionPreference = 'Stop'
if ($Market -and ($PSBoundParameters.Keys | Where-Object { $_ -notin 'Market', 'AssetDirectory' })) { throw 'Market is a scenario of its own.' }
function Write-Plain([string] $Path) { [IO.File]::WriteAllText($Path, (($input | Out-String).Trim() + "`n")) }
if (@($CityTravel, $Quests, $QuestItems, $MonsterSync, $Macro, $Proximity, $Party, $Outfit).Where({ $_ }).Count -gt 1) { throw 'Choose one fixture scenario.' }
if ($Attendance -and !$Party) { throw 'Attendance extends the Party fixture.' }
if ($PartyLoot -and !$Party) { throw 'PartyLoot extends the Party fixture.' }
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
$run = Join-Path (Join-Path $repo 'target/recovery-1696') ("runtime-" + (Get-Date -Format 'HHmmssfff') + $(if ($Closed) { '-closed' }))
$pg = Join-Path $run 'pg'
New-Item -ItemType Directory -Path "$run/configs" -Force | Out-Null
$env:SR_CLUSTER_SECRET = [guid]::NewGuid().ToString('N') + [guid]::NewGuid().ToString('N')
New-Item -ItemType Directory -Path "$run/configs/cluster" -Force | Out-Null
Copy-Item "$repo/configs/cluster/region_bind_assoc.toml" "$run/configs/cluster/"
$ports = @()
foreach ($p in (Get-Random -InputObject (21000..29000) -Count 100)) {
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $p)
    try { $listener.Start(); $ports += $p } catch {} finally { $listener.Stop() }
    if ($ports.Count -eq 6) { break }
}
if ($ports.Count -ne 6) { throw 'Six scratch ports required' }
$dbPort,$agentPort,$rpcPort,$gatewayPort,$smcPort,$noShardPort = $ports
# Nothing listens there. The default address belongs to a real local shard.
$env:SR_SHARD_ADDR = "127.0.0.1:$noShardPort"
$panel = $null
$root = "http://127.0.0.1:$smcPort"
$repoToml = $repo.Replace('\','/')
if (!$AssetDirectory) { $AssetDirectory = Join-Path $repo '../Silkroad' }
$assets = (Resolve-Path -LiteralPath $AssetDirectory).Path.Replace([char]92, [char]47)
foreach ($asset in 'Media.pk2', 'Data.pk2') {
    if (!(Test-Path -LiteralPath (Join-Path $assets $asset) -PathType Leaf)) { throw "Missing asset $asset" }
}
foreach ($binary in 'silkroad-agent.exe', 'silkroad-gateway.exe', 'examples/recovery_probe.exe') {
    if (!(Test-Path -LiteralPath "$repo/target/debug/$binary" -PathType Leaf)) {
        throw "Build Gateway, Agent and the recovery probe before running this test."
    }
}
$opts = @('-X','-w','-q','-At','-v','ON_ERROR_STOP=1','-h','127.0.0.1','-p',"$dbPort",'-d','postgres')
$profile = "$run/profile.json"
@{name='v1696 recovery fixture'; directory=$run; postgresPort=$dbPort; agentPort=$agentPort; gatewayPort=$gatewayPort; rpcPort=$rpcPort} |
    ConvertTo-Json | Write-Plain $profile
$fixtureRegions = @(25001, 25254, 26521, 26959, 26960)
$spawnerAmount = 10
$fixtureLevelCap = 140
# The probes need a Monk's Token from one kill. The shipped chance is lower.
Copy-Item "$repo/configs/loot" "$run/configs/loot" -Recurse
$tokenFile = "$run/configs/loot/level-tokens.ron"
$tokenText = [IO.File]::ReadAllText($tokenFile)
$certainTokens = $tokenText -replace '(\(pool: "monks-token", attempts: 1, chance: )[\d.]+\)', '${1}1.0)'
if ($certainTokens -eq $tokenText) { throw 'No Monk token rolls in level-tokens.ron' }
[IO.File]::WriteAllText($tokenFile, $certainTokens)
$questDropSettings = ''
if ($Quests -or $QuestItems) {
    $fixtureRegions = @(25255, 24490, 26702, 27727)
    if (!$Closed) { $fixtureRegions += 25254, 27983 }
    $spawnerAmount = 0
    $questDropSettings = @'
[game.drop]
experience = 0
sp-experience = 0
'@
} elseif ($Market) {
    $fixtureRegions = @(25000)
    $spawnerAmount = 0
} elseif ($CityTravel) {
    $routes = @(Import-Csv "$repo/../docs/Reference_Analysis/City_Gates_1696/routes.csv")
    if ($routes.Count -ne 36) { throw 'Expected 36 directed target city routes' }
    $fixtureRegions = @($routes.source_region + $routes.target_region | Sort-Object -Unique | ForEach-Object { [int]$_ })
    if ($Closed) {
        $fixtureRegions = @($fixtureRegions | Where-Object { $_ -ne 26265 })
        $fixtureLevelCap = 110
    }
    $spawnerAmount = 0
} elseif ($Proximity -or $Party -or $Outfit) {
    $fixtureRegions = @(25255)
    if ($PartyLoot) { $fixtureRegions += 25254 }
    $spawnerAmount = 0
} elseif ($MonsterSync -or $Macro) {
    $fixtureRegions = @(25255, 25254, 24490)
    if ($MonsterSync) {
        $fixtureRegions += @(Get-Content "$repo/silkroad-agent/data/world-uniques-1696.tsv" | ForEach-Object {
            [int]($_ -split "`t")[1]
        } | Sort-Object -Unique)
    }
    $spawnerAmount = 0
} elseif (!$Closed) {
    $fixtureRegions += 25000, 26265
}
$disabledRegions = (0..65535 | Where-Object { $_ -notin $fixtureRegions }) -join ','
@"
listen-address = "127.0.0.1"
listen-port = $agentPort
external-address = "127.0.0.1:$agentPort"
rpc-address = "127.0.0.1"
rpc-listen-address = "127.0.0.1"
rpc-port = $rpcPort

[database]
host = "127.0.0.1"
port = $dbPort
user = "recovery_fixture"
password = ""
database = "postgres"

[game]
data-location = "$assets"
persist-interval = 1
client-timeout = 150
unique-spawns-enabled = $(if ($MonsterSync) { 'true' } else { 'false' })
max-level = $fixtureLevelCap
disabled-regions = [$disabledRegions]

[game.spawner]
amount = $spawnerAmount

$questDropSettings

[game.loot]
directory = "$($run.Replace('\', '/'))/configs/loot"
rate = $(if ($MonsterSync -or $PartyLoot) { '2.0' } else { '1.0' })

[game.starter-gear]
directory = "$repoToml/configs/starter-gear"
"@ | Write-Plain "$run/configs/agent_server.toml"
@"
listen-address = "127.0.0.1"
listen-port = $gatewayPort
agent-healthcheck-interval = 1

[database]
host = "127.0.0.1"
port = $dbPort
user = "recovery_fixture"
password = ""
database = "postgres"
"@ | Write-Plain "$run/configs/gateway_server.toml"

function Wait-For([scriptblock]$Check, [string]$What, [int]$Seconds = 100) {
    $until = [DateTime]::UtcNow.AddSeconds($Seconds)
    while ([DateTime]::UtcNow -lt $until) {
        $result = & $Check
        if ($result) { return $result }
        Start-Sleep -Milliseconds 300
    }
    throw "Timeout waiting for $What, last value: $(if ($sql) { & psql @opts -U recovery_fixture -c $sql })"
}

function Api([string]$path, [string]$Method = 'GET', $Body = $null) {
    $params = @{ Uri="$root/api/$path"; Headers=$headers; Method=$Method; TimeoutSec=5 }
    if ($null -ne $Body) { $params.ContentType='application/json'; $params.Body=$Body | ConvertTo-Json -Depth 8 -Compress }
    Invoke-RestMethod @params
}

# A session may only give what docs/systems/natural-recovery.md allows, 0.5% of
# 200, the maximum at level 1, for HP and MP together, every 4 seconds.
# Return scrolls, gates, a new join and rebirth give nothing beside that.
function Assert-OnlyRest([string]$before, [string]$after, [double]$seconds, [bool]$reborn, [string]$what) {
    [int]$hp, [int]$mp = $before.Split('|')
    [int]$newHp, [int]$newMp = $after.Split('|')
    $steps = $newMp - $mp
    $limit = if ($hp -eq 0 -and !$reborn) { 0 } else { [math]::Floor($seconds / 4) }
    $rested = $steps -ge 0 -and $steps -le $limit
    # A rebirth fills the HP.
    $expectedHp = if ($reborn) { 200 } else { [math]::Min(200, $hp + $steps) }
    if (!$rested -or $newHp -ne $expectedHp) {
        throw "$what changed HP|MP from $before to $after in $([math]::Round($seconds, 1)) s"
    }
}

function Get-Vitals([string]$name) {
    $vitals = & psql @opts -U recovery_fixture -c "SELECT current_hp,current_mp FROM characters WHERE charname='$name'"
    if ($LASTEXITCODE -ne 0 -or $vitals -notmatch '^\d+\|\d+$') { throw "No vitals for $name" }
    $vitals
}

$restChecked = 'appoint','appoint-closed','appoint-tax','scroll','scroll-closed','closed','abort','recover','relog','combat','monster-sync','monster-town'
$lastVitals = @{}

function Prepare-Probe([string]$name, [int]$town, [int]$corpse) {
    $internal = & psql @opts -U recovery_fixture -c 'SELECT token FROM servers WHERE identifier=1'
    $fixture = & psql @opts -U recovery_fixture -c "SELECT u.id,u.username FROM users u JOIN characters c ON c.user_id=u.id WHERE c.charname='$name'"
    if ($LASTEXITCODE -ne 0 -or !$internal -or !$fixture) { throw 'Missing recovery fixture' }
    $uid,$username = $fixture.Split('|')
    $reserve = Invoke-RestMethod "http://127.0.0.1:$rpcPort/request" -Method Post -Headers @{TOKEN=$internal} -ContentType 'application/json' -Body (@{user_id=[int]$uid;username=$username} | ConvertTo-Json -Compress) -TimeoutSec 5
    if (!$reserve.Success) { throw 'Agent did not reserve a spot' }
    $env:SR_JOIN_PROBE_TOKEN = "$($reserve.Success.token)"
    $env:SR_JOIN_PROBE_USER = $username
    $env:SR_JOIN_PROBE_CHAR = $name
    $env:SR_JOIN_MEDIA = "$assets/Media.pk2"
    $env:SR_RECOVERY_VITALS = Get-Vitals $name
    $env:SR_RECOVERY_REGION = "$town"
    $env:SR_CORPSE_REGION = "$corpse"
}

function Probe([string]$name, [string]$scenario, [int]$town, [int]$corpse) {
    Prepare-Probe $name $town $corpse
    if ($scenario -in $restChecked) {
        & psql @opts -U recovery_fixture -c "UPDATE characters SET last_logout=NULL WHERE charname='$name'" | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Could not mark $name as playing" }
    }
    $before = $env:SR_RECOVERY_VITALS
    $clock = [Diagnostics.Stopwatch]::StartNew()
    & "$repo/target/debug/examples/recovery_probe.exe" "127.0.0.1:$agentPort" $scenario
    if ($LASTEXITCODE -ne 0) { throw "Native peer failed for $name / $scenario" }
    Wait-For { (Invoke-RestMethod "http://127.0.0.1:$rpcPort/status" -TimeoutSec 5).sessions -eq 0 } 'fixture disconnect' 10 | Out-Null
    if ($scenario -notin $restChecked) { return }
    $seconds = $clock.Elapsed.TotalSeconds
    Wait-For { (& psql @opts -U recovery_fixture -c "SELECT last_logout IS NOT NULL FROM characters WHERE charname='$name'") -eq 't' } "$name saved" 15 | Out-Null
    $after = Get-Vitals $name
    Assert-OnlyRest $before $after $seconds ($scenario -in 'combat','recover') "$name / $scenario"
    $lastVitals[$name] = $after
}

function Probe-City([string]$name, $route, [string]$scenario, [int]$gold, [int]$level, [int]$requestTarget = 0) {
    $sql = @"
INSERT INTO users (username, password) VALUES ('$name','unused');
INSERT INTO characters (user_id,server_id,charname,race,character_type,scale,current_hp,current_mp,
    level,max_level,exp,sp,sp_exp,gold,x,y,z,region)
SELECT id,1,'$name','chinese'::race,1907,100,1,0,$level,$level,12,7,31,$gold,
    $($route.source_x),$($route.source_y),$($route.source_z),$($route.source_region)
FROM users WHERE username='$name';
"@
    $sql | & psql @opts -U recovery_fixture
    if ($LASTEXITCODE -ne 0) { throw "Failed to seed $name" }
    $env:SR_TRAVEL_GOLD = "$gold"
    $env:SR_TRAVEL_FARE = $route.fare
    $env:SR_TRAVEL_REF = $route.source_ref
    $env:SR_TRAVEL_X = $route.source_x
    $env:SR_TRAVEL_Y = $route.source_y
    $env:SR_TRAVEL_Z = $route.source_z
    $env:SR_TRAVEL_TARGET = if ($requestTarget) { "$requestTarget" } else { $route.target }
    Probe $name $scenario $route.target_region $route.source_region

    $expected = if ($scenario -eq 'travel') {
        "$($route.target_region)|$($route.target_x)|$($route.target_y)|$($route.target_z)|$($gold-[int]$route.fare)|1|0"
    } else {
        "$($route.source_region)|$($route.source_x)|$($route.source_y)|$($route.source_z)|$gold|1|0"
    }
    $readback = & psql @opts -U recovery_fixture -c "SELECT region,x,y,z,gold,current_hp,current_mp FROM characters WHERE charname='$name'"
    if ($LASTEXITCODE -ne 0 -or $readback -ne $expected) { throw "Expected $name to save $expected, got $readback" }
    Write-Output "PASS persisted $($route.source)>$($route.target) / $scenario / $readback"
}

function Set-QuestFixtureLocation([string]$name, [int]$region, [double]$x, [double]$y, [double]$z) {
    & psql @opts -U recovery_fixture -c "UPDATE characters SET region=$region,x=$x,y=$y,z=$z,current_hp=200,last_logout=NULL,exp=CASE WHEN exp BETWEEN 13 AND 40 THEN 12 ELSE exp END,sp_exp=CASE WHEN sp_exp BETWEEN 32 AND 60 THEN 31 ELSE sp_exp END WHERE charname='$name'"
    if ($LASTEXITCODE -ne 0) { throw "Could not position $name" }
}

function Probe-QuestStage([string]$name, [string]$stage, [int]$region, [int]$state, [int]$exp, [int]$sp) {
    Probe $name "quest-$stage" $region $region
    $sql = "SELECT coalesce(q.state,0),coalesce(q.reward_pending,false),CASE WHEN c.exp BETWEEN 13 AND 40 THEN 12 ELSE c.exp END,c.sp FROM characters c LEFT JOIN character_quests q ON q.character_id=c.id WHERE c.charname='$name' AND c.last_logout IS NOT NULL"
    $expected = "$state|f|$exp|$sp"
    Wait-For { (& psql @opts -U recovery_fixture -c $sql) -eq $expected } "$name $stage progression $expected" 15 | Out-Null
    Write-Output "PASS PostgreSQL $name $stage $expected"
}

function Probe-QuestFollowup([string]$name, [string]$stage, [int]$region, [string]$expected) {
    $id = [int]$env:SR_QUEST_ID
    Probe $name "quest-follow-$stage" $region $region
    $sql = "SELECT coalesce(q.state,0),coalesce(q.reward_pending,false),coalesce(q.objective_counts,'{}'),CASE WHEN c.exp BETWEEN 13 AND 40 THEN 12 ELSE c.exp END,c.sp FROM characters c LEFT JOIN character_quests q ON q.character_id=c.id AND q.quest_id=$id WHERE c.charname='$name' AND c.last_logout IS NOT NULL"
    Wait-For { (& psql @opts -U recovery_fixture -c $sql) -eq $expected } "$name $stage progression $expected" 15 | Out-Null
    Write-Output "PASS PostgreSQL $name $stage $expected"
}

function Probe-QuestFollowups {
    @'
INSERT INTO users (username, password) VALUES ('cn_follow','unused'),('eu_follow','unused');
INSERT INTO game_user_roles (user_id,role) SELECT id,'developer' FROM users WHERE username IN ('cn_follow','eu_follow');
INSERT INTO characters (user_id,server_id,charname,race,character_type,scale,current_hp,current_mp,level,max_level,exp,sp,sp_exp,gold,x,y,z,region)
SELECT id,1,'CnFollow','chinese'::race,1907,100,200,0,2,2,12,7,31,12345,613.01,26.47,524.18,24490 FROM users WHERE username='cn_follow'
UNION ALL
SELECT id,1,'EuFollow','european'::race,14721,100,200,0,2,2,12,7,31,12345,164.94,163.16,1065.35,27983 FROM users WHERE username='eu_follow';
INSERT INTO character_quests (character_id,quest_id,state)
SELECT id,1128,2 FROM characters WHERE charname='CnFollow'
UNION ALL
SELECT id,1237,3 FROM characters WHERE charname='EuFollow';
'@ | & psql @opts -U recovery_admin
    if ($LASTEXITCODE -ne 0) { throw 'Follow-up quest fixture seed failed' }

    $fixtures = @(
        @{Name='EuFollow'; Id=1238; Region=27983; X=164.94; Y=163.16; Z=1065.35; Partial='{1}'; Full='{3}'; Exp=125; SP=9}
        @{Name='CnFollow'; Id=1129; Region=24490; X=613.01; Y=26.47; Z=524.18; Partial='{0,1}'; Full='{3,4}'; Exp=379; SP=10}
    )
    foreach ($fixture in $fixtures) {
        $env:SR_QUEST_ID = "$($fixture.Id)"
        $stages = @(
            @{Name='offer'; Expected='1|f|{}|12|7'}
            @{Name='partial'; Expected="1|f|$($fixture.Partial)|12|7"}
            @{Name='abandon'; Expected='0|f|{}|12|7'}
            @{Name='offer'; Expected='1|f|{}|12|7'}
            @{Name='hunt'; Expected="2|f|$($fixture.Full)|12|7"}
            @{Name='finish'; Expected="3|f|$($fixture.Full)|$($fixture.Exp)|$($fixture.SP)"}
            @{Name='relog'; Expected="3|f|$($fixture.Full)|$($fixture.Exp)|$($fixture.SP)"}
        )
        foreach ($stage in $stages) {
            Set-QuestFixtureLocation $fixture.Name $fixture.Region $fixture.X $fixture.Y $fixture.Z
            Probe-QuestFollowup $fixture.Name $stage.Name $fixture.Region $stage.Expected
        }
    }
    $prior = & psql @opts -U recovery_fixture -c "SELECT q.state,q.reward_pending,q.objective_counts FROM characters c JOIN character_quests q ON q.character_id=c.id WHERE c.charname='CnFollow' AND q.quest_id=1128"
    if ($prior -ne '2|f|{}') { throw "Prior quest changed during the follow-up: $prior" }
    Write-Output 'PASS legacy Ready row and unrelated quest preserved'
}

function Probe-CollectionStage($fixture, [string]$stage, [string]$expected) {
    $env:SR_QUEST_ID = "$($fixture.Id)"
    Set-QuestFixtureLocation $fixture.Name $fixture.Region $fixture.X $fixture.Y $fixture.Z
    Probe $fixture.Name "quest-collection-$stage" $fixture.Region $fixture.Region
    $sql = "SELECT coalesce(q.state,0),coalesce(q.reward_pending,false),coalesce(q.objective_counts,'{}'),CASE WHEN c.exp BETWEEN 13 AND 40 THEN 12 ELSE c.exp END,c.sp,(SELECT coalesce(sum(amount),0) FROM character_items WHERE character_id=c.id AND item_obj_id=$($fixture.Item)),(SELECT coalesce(sum(amount),0) FROM character_items WHERE character_id=c.id AND item_obj_id=38989) FROM characters c LEFT JOIN character_quests q ON q.character_id=c.id AND q.quest_id=$($fixture.Id) WHERE c.charname='$($fixture.Name)' AND c.last_logout IS NOT NULL"
    Wait-For { (& psql @opts -U recovery_fixture -c $sql) -eq $expected } "$($fixture.Name) $stage $expected" 15 | Out-Null
    Write-Output "PASS PostgreSQL $($fixture.Name) $stage $expected"
}

function Probe-QuestCollections {
    @'
INSERT INTO users (username,password) VALUES ('cn_collect','unused'),('eu_collect','unused');
INSERT INTO game_user_roles (user_id,role) SELECT id,'developer' FROM users WHERE username IN ('cn_collect','eu_collect');
INSERT INTO characters (user_id,server_id,charname,race,character_type,scale,current_hp,current_mp,level,max_level,exp,sp,sp_exp,gold,x,y,z,region)
SELECT id,1,'CnCollect','chinese'::race,1907,100,200,0,2,2,12,7,31,12345,582.14,21.17,487.13,24490 FROM users WHERE username='cn_collect'
UNION ALL
SELECT id,1,'EuCollect','european'::race,14721,100,200,0,2,2,12,7,31,12345,203.90,146.71,1034.04,27983 FROM users WHERE username='eu_collect';
'@ | & psql @opts -U recovery_admin
    if ($LASTEXITCODE -ne 0) { throw 'Collection quest fixture seed failed' }

    $fixtures = @(
        @{Name='CnCollect'; Id=1135; Item=40083; Region=24490; X=582.14; Y=21.17; Z=487.13; Count=7; Exp=195}
        @{Name='EuCollect'; Id=1245; Item=40195; Region=27983; X=203.90; Y=146.71; Z=1034.04; Count=2; Exp=68}
    )
    foreach ($fixture in $fixtures) {
        if ($fixture.Id -eq 1135) {
            Probe-CollectionStage $fixture inactive '0|f|{}|12|7|0|0'
        }
        Probe-CollectionStage $fixture offer '1|f|{}|12|7|0|0'
        if ($fixture.Id -eq 1135) {
            & psql @opts -U recovery_fixture -c "INSERT INTO character_items (character_id,item_obj_id,slot,upgrade_level,amount) SELECT id,7098,slot,0,1 FROM characters CROSS JOIN generate_series(17,48) AS slot WHERE charname='CnCollect'"
            if ($LASTEXITCODE -ne 0) { throw 'Could not fill the scratch bag' }
            Probe-CollectionStage $fixture full '1|f|{1}|12|7|1|0'
            & psql @opts -U recovery_fixture -c "DELETE FROM character_items i USING characters c WHERE c.id=i.character_id AND c.charname='CnCollect' AND i.item_obj_id=7098"
            if ($LASTEXITCODE -ne 0) { throw 'Could not remove scratch filler items' }
        } else {
            Probe-CollectionStage $fixture partial '1|f|{1}|12|7|1|0'
        }
        Probe-CollectionStage $fixture abandon '0|f|{}|12|7|0|0'
        Probe-CollectionStage $fixture offer '1|f|{}|12|7|0|0'
        Probe-CollectionStage $fixture hunt "2|f|{$($fixture.Count)}|12|7|$($fixture.Count)|0"
        Probe-CollectionStage $fixture finish "3|f|{$($fixture.Count)}|$($fixture.Exp)|7|0|5"
        Probe-CollectionStage $fixture relog "3|f|{$($fixture.Count)}|$($fixture.Exp)|7|0|5"
    }
}

function Probe-Quests {
    @'
INSERT INTO users (username, password) VALUES ('cn_quest','unused'),('eu_quest','unused'),('quest_recover','unused');
INSERT INTO game_user_roles (user_id,role) SELECT id,'developer' FROM users WHERE username IN ('cn_quest','eu_quest');
INSERT INTO characters (user_id,server_id,charname,race,character_type,scale,current_hp,current_mp,level,max_level,exp,sp,sp_exp,gold,x,y,z,region)
SELECT id,1,'CnQuest','chinese'::race,1907,100,200,0,1,1,12,7,31,12345,588.05,0,299.92,25255 FROM users WHERE username='cn_quest'
UNION ALL
SELECT id,1,'EuQuest','european'::race,14721,100,200,0,1,1,12,7,31,12345,1140.54,83.87,1638.69,26702 FROM users WHERE username='eu_quest'
UNION ALL
SELECT id,1,'QuestRecover','chinese'::race,1907,100,200,0,1,1,12,7,31,12345,613.01,26.47,524.18,24490 FROM users WHERE username='quest_recover';
INSERT INTO character_quests (character_id,quest_id,state,reward_pending)
SELECT id,1128,3,true FROM characters WHERE charname='QuestRecover';
'@ | & psql @opts -U recovery_admin
    if ($LASTEXITCODE -ne 0) { throw 'Quest fixture seed failed' }
    $env:SR_QUEST_ID = '1128'
    if ($Closed) {
        $env:SR_QUEST_HUNT_REGION = '24490'
        try { Probe-QuestStage CnQuest offer 25255 1 12 7 } finally { Remove-Item Env:SR_QUEST_HUNT_REGION }
        $env:SR_QUEST_ID = '1237'
        Probe-QuestStage EuQuest closed 26702 0 12 7
        return
    }
    Prepare-Probe CnQuest 25255 25255
    $env:SR_QUEST_RELEASE = "$run/quest-holder-release"
    $hold = Start-Process "$repo/target/debug/examples/recovery_probe.exe" -ArgumentList "127.0.0.1:$agentPort",'quest-hold' -WindowStyle Hidden -PassThru -RedirectStandardOutput "$run/quest-holder.stdout" -RedirectStandardError "$run/quest-holder.stderr"; $null = $hold.Handle
    try {
        Wait-For { (Get-Content "$run/quest-holder.stdout" -ErrorAction SilentlyContinue) -match 'Holding quest character' } 'quest holder join' 12 | Out-Null
        Prepare-Probe CnQuest 25255 25255
        & "$repo/target/debug/examples/recovery_probe.exe" "127.0.0.1:$agentPort" quest-duplicate
        if ($LASTEXITCODE -ne 0) { throw 'Duplicate join fixture failed' }
        Start-Sleep 2
    } finally {
        New-Item -ItemType File -Path $env:SR_QUEST_RELEASE | Out-Null
        if (!$hold.WaitForExit(15000) -or $hold.ExitCode -ne 0) { throw 'Quest holder did not close cleanly' }
        Remove-Item Env:SR_QUEST_RELEASE
    }
    Wait-For { (Invoke-RestMethod "http://127.0.0.1:$rpcPort/status" -TimeoutSec 5).sessions -eq 0 } 'quest holder logout' 10 | Out-Null
    Wait-For { (& psql @opts -U recovery_fixture -c "SELECT last_logout IS NOT NULL FROM characters WHERE charname='CnQuest'") -eq 't' } 'quest holder save' 10 | Out-Null
    Set-QuestFixtureLocation CnQuest 25255 588.05 0 299.92
    Probe-QuestStage CnQuest offer 25255 1 12 7
    Set-QuestFixtureLocation CnQuest 25254 805.78 15.66 332.99
    Probe-QuestStage CnQuest hunt 25254 2 12 7
    Set-QuestFixtureLocation CnQuest 24490 613.01 26.47 524.18
    Probe-QuestStage CnQuest finish 24490 3 83 10
    Set-QuestFixtureLocation CnQuest 24490 613.01 26.47 524.18
    Probe-QuestStage CnQuest relog 24490 3 83 10
    Probe-QuestStage QuestRecover relog 24490 3 83 10
    Set-QuestFixtureLocation QuestRecover 24490 613.01 26.47 524.18
    Probe-QuestStage QuestRecover relog 24490 3 83 10

    $env:SR_QUEST_ID = '1237'
    Probe-QuestStage EuQuest offer 26702 1 12 7
    Set-QuestFixtureLocation EuQuest 27727 1582.73 2.13 582.91
    Probe-QuestStage EuQuest hunt 27727 2 12 7
    Set-QuestFixtureLocation EuQuest 27983 164.94 163.16 1065.35
    Probe-QuestStage EuQuest finish 27983 3 83 10
    Set-QuestFixtureLocation EuQuest 27983 164.94 163.16 1065.35
    Probe-QuestStage EuQuest relog 27983 3 83 10
}

function Probe-Proximity([string]$scenario) {
    @'
INSERT INTO users (username, password) VALUES ('near_bow','unused'),('near_sword','unused');
INSERT INTO characters (user_id,server_id,charname,race,character_type,scale,current_hp,current_mp,x,y,z,region)
SELECT id,1,'NearBow','chinese'::race,1907,68,100,20,588.05,0,299.92,25255 FROM users WHERE username='near_bow'
UNION ALL
SELECT id,1,'NearSword','european'::race,14721,68,100,20,598.05,0,299.92,25255 FROM users WHERE username='near_sword';
INSERT INTO character_items (character_id,item_obj_id,slot,upgrade_level,amount)
SELECT c.id,i.ref,i.slot,i.plus,i.amount FROM characters c JOIN (VALUES
    ('NearBow',3636,6,3,1),('NearBow',62,7,0,250),('NearSword',10730,6,2,1)
) AS i(name,ref,slot,plus,amount) ON c.charname=i.name;
-- Level 5 may found a party. A guest can have any level.
UPDATE characters SET level=5, max_level=5 WHERE charname='NearBow';
'@ | & psql @opts -U recovery_admin
    if ($LASTEXITCODE -ne 0) { throw 'Proximity fixture seed failed' }
    if ($scenario -eq 'proximity') {
        # A worn hat, then a dress, an attachment, a flag and a hat for women.
        & psql @opts -U recovery_admin -c "INSERT INTO character_items (character_id,item_obj_id,slot,upgrade_level,amount) SELECT c.id,i.ref,i.slot,0,1 FROM characters c, (VALUES (23289,13),(23293,17),(24154,18),(10144,19),(23290,20)) AS i(ref,slot) WHERE c.charname='NearBow'"
        if ($LASTEXITCODE -ne 0) { throw 'Avatar fixture seed failed' }
    }
    # The first ice wall costs 165 MP. The party checks expect about 20 MP afterwards.
    & psql @opts -U recovery_admin -c "INSERT INTO character_skills (character_id,skill_group_id,level) SELECT id,246,1 FROM characters WHERE charname='NearBow'; UPDATE characters SET current_mp=185 WHERE charname='NearBow'"
    if ($LASTEXITCODE -ne 0) { throw 'Skill fixture seed failed' }
    $region = 25255
    if ($PartyLoot) {
        $region = 25254
        @'
UPDATE characters SET region=25254, x=805, y=16, z=333, strength=100 WHERE charname='NearBow';
UPDATE characters SET region=25254, x=815, y=16, z=333 WHERE charname='NearSword';
INSERT INTO game_user_roles (user_id,role) SELECT id,'developer' FROM users WHERE username='near_bow';
'@ | & psql @opts -U recovery_admin
        if ($LASTEXITCODE -ne 0) { throw 'Party loot fixture seed failed' }
    }
    if ($Outfit) {
        @'
UPDATE characters SET level=20,max_level=20 WHERE charname='NearBow';
INSERT INTO user_servers (user_id,server_id,job) SELECT id,1,1 FROM users WHERE username='near_bow'
    ON CONFLICT (user_id,server_id) DO UPDATE SET job=1;
INSERT INTO character_jobs (character_id,server_id,alias) SELECT id,1,'GreyFox' FROM characters WHERE charname='NearBow';
INSERT INTO character_items (character_id,item_obj_id,slot,upgrade_level,amount) SELECT id,2166,17,0,1 FROM characters WHERE charname='NearBow';
'@ | & psql @opts -U recovery_admin
        if ($LASTEXITCODE -ne 0) { throw 'Outfit fixture seed failed' }
    }
    $probe = "$repo/target/debug/examples/recovery_probe.exe"
    Prepare-Probe NearBow $region $region
    $hold = Start-Process $probe -ArgumentList "127.0.0.1:$agentPort","$scenario-hold" -WindowStyle Hidden -PassThru -RedirectStandardOutput "$run/proximity-holder.stdout" -RedirectStandardError "$run/proximity-holder.stderr"; $null = $hold.Handle
    try {
        Wait-For { (Get-Content "$run/proximity-holder.stdout" -ErrorAction SilentlyContinue) -match 'Holding proximity character' } 'first proximity client' 12 | Out-Null
        Prepare-Probe NearSword $region $region
        & $probe "127.0.0.1:$agentPort" "$scenario-join"
        if ($LASTEXITCODE -ne 0) { throw 'Second proximity client failed' }
        if (!$hold.WaitForExit(18000) -or $hold.ExitCode -ne 0) { throw 'First proximity client did not see the second client join and leave' }
        Get-Content "$run/proximity-holder.stdout"
    } finally {
        if (!$hold.HasExited) { Stop-Process -Id $hold.Id }
    }
    Wait-For { (Invoke-RestMethod "http://127.0.0.1:$rpcPort/status" -TimeoutSec 5).sessions -eq 0 } 'both proximity clients disconnect' 10 | Out-Null
}

try {
    cmd /c "initdb -D ""$pg"" -U recovery_admin -A trust --no-locale --encoding=UTF8 > ""$run/pg-init.log"" 2>&1"
    if ($LASTEXITCODE -ne 0) { throw 'initdb failed' }
    $pgArgs = '-D "{0}" -l "{1}" -o "-h 127.0.0.1 -p {2}" -w start' -f $pg,"$run/postgres.log",$dbPort
    $pgLaunch = Start-Process (Get-Command pg_ctl).Source -ArgumentList $pgArgs -WindowStyle Hidden -PassThru
    $null = $pgLaunch.Handle
    if (!$pgLaunch.WaitForExit(20000) -or $pgLaunch.ExitCode -ne 0) { throw 'Scratch PostgreSQL start failed' }
    $actual = & psql @opts -U recovery_admin -c 'SHOW data_directory'
    if ($LASTEXITCODE -ne 0 -or [IO.Path]::GetFullPath($actual) -ne [IO.Path]::GetFullPath($pg)) { throw 'Wrong PostgreSQL data directory' }
    foreach ($migration in Get-ChildItem "$repo/migrations" -File -Filter '*.sql' | Sort-Object Name) {
        & psql @opts -U recovery_admin -1 -f $migration.FullName
        if ($LASTEXITCODE -ne 0) { throw "Migration failed: $($migration.Name)" }
    }
    @'
CREATE ROLE recovery_fixture LOGIN;
GRANT USAGE ON SCHEMA public TO recovery_fixture;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO recovery_fixture;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO recovery_fixture;
REVOKE INSERT, UPDATE, DELETE ON game_user_roles, game_role_command_grants FROM recovery_fixture;
INSERT INTO users (username, password) VALUES
    ('cn_recovery','unused'),('eu_recovery','unused'),('cn_combat','unused'),
    ('cn_designate','unused'),('cn_closed_saved','unused'),('cn_gate_tax','unused'),('cn_scroll','unused');
INSERT INTO game_user_roles (user_id,role) SELECT id,'developer' FROM users WHERE username IN ('cn_combat','cn_designate');
INSERT INTO characters (user_id, server_id, charname, race, character_type, scale, current_hp, current_mp, exp, sp, sp_exp, gold, x, y, z, region)
    SELECT id, 1, 'CnRecovery', 'chinese'::race, 1907, 100, 0, 0, 12, 7, 31, 12345, 300, 1, 300, 25001 FROM users WHERE username='cn_recovery'
    UNION ALL
    SELECT id, 1, 'EuRecovery', 'european'::race, 14721, 100, 0, 0, 12, 7, 31, 12345, 350, 2, 350, 26960 FROM users WHERE username='eu_recovery'
    UNION ALL
    SELECT id, 1, 'CnCombat', 'chinese'::race, 1907, 100, 1, 0, 12, 7, 31, 12345, 805, 16, 333, 25254 FROM users WHERE username='cn_combat'
    UNION ALL
    SELECT id, 1, 'CnDesignate', 'chinese'::race, 1907, 100, 1, 0, 12, 7, 31, 12345, 962, -35, 30, 26521 FROM users WHERE username='cn_designate'
    UNION ALL
    SELECT id, 1, 'CnClosedSaved', 'chinese'::race, 1907, 100, 0, 0, 12, 7, 31, 12345, 962, -35, 30, 26521 FROM users WHERE username='cn_closed_saved'
    UNION ALL
    SELECT id, 1, 'CnGateTax', 'chinese'::race, 1907, 100, 1, 0, 12, 7, 31, 12345, 1254, -6, 1390, 25000 FROM users WHERE username='cn_gate_tax'
    UNION ALL
    SELECT id, 1, 'CnScroll', 'chinese'::race, 1907, 100, 1, 0, 12, 7, 31, 12345, 962, -35, 30, 26521 FROM users WHERE username='cn_scroll';
UPDATE characters SET return_teleport_id=2 WHERE charname IN ('CnClosedSaved','CnScroll');
INSERT INTO character_items (character_id,item_obj_id,upgrade_level,slot,amount)
    SELECT id, 7098, 0, 17, 2 FROM characters;
INSERT INTO character_items (character_id,item_obj_id,upgrade_level,slot,amount)
    SELECT id, 61, 0, 18, 2 FROM characters WHERE charname='CnScroll';
'@ | & psql @opts -U recovery_admin
    if ($LASTEXITCODE -ne 0) { throw 'Fixture seed failed' }
    if ($ReturnItems) {
        @'
UPDATE character_items SET amount=3 WHERE item_obj_id=61 AND slot=18;
INSERT INTO character_items (character_id,item_obj_id,upgrade_level,slot,amount)
    SELECT id, 4, 0, 19, 4 FROM characters WHERE charname='CnScroll'
    UNION ALL SELECT id, 55, 0, 20, 2 FROM characters WHERE charname='CnScroll';
'@ | & psql @opts -U recovery_admin
        if ($LASTEXITCODE -ne 0) { throw 'Return fixture seed failed' }
    }
    if ($Quests -or $QuestItems -or $MonsterSync) {
        # Fists do one damage a hit. New characters carry a starter sword.
        @'
INSERT INTO character_items (character_id,item_obj_id,upgrade_level,slot,amount) SELECT id,3632,0,6,1 FROM characters WHERE race='chinese';
CREATE FUNCTION arm() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS $f$ BEGIN
INSERT INTO character_items (character_id,item_obj_id,upgrade_level,slot,amount) VALUES (NEW.id, CASE WHEN NEW.race='chinese' THEN 3632 ELSE 10730 END,0,6,1); RETURN NULL; END $f$;
CREATE TRIGGER arm AFTER INSERT ON characters FOR EACH ROW EXECUTE FUNCTION arm();
'@ | & psql @opts -U recovery_admin
        if ($LASTEXITCODE -ne 0) { throw 'Weapon seed failed' }
    }
    $roleCheck = & psql @opts -U recovery_fixture -c "SELECT NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolbypassrls AND NOT has_table_privilege(current_user,'game_user_roles','UPDATE') FROM pg_roles WHERE rolname=current_user"
    if ($LASTEXITCODE -ne 0 -or $roleCheck -ne 't') { throw 'Application role is not restricted' }
    Write-Output "PASS restricted scratch PostgreSQL on $dbPort; profile $profile"

    $panel = Start-Process node -ArgumentList @('tools/smc/server.mjs','--profile',('"'+$profile+'"'),'--port',"$smcPort") -WorkingDirectory $repo -WindowStyle Hidden -PassThru -RedirectStandardOutput "$run/panel.stdout" -RedirectStandardError "$run/panel.stderr"
    $link = Wait-For { $line = Get-Content "$run/panel.stdout" -TotalCount 1 -ErrorAction SilentlyContinue; if ($line -like 'http*#*') { $line } } 'SMC listening' 15
    $headers = @{Authorization='Bearer ' + $link.Split('#')[1]}
    Api action POST @{action='start';target='stack'} | Out-Null
    $state = Wait-For {
        $s = (Api status).managed
        if ($s.error) { throw $s.error }
        if (!$s.job -and $s.services.agent.phase -eq 'running' -and $s.services.gateway.phase -eq 'running' -and $s.rpc.healthy) { $s }
    } 'Gateway and Agent'
    $state | ConvertTo-Json -Depth 8 | Set-Content "$run/running-status.json"
    Write-Output "PASS managed isolated Gateway=$gatewayPort and Agent=$agentPort started"
    if ($Quests -or $QuestItems) {
        $counts = $state.rpc.world.quests
        $available = if ($Closed) { 3 } else { 6 }
        if (!$counts -or $counts.normal.definitions -ne 1120 -or $counts.normal.available -lt $available -or
            $counts.daily.definitions -ne 117 -or $counts.daily.available -ne 0 -or
            $counts.event.definitions -ne 11 -or $counts.event.available -ne 0) {
            throw "Unexpected SMC quest categories: $($counts | ConvertTo-Json -Compress)"
        }
        Write-Output "PASS SMC quest categories Normal 1120/$($counts.normal.available), Daily 117/0, Event 11/0"
        if ($QuestItems -and !$Closed) {
            Probe-QuestCollections
        } else {
            if (!$Closed) { Probe-QuestFollowups }
            Probe-Quests
        }
    } elseif ($CityTravel) {
        $first = $routes | Where-Object { $_.source -eq '1' -and $_.target -eq '2' }
        if ($Closed) {
            Probe-City ClosedGate $first travel-denied 100000 1
            $capGate = $routes | Where-Object { $_.source -eq '5' -and $_.target -eq '238' }
            Probe-City CapBlocked $capGate travel-denied 100000 116
        } else {
            $i = 0
            foreach ($route in $routes) {
                $i++
                Probe-City ('GateRoute{0:D3}' -f $i) $route travel 100000 ([int]$route.level)
            }
            $env:SR_TRAVEL_GOLD = "$(100000-[int]$first.fare)"
            Probe GateRoute001 travel-relog $first.target_region $first.source_region
            Probe-City AbortedGate $first travel-abort 100000 1
            Probe-City PoorGate $first travel-denied 4999 1
            Probe-City UnlinkedGate $first travel-denied 100000 1 20
            $levelGate = $routes | Where-Object { $_.source -eq '1' -and $_.target -eq '175' }
            Probe-City LowLevelGate $levelGate travel-denied 100000 1
        }
    } elseif ($Proximity -or $Party -or $Outfit) {
        if ($Attendance) { $env:SR_VERIFY_ATTENDANCE = '1' }
        if ($PartyLoot) { $env:SR_VERIFY_PARTY_LOOT = '1' }
        try { Probe-Proximity $(if ($Party) { 'party' } elseif ($Outfit) { 'outfit' } else { 'proximity' }) }
        finally {
            if ($Attendance) { Remove-Item Env:SR_VERIFY_ATTENDANCE }
            if ($PartyLoot) { Remove-Item Env:SR_VERIFY_PARTY_LOOT }
        }
        if ($Proximity) {
            $clothes = & psql @opts -U recovery_fixture -c "SELECT i.slot||':'||i.item_obj_id FROM character_items i JOIN characters c ON c.id=i.character_id WHERE c.charname='NearBow' AND i.slot>=13 ORDER BY i.slot"
            if (($clothes -join ',') -ne '13:23289,17:24154,20:23290,21:23293,253:10144') { throw "Unexpected stored avatar clothes: $clothes" }
            Write-Output 'PASS avatar clothes are stored once each'
        }
        if ($PartyLoot) {
            $rewards = & psql @opts -U recovery_fixture -c "SELECT c.charname,sum(i.amount) FROM characters c JOIN character_items i ON i.character_id=c.id WHERE c.charname IN ('NearBow','NearSword') AND i.item_obj_id=38989 GROUP BY c.charname ORDER BY c.charname"
            if (($rewards -join ',') -ne 'NearBow|1,NearSword|1') { throw "Party loot persisted unexpected token ownership: $rewards" }
            Write-Output 'PASS one persisted Monk Token per party member from the same picker'
        }
        if ($Attendance) {
            $region = if ($PartyLoot) { 25254 } else { 25255 }
            Probe NearBow attendance-relog $region $region
            $saved = & psql @opts -U recovery_fixture -c "SELECT count(*) FROM account_attendance a JOIN users u ON a.user_id=u.id WHERE u.username='near_bow'"
            if ($saved -ne '1') { throw 'Attendance unique daily row was not persisted' }
            $claims = & psql @opts -U recovery_fixture -c "SELECT count(*) FROM account_item_chest c JOIN users u ON c.user_id=u.id JOIN account_attendance_gifts g ON g.user_id=u.id AND g.item_ref_id=c.item_ref_id AND g.item_code=c.item_code AND g.amount=c.amount WHERE u.username='near_bow' AND g.claimed_at IS NOT NULL AND c.source_type=3"
            if ($claims -ne '1') { throw 'Expected one matching Item Chest delivery' }
        }
    } elseif ($Market) {
        @'
INSERT INTO users (username, password) VALUES ('market_a','unused');
INSERT INTO characters (user_id,server_id,charname,race,character_type,scale,current_hp,current_mp,gold,x,y,z,region)
SELECT id,1,'MarketA','chinese'::race,1907,68,100,20,1000,1750,11,419,25000 FROM users WHERE username='market_a';
INSERT INTO character_items (character_id,item_obj_id,slot,upgrade_level,amount)
SELECT id,4,17,0,18 FROM characters WHERE charname='MarketA';
'@ | & psql @opts -U recovery_admin
        if ($LASTEXITCODE -ne 0) { throw 'Market fixture seed failed' }
        $state = "SELECT c.gold,(SELECT count(*) FROM character_items i WHERE i.character_id=c.id AND i.item_obj_id=4 AND i.amount=18),(SELECT count(*) FROM consignment_listings) FROM characters c WHERE c.charname='MarketA'"
        foreach ($step in @(@('market', '990|0|1'), @('market-relog', '990|1|0'))) {
            Probe MarketA $step[0] 25000 25000
            $saved = & psql @opts -U recovery_fixture -c $state
            if ($saved -ne $step[1]) { throw "Market stored $saved after $($step[0]), expected $($step[1])" }
        }
        Write-Output 'PASS gold, item and listing are stored after both steps'
    } elseif ($Macro) {
        & psql @opts -U recovery_admin -c "INSERT INTO character_skills (character_id,skill_group_id,level) SELECT id,196,9 FROM characters WHERE charname='CnCombat'"
        if ($LASTEXITCODE -ne 0) { throw 'Auto-Skills fixture seed failed' }
        Probe CnCombat macro-save 25254 25254
        $saved = & psql @opts -U recovery_fixture -c "SELECT count(*) FROM character_macro_settings WHERE character_id = (SELECT id FROM characters WHERE charname='CnCombat')"
        if ($saved -ne '3') { throw 'Macro PostgreSQL readback failed' }
        $before = (Api status).managed.services.agent.pid
        Api action POST @{action='stop';target='stack'} | Out-Null
        Wait-For { $s = (Api status).managed; !$s.job -and !$s.services.agent.pid } 'macro Agent stopped' 45 | Out-Null
        Api action POST @{action='start';target='stack'} | Out-Null
        Wait-For {
            $s = (Api status).managed
            if ($s.error) { throw $s.error }
            !$s.job -and $s.services.agent.pid -ne $before -and $s.rpc.healthy
        } 'new macro Agent' 75 | Out-Null
        Probe CnCombat macro-relog 25254 25254
    } elseif ($MonsterSync) {
        Probe CnCombat monster-sync 25254 25254
        & psql @opts -U recovery_admin -c "update characters set region=25255,x=300,y=1,z=300 where charname='CnCombat'"
        if ($LASTEXITCODE -ne 0) { throw 'Monster town fixture position failed' }
        Probe CnCombat monster-town 25255 25255
    } elseif ($ReturnItems) {
        Probe CnScroll scroll-lock 26265 26521
    } elseif ($Closed) {
        Probe CnRecovery closed 25000 25001
        Probe CnDesignate appoint-closed 26265 26521
        Probe CnClosedSaved closed 26265 26521
        Probe CnScroll scroll-closed 26265 26521
    } else {
        Probe CnDesignate appoint 26265 26521
        $bind = & psql @opts -U recovery_fixture -c "SELECT return_teleport_id,region FROM characters WHERE charname='CnDesignate'"
        if ($bind -ne '2|26521') { throw "Designation changed location or failed to persist: $bind" }
        & psql @opts -U recovery_admin -c "update characters set region=25254,x=805,y=16,z=333 where charname='CnDesignate'"
        if ($LASTEXITCODE -ne 0) { throw 'Designation fixture could not relocate into the battlefield' }
        Probe CnDesignate combat 26265 25254
        Probe CnDesignate relog 26265 25254
        Probe CnGateTax appoint-tax 25000 25000
        Probe CnScroll scroll 26265 26521
        Probe CnRecovery abort 25000 25001
        $corpse = & psql @opts -U recovery_fixture -c "SELECT region,current_hp,current_mp FROM characters WHERE charname='CnRecovery'"
        if ($corpse -ne '25001|0|0') { throw "Aborted recovery changed the corpse: $corpse" }
        Write-Output 'PASS aborted reset preserved persisted corpse and vitals'
        Probe CnRecovery recover 25000 25001
        Probe CnRecovery relog 25000 25001
        Probe EuRecovery recover 26959 26960
        Probe EuRecovery relog 26959 26960
        Probe CnCombat combat 25000 25254
        Probe CnCombat relog 25000 25254
    }
    Api action POST @{action='stop';target='stack'} | Out-Null
    Wait-For {
        $s = (Api status).managed
        if ($s.error) { throw $s.error }
        !$s.job -and $s.services.agent.phase -eq 'stopped' -and $s.services.gateway.phase -eq 'stopped'
    } 'graceful shutdown' 45 | Out-Null
    if ($ReturnItems) {
        $saved = & psql @opts -U recovery_fixture -c "SELECT region,x,y,z,sum(amount) FILTER (WHERE slot=18),sum(amount) FILTER (WHERE slot=19),sum(amount) FILTER (WHERE slot=20) FROM characters c JOIN character_items i ON i.character_id=c.id WHERE charname='CnScroll' GROUP BY region,x,y,z"
        if ($saved -ne '26265|957|-80|1508|1|2|2') { throw "Unexpected return position or counts $saved" }
        Write-Output "PASS region, XYZ, scrolls, herbs, pills saved: $saved"
        return
    }
    if ($Quests -or $QuestItems) {
        Write-Output 'PASS quest fixture and graceful shutdown'
        return
    }
    if ($Market) {
        Write-Output 'PASS market fixture and graceful shutdown'
        return
    }
    if ($CityTravel) {
        Write-Output 'PASS city gate fixture and graceful shutdown'
        return
    }
    if ($Proximity) {
        Write-Output 'PASS reciprocal proximity visibility and graceful shutdown'
        return
    }
    if ($Party) {
        Write-Output 'PASS party runtime fixture and graceful shutdown'
        return
    }
    if ($Outfit) {
        Write-Output 'PASS job outfit seen by another player and graceful shutdown'
        return
    }
    if ($Macro) {
        Write-Output 'PASS macro PostgreSQL readback and graceful shutdown'
        return
    }
    $rows = & psql @opts -U recovery_fixture -c "SELECT charname,region,x,y,z,current_hp,current_mp,exp,sp,sp_exp,gold,last_logout IS NOT NULL,return_teleport_id FROM characters ORDER BY charname"
    if ($LASTEXITCODE -ne 0) { throw 'Final readback failed' }
    # Assert-OnlyRest accepted these values at the end of the last session.
    function Saved([string]$name) { [regex]::Escape($lastVitals[$name]) }
    if ($MonsterSync) {
        if (!($rows -match "^CnCombat\|25255\|300\|1\|300\|$(Saved CnCombat)\|\d+\|\d+\|\d+\|12345\|t\|$")) {
            throw "Monster fixture changed the player's persisted position or vitals: $rows"
        }
        $collected = & psql @opts -U recovery_fixture -c "SELECT amount FROM character_items WHERE item_obj_id=38989 AND character_id=(SELECT id FROM characters WHERE charname='CnCombat')"
        if ($collected -ne '1') { throw 'The collected token did not persist' }
        Write-Output 'PASS monster fixture, player position readback and graceful shutdown'
        return
    }
    if (!$Closed -and (!($rows -match "^CnRecovery\|25000\|969\|0\|1369\|$(Saved CnRecovery)\|12\|7\|31\|12345\|t\|$") -or
        !($rows -match "^EuRecovery\|26959\|950\|84\|1070\|$(Saved EuRecovery)\|12\|7\|31\|12345\|t\|$") -or
        !($rows -match "^CnDesignate\|26265\|957\|-80\|1508\|$(Saved CnDesignate)\|12\|7\|31\|12345\|t\|2$") -or
        !($rows -match "^CnGateTax\|25000\|1254\|-6\|1390\|$(Saved CnGateTax)\|12\|7\|31\|12345\|t\|1$") -or
        !($rows -match "^CnScroll\|26265\|957\|-80\|1508\|$(Saved CnScroll)\|12\|7\|31\|12345\|t\|2$"))) {
        throw "Unexpected persisted state $rows"
    }
    if ($Closed -and (!($rows -match '^CnRecovery\|25001\|300\|1\|300\|0\|0\|12\|7\|31\|12345\|t\|$') -or
        !($rows -match "^CnDesignate\|26521\|962\|-35\|30\|$(Saved CnDesignate)\|12\|7\|31\|12345\|t\|$") -or
        !($rows -match '^CnClosedSaved\|26521\|962\|-35\|30\|0\|0\|12\|7\|31\|12345\|t\|2$') -or
        !($rows -match "^CnScroll\|26521\|962\|-35\|30\|$(Saved CnScroll)\|12\|7\|31\|12345\|t\|2$"))) {
        throw "Closed gate changed persisted state $rows"
    }
    $inventory = & psql @opts -U recovery_fixture -c 'SELECT count(*) FROM character_items WHERE item_obj_id=7098 AND amount=2 AND slot=17'
    if ($inventory -ne 7) { throw 'Inventory changed during recovery' }
    $scrolls = & psql @opts -U recovery_fixture -c 'SELECT amount FROM character_items WHERE item_obj_id=61 AND slot=18'
    if ($scrolls -ne $(if ($Closed) { '2' } else { '1' })) { throw "Unexpected persisted Return Scroll count: $scrolls" }
    $rows | Tee-Object "$run/character-readback.txt"
    Write-Output 'PASS PostgreSQL readback, inventory counts, and graceful shutdown'
} finally {
    if ($panel -and !$panel.HasExited) {
        if ($headers) {
            try { Api logs | ConvertTo-Json -Depth 6 | Set-Content "$run/services-log.json" } catch {}
            try {
                $active = (Api status).managed
                if (!$active.job -and ($active.services.agent.pid -or $active.services.gateway.pid)) {
                    Api action POST @{action='stop';target='stack'} | Out-Null
                    Wait-For { $s = (Api status).managed; !$s.services.agent.pid -and !$s.services.gateway.pid } 'fixture child exit' 30 | Out-Null
                }
            } catch { Write-Warning $_.Exception.Message }
        }
        Stop-Process -Id $panel.Id
        $panel.WaitForExit()
    }
    if (Test-Path -LiteralPath "$pg/postmaster.pid") {
        cmd /c "pg_ctl -D ""$pg"" -m fast -w stop > ""$run/pg-stop.log"" 2>&1"
        if ($LASTEXITCODE -ne 0) { throw 'Scratch PostgreSQL stop failed' }
    }
    Write-Output "Evidence: $run"
}
