//! Checks that run in the same transaction ahead of `local_guild_command`.
use super::store::lock_guilds;
use silkroad_protocol::guild_extras::member_limit;
use silkroad_protocol::local_guild::*;
use sqlx::PgConnection;

pub(in crate::chat) const STORAGE_IN_USE: &str = "Guild storage is in use";
pub(in crate::chat) const STORAGE_FILLED: &str = "Empty the guild storage first";
pub(in crate::chat) const ALLIED: &str = "Leave the alliance first";
pub(in crate::chat) const ELECTION: &str = "A new master is being elected";

/// Whether the command would take the storage away from the member using it.
fn touches(op: u8, actor: i32, argument: &str, holder: i32, name: &str) -> bool {
    match op {
        DISBAND => true,
        LEAVE => actor == holder,
        REMOVE | DEMOTE => argument.eq_ignore_ascii_case(name),
        TRANSFER => actor == holder || argument.parse() == Ok(holder),
        PERMISSIONS => argument
            .split(',')
            .filter_map(|change| change.split(':').next()?.parse::<i32>().ok())
            .any(|member| member == holder),
        _ => false,
    }
}

/// The storage checks also apply after the switch was turned off again,
/// because the stored items still exist then.
pub(in crate::chat) async fn refusal(
    db: &mut PgConnection,
    actor: i32,
    request: &GuildRequest,
    extras: bool,
) -> Result<Option<&'static str>, sqlx::Error> {
    lock_guilds(db).await?;
    let guild = request.guild as i32;
    // The vote itself is in memory. This also holds right after a restart.
    if extras && request.op != DECLINE {
        let decided: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM local_guild_election WHERE guild_id = $1 AND winner IS NOT NULL)",
        )
        .bind(guild)
        .fetch_one(&mut *db)
        .await?;
        if decided {
            return Ok(Some(ELECTION));
        }
    }
    if matches!(request.op, INVITE | ACCEPT) {
        if !extras {
            return Ok(None);
        }
        let size: Option<(i16, i64)> = sqlx::query_as(
            "SELECT g.level, (SELECT count(*) FROM local_guild_member m WHERE m.guild_id = g.id)
             FROM local_guild g WHERE g.id = $1",
        )
        .bind(guild)
        .fetch_optional(db)
        .await?;
        let full = size.is_some_and(|(level, members)| members >= i64::from(member_limit(level as u8)));
        return Ok(full.then_some("Guild is full"));
    }
    let holder: Option<(i32, String)> = sqlx::query_as(
        "SELECT c.id, c.charname::text FROM local_guild_storage s
         JOIN local_guild_member m ON m.guild_id = s.guild_id AND m.character_id = s.holder
         JOIN characters c ON c.id = s.holder
         WHERE s.guild_id = $1 AND s.held_until > now()",
    )
    .bind(guild)
    .fetch_optional(&mut *db)
    .await?;
    if holder.is_some_and(|(id, name)| touches(request.op, actor, &request.argument, id, &name)) {
        return Ok(Some(STORAGE_IN_USE));
    }
    if request.op != DISBAND {
        return Ok(None);
    }
    let (filled, allied): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM local_guild_storage WHERE guild_id = $1 AND gold > 0)
             OR EXISTS (SELECT 1 FROM local_guild_storage_items WHERE guild_id = $1),
           EXISTS (SELECT 1 FROM local_alliance_guild p WHERE p.guild_id = $1 AND EXISTS (
             SELECT 1 FROM local_alliance_guild o WHERE o.alliance_id = p.alliance_id AND o.guild_id <> $1))",
    )
    .bind(guild)
    .fetch_one(db)
    .await?;
    Ok(match (filled, allied) {
        (true, _) => Some(STORAGE_FILLED),
        (_, true) => Some(ALLIED),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_using_the_storage_keeps_rank_and_rights() {
        let blocked = |op, actor, argument| touches(op, actor, argument, 5, "Bo");
        assert!(blocked(LEAVE, 5, "") && !blocked(LEAVE, 6, ""));
        assert!(blocked(REMOVE, 1, "bO") && !blocked(REMOVE, 1, "Bob"));
        assert!(blocked(DEMOTE, 1, "Bo") && !blocked(PROMOTE, 1, "Bo"));
        assert!(blocked(TRANSFER, 5, "7") && blocked(TRANSFER, 7, "5") && !blocked(TRANSFER, 1, "15"));
        assert!(blocked(PERMISSIONS, 1, "4:1,5:3") && !blocked(PERMISSIONS, 1, "4:5,15:3"));
        assert!(!blocked(PERMISSIONS, 1, "") && blocked(DISBAND, 1, ""));
    }
}
