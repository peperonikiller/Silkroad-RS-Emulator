-- Character names are unique per server, ignoring case. This includes characters
-- whose deletion time has passed: they stay in the table and the name check has
-- always counted them.
-- Existing duplicates are never renamed or removed here. The operator has to decide.
DO $$
DECLARE
    duplicates bigint;
BEGIN
    SELECT COUNT(*) INTO duplicates FROM (
        SELECT 1 FROM characters GROUP BY server_id, lower(charname) HAVING COUNT(*) > 1
    ) AS names;
    IF duplicates > 0 THEN
        RAISE EXCEPTION USING
            ERRCODE = 'unique_violation',
            MESSAGE = format(
                '%s character name(s) are used more than once on the same server. Nothing was changed. '
                'List them with: SELECT server_id, lower(charname) AS name, '
                'array_agg(id ORDER BY id) AS character_ids, array_agg(deletion_end ORDER BY id) AS deletion_ends '
                'FROM characters GROUP BY server_id, lower(charname) HAVING COUNT(*) > 1; '
                'Rename the extra characters, then run the migrations again.',
                duplicates);
    END IF;
END
$$;

CREATE UNIQUE INDEX characters_server_id_lower_charname_uindex ON characters (server_id, lower(charname));
