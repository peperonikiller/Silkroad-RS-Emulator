//! Checks that run in the same transaction ahead of `local_guild_command`.
use super::store::lock_guilds;
use silkroad_protocol::guild_extras::{member_limit, CAN_UNION_CHAT, UNION_CHAT_LIMIT};
use silkroad_protocol::local_guild::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;

pub(in crate::chat) const STORAGE_IN_USE: &str = "Guild storage is in use";
pub(in crate::chat) const STORAGE_FILLED: &str = "Empty the guild storage first";
pub(in crate::chat) const ALLIED: &str = "Leave the alliance first";
pub(in crate::chat) const ELECTION: &str = "A new master is being elected";
pub(in crate::chat) const AT_WAR: &str = "Your guild is at war";
pub(in crate::chat) const UNION_CHAT_FULL: &str = "Too many members with union chat";

pub(in crate::chat) const SAME_GUILD: &str = "Character is already in your guild";
pub(in crate::chat) const OTHER_GUILD: &str = "Character is in another guild";
pub(in crate::chat) const INVITED: &str = "Character already has an invitation";
pub(in crate::chat) const NOT_FOUND: &str = "No such member in your guild";
pub(in crate::chat) const MASTER_STAYS: &str = "The guild master cannot be removed";
/// Set outside of the database.
pub(in crate::chat) const NOT_NEAR: &str = "Speak to a nearby Guild Manager";
pub(in crate::chat) const WAIT: &str = "Please wait and try again";

/// `local_guild_command` has one text for several reasons. This finds the one
/// that applies. The command changed nothing and the guilds are still locked.
pub(in crate::chat) async fn explain(
    db: &mut PgConnection,
    actor: i32,
    request: &GuildRequest,
    status: String,
) -> Result<String, sqlx::Error> {
    let vague = match status.as_str() {
        "Character is already a member or invited" | "Invalid member or insufficient rank" => true,
        "Only the last member and master can disband" => {
            let grade: Option<i16> = sqlx::query_scalar("SELECT grade FROM local_guild_member WHERE character_id = $1")
                .bind(actor)
                .fetch_optional(db)
                .await?;
            return Ok(if grade == Some(3) { status } else { "Guild master required".into() });
        },
        _ => false,
    };
    if !vague {
        return Ok(status);
    }
    let target: Option<(i32, i16)> = sqlx::query_as(
        "SELECT m.guild_id, m.grade FROM characters c JOIN local_guild_member m ON m.character_id = c.id
         WHERE c.server_id = (SELECT server_id FROM characters WHERE id = $1) AND c.deletion_end IS NULL
           AND CASE WHEN $3 THEN c.id::text = $2 ELSE lower(c.charname) = lower($2) END",
    )
    .bind(actor)
    .bind(&request.argument)
    .bind(request.op == TRANSFER)
    .fetch_optional(db)
    .await?;
    let own = target.filter(|(guild, _)| *guild == request.guild as i32);
    Ok(match (request.op, target, own) {
        (INVITE, None, _) => INVITED.into(),
        (INVITE, _, own) => if own.is_some() { SAME_GUILD } else { OTHER_GUILD }.into(),
        (_, _, None) => NOT_FOUND.into(),
        (REMOVE, _, Some((_, 3))) => MASTER_STAYS.into(),
        _ => status,
    })
}

/// Whether the change gives the union chat to more members than allowed. A
/// guild that already has more keeps them and can still take the right away.
fn crowds_union_chat(stored: &[(i32, i32)], argument: &str) -> bool {
    let count = |rights: &BTreeMap<i32, i32>| rights.values().filter(|&&mask| mask & CAN_UNION_CHAT != 0).count();
    let mut rights: BTreeMap<i32, i32> = stored.iter().copied().collect();
    let before = count(&rights);
    for change in argument.split(',') {
        let Some((member, mask)) = change.split_once(':') else { continue };
        // The command itself refuses strangers and malformed changes.
        if let (Ok(member), Ok(mask)) = (member.parse(), mask.parse()) {
            rights.entry(member).and_modify(|known| *known = mask);
        }
    }
    let after = count(&rights);
    after > UNION_CHAT_LIMIT && after > before
}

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
    if extras && request.op == PERMISSIONS {
        let stored: Vec<(i32, i32)> =
            sqlx::query_as("SELECT character_id, rights FROM local_guild_member WHERE guild_id = $1")
                .bind(guild)
                .fetch_all(&mut *db)
                .await?;
        return Ok(crowds_union_chat(&stored, &request.argument).then_some(UNION_CHAT_FULL));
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
    fn at_most_twelve_members_get_the_union_chat() {
        // The master and ten others have the right, two do not.
        let mut stored: Vec<(i32, i32)> = (1..=11).map(|id| (id, 4)).chain([(12, 3), (13, 0)]).collect();
        stored[0].1 = 31;
        assert!(!crowds_union_chat(&stored, "12:7"));
        assert!(crowds_union_chat(&stored, "12:7,13:4"));
        assert!(!crowds_union_chat(&stored, "12:7,13:4,2:0"));
        assert!(!crowds_union_chat(&stored, "12:7,99:4,x"), "strangers are left to the command");
        let crowded: Vec<(i32, i32)> = (1..=20).map(|id| (id, 4)).collect();
        assert!(!crowds_union_chat(&crowded, "5:0") && !crowds_union_chat(&crowded, "5:5"));
    }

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
