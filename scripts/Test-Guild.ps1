# Execute the migration and the agent's roster query in a temporary schema.
$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot/.."
try {
    $source = Get-Content silkroad-agent/src/chat/guild.rs -Raw
    $query = [regex]::Match($source, '"(SELECT p\.id,[^"]+)"').Groups[1].Value
    if (!$query.Contains('ANY($1)')) { throw 'Check the agent roster query' }
    $query = $query.Replace('ANY($1)', 'ANY(ARRAY[1,2,3,4,5,6])')
    $view = "CREATE TEMP VIEW test_roster(actor,id,name,grade,inviter,member,rank,level,character_id,model,region,rights) AS $query;"
    # Exercise the exact debit statement used after a successful command, inside pg_temp only.
    $debit = [regex]::Match($source, '"(UPDATE characters SET gold=[^"]+ RETURNING id)"').Groups[1].Value
    if (!$debit) { throw 'Check the agent gold query' }
    $sql = @(
        Get-Content scripts/guild-test-start.sql -Raw
        Get-Content migrations/20261219000001_local_guild.sql -Raw
        Get-Content migrations/20261219000002_guild_rights.sql -Raw
        $view
        "CREATE FUNCTION pg_temp.debit(bigint,integer) RETURNS integer LANGUAGE SQL AS '$debit';"
        Get-Content scripts/guild-test-end.sql -Raw
    )
    $sql | docker exec -i silkyroad-pg16 psql -U skrillax -v ON_ERROR_STOP=1
    if ($LASTEXITCODE) { throw 'Guild database checks failed' }
    # Real commits across separate database sessions, isolated from public tables.
    $schema = 'test_guild_' + [guid]::NewGuid().ToString('N')
    function Invoke-GuildSql([string]$statement) {
        "SET search_path TO $schema; $statement" | docker exec -i silkyroad-pg16 psql -X -U skrillax -1 -v ON_ERROR_STOP=1
        if ($LASTEXITCODE) { throw 'Guild reconnect test failed' }
    }
    $fixture = $sql[0].Replace('BEGIN;', '').Replace('SET LOCAL search_path TO pg_temp;', '').Replace('CREATE TEMP TABLE','CREATE TABLE')
    $setup = @(
        "CREATE SCHEMA $schema;"
        $fixture
        $sql[1]
        $sql[2]
        $view.Replace('TEMP VIEW','VIEW')
        @'
DO $$
BEGIN
 ASSERT local_guild_command(1,1,0,'Reconnect')='Guild created';
 ASSERT local_guild_command(1,2,1,'Bob')='Invitation sent';
 ASSERT local_guild_command(2,3,1,'')='Invitation accepted';
 ASSERT local_guild_command(1,2,1,'Carl')='Invitation sent';
 ASSERT local_guild_command(3,3,1,'')='Invitation accepted';
 ASSERT local_guild_command(1,11,1,'2:2,3:17')='Permissions updated';
END $$;
'@
    )
    Invoke-GuildSql ($setup -join [Environment]::NewLine)
    try {
        Invoke-GuildSql @'
DO $$
BEGIN
 ASSERT (SELECT rights=2 AND grade=2 FROM test_roster WHERE actor=2 AND character_id=2);
 ASSERT local_guild_command(2,2,1,'Dave')='Invite permission required';
 ASSERT local_guild_command(1,9,1,'2')='Leadership transferred';
END $$;
'@
        Invoke-GuildSql @'
DO $$
BEGIN
 ASSERT (SELECT count(*)=3 FROM test_roster WHERE rank=3 AND rights=31 AND character_id=2);
 ASSERT (SELECT count(*)=3 FROM test_roster WHERE rank=1 AND rights=0 AND character_id=1);
 ASSERT (SELECT count(*)=3 FROM test_roster WHERE rank=2 AND rights=17 AND character_id=3);
 ASSERT local_guild_command(1,11,1,'3:0')='Guild master required';
 ASSERT local_guild_command(2,11,1,'3:0')='Permissions updated';
END $$;
'@
    } finally {
        Invoke-GuildSql "DROP SCHEMA $schema CASCADE;"
    }
} finally { Pop-Location }
