use super::*;
use crate::management::admin::catalogue::label;
use silkroad_data::skilldata::{RefSkillData, SkillParam, SkillType};
pub(super) fn category(s: &RefSkillData) -> &'static str {
    if matches!(s.type_, SkillType::Passive) {
        return "Passive";
    }
    if s.id.starts_with("SKILL_TRADE_") {
        return "Job";
    }
    if matches!(s.type_, SkillType::Imbue) && s.params.iter().any(|v| matches!(v, SkillParam::Attack { .. })) {
        return "Imbue";
    }
    if s.params.iter().any(|v| matches!(v, SkillParam::IncreaseSpeed(_))) || s.id.contains("_GYEONGGONG_") {
        return "Speed";
    }
    if crate::game::status::is_buff_or_imbue_skill(s) {
        return if s.target.intersects(
            silkroad_data::skilldata::TargetOption::SELF
                | silkroad_data::skilldata::TargetOption::ALLY
                | silkroad_data::skilldata::TargetOption::PARTY,
        ) || !s.requires_target
            || matches!(s.type_, SkillType::Imbue)
        {
            "Buff"
        } else {
            "Support"
        };
    }
    "Attack"
}

pub(super) fn learned(book: &SkillBook) -> Vec<(u32, &'static str, &'static str, u8, u32, u32)> {
    static INDEX: std::sync::OnceLock<HashMap<(u32, u8), u32>> = std::sync::OnceLock::new();
    let mut rows = Vec::new();
    for key in book.entries() {
        let index = INDEX.get_or_init(|| {
            WorldData::skills()
                .iter()
                .filter(|s| !crate::agent::chain::is_follow_up(s.ref_id))
                .map(|s| ((s.group, s.level), s.ref_id))
                .collect()
        });
        if let Some(s) = index.get(&key).and_then(|&id| WorldData::skills().find_id(id)) {
            rows.push((
                s.ref_id,
                label(&s.id),
                category(s),
                s.level,
                s.consumed_mp,
                s.timings.cooldown,
            ));
        }
    }
    rows.sort_unstable();
    rows
}

pub(super) fn drugs(bag: &PlayerInventory) -> Vec<(u32, u8, u16)> {
    use silkroad_definitions::type_id::{ObjectConsumable, ObjectConsumableItemMall, ObjectItem, ObjectType};
    bag.items()
        .filter_map(|(slot, item)| {
            let r = item.reference;
            if !matches!(slot, silkroad_game_base::MainInventorySlot::Bag(_))
                || !matches!(
                    ObjectType::from_type_id(&r.common.type_id),
                    Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::ItemMall(
                        ObjectConsumableItemMall::Buff
                    ))))
                )
            {
                return None;
            }
            let skill = WorldData::skills().find_code(r.linked_skill.as_deref()?)?;
            matches!(
                skill.params.as_slice(),
                [
                    SkillParam::ItemBuff,
                    SkillParam::Duration(_),
                    SkillParam::IncreaseSpeed(_)
                ]
            )
            .then_some((r.common.ref_id, slot.into(), item.stack_size()))
        })
        .collect()
}
pub(super) fn xy(at: &Position) -> [f32; 2] {
    let local = at.position().to_local();
    if local.0.is_dungeon() {
        return [local.1.x / 10., local.1.z / 10.];
    }
    let p = at.position().0;
    [p.x / 10. - 135. * 192., p.z / 10. - 92. * 192.]
}
pub(super) fn next_attack(ids: &[u32], cursor: &mut usize, ready: impl Fn(u32) -> bool) -> Option<u32> {
    for _ in 0..ids.len() {
        let id = ids[*cursor % ids.len()];
        *cursor = cursor.wrapping_add(1);
        if ready(id) {
            return Some(id);
        }
    }
    None
}
#[test]
fn rotation_advances_on_same_target_and_skips_unavailable_ranks() {
    let mut cursor = 0;
    let mut next = || next_attack(&[1, 2, 3], &mut cursor, |id| id != 2);
    assert_eq!([next(), next(), next()], [Some(1), Some(3), Some(1)]);
}

// Event and token prefixes can occur on ordinary templates. Match every
// applicable exclusion, with elixirs kept distinct from other materials.
pub(super) fn excluded(k: &str, t: &silkroad_definitions::TypeId, id: &str, gold: bool) -> bool {
    use silkroad_definitions::TypeId;
    let elixir = matches!(t, TypeId(3, 3, 10, 1 | 4 | 5 | 6 | 9 | 10)) || id.contains("_ELIXIR_");
    match k {
        "gold" => gold || matches!(t, TypeId(3, 3, 5, 0)) || id == "ITEM_ETC_GOLD",
        "tokens" => !gold && (matches!(t, TypeId(3, 3, 5, 1)) || id.split('_').any(|s| s == "TOKEN")),
        "ammo" => matches!(t, TypeId(3, 3, 4, _)),
        "equipment" => matches!(t, TypeId(3, 1 | 4 | 5, _, _)),
        "elixirs" => elixir,
        "alchemy" => {
            !elixir && (matches!(t, TypeId(3, 3, 10 | 11, _)) || id.contains("_ARCHEMY_") || id.contains("_ALCHEMY_"))
        },
        "event" => matches!(t, TypeId(3, 3, 12, _)) || id.split('_').any(|s| s == "EVENT"),
        _ => false,
    }
}
#[test]
fn loot_exclusions_are_independent() {
    use silkroad_definitions::TypeId;
    let cases = [
        ("alchemy", TypeId(3, 3, 10, 2)),
        ("elixirs", TypeId(3, 3, 10, 1)),
        ("gold", TypeId(3, 3, 5, 0)),
        ("tokens", TypeId(3, 3, 5, 1)),
        ("equipment", TypeId(3, 1, 6, 1)),
        ("ammo", TypeId(3, 3, 4, 1)),
        ("event", TypeId(3, 3, 12, 4)),
    ];
    for (k, _) in &cases {
        for (name, t) in &cases {
            assert_eq!(excluded(k, t, "ITEM_ETC_TEST", false), k == name)
        }
    }
    for k in ["tokens", "event"] {
        assert!(excluded(k, &TypeId(3, 3, 9, 0), "ITEM_ETC_EVENT_TOKEN", false))
    }
}
