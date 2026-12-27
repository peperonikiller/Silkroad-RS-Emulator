//! Player HP and MP slots, using the same rule layout as native Auto-Potion.
//! The live client remains authoritative if its own switch is on.
use super::*;
use silkroad_game_base::{Item, MainInventorySlot};
use silkroad_protocol::macro_settings::PotionRule;

#[derive(Deserialize, Debug, Default, Copy, Clone)]
pub(super) struct Slot {
    item: u32,
    percent: u8,
    checked: bool,
}
impl Slot {
    pub fn valid(&self, stop: u32) -> bool {
        self.percent <= 100 && (!self.checked || (self.item > 0 && u32::from(self.percent) > stop))
    }
    pub fn reserved(&self, id: u32) -> bool {
        self.checked && self.item == id
    }
    fn rule(self) -> PotionRule {
        PotionRule {
            item: self.item,
            percent: self.percent,
            checked: self.checked,
        }
    }
}

// Only the 1.696 mall recovery bags join ordinary and leveling potions.
fn silk_bag(code: &str, bar: &str) -> bool {
    let Some(rest) = code
        .strip_prefix("ITEM_PRE_MALL_")
        .or_else(|| code.strip_prefix("ITEM_MALL_"))
    else {
        return false;
    };
    matches!(
        rest.strip_prefix(bar),
        Some("_SUPERSET_2_BAG" | "_SUPERSET_3_BAG" | "_SUPERSET_4_BAG" | "_SUPERSET_5_BAG")
    )
}

// Check both the recovery type and family. Event and quest items can share the type.
pub(super) fn kind(item: &Item) -> Option<&'static str> {
    use silkroad_definitions::TypeId;
    let r = item.reference;
    if !r.common.service || crate::game::quest::is_quest_item(item) {
        return None;
    }
    let code = r.common.id.as_str();
    match r.common.type_id {
        TypeId(3, 3, 1, 1)
            if code.starts_with("ITEM_ETC_HP_POTION_")
                || code.starts_with("ITEM_ETC_LEVEL_HP_POTION_")
                || silk_bag(code, "HP") =>
        {
            Some("hp")
        },
        TypeId(3, 3, 1, 2)
            if code.starts_with("ITEM_ETC_MP_POTION_")
                || code.starts_with("ITEM_ETC_LEVEL_MP_POTION_")
                || silk_bag(code, "MP") =>
        {
            Some("mp")
        },
        _ => None,
    }
}
impl Run {
    pub(in crate::game) fn dose(
        &self,
        offline: bool,
        mac: &MacroSession,
        bag: &PlayerInventory,
        p: &Player,
        hp: &Health,
        mp: &Mana,
        status: &ActiveStatusEffects,
        now: Duration,
    ) -> Option<ItemUseRequest> {
        let plan = self.plan.as_ref()?;
        if self.trip.is_some()
            || !self.connected(now)
            || offline != plan.offline
            || p.character.state != SpawningState::Finished
            || hp.is_dead()
            || status.is_action_blocked()
            || bag.busy()
            || bag.exchange_held
            || bag.market_held
        {
            return None;
        }
        let native = mac.enabled & MACRO_POTION != 0;
        let rules = if plan.hp_potion.checked || plan.mp_potion.checked {
            if native && !offline {
                return None;
            }
            [plan.hp_potion.rule(), plan.mp_potion.rule()]
        } else if offline && plan.offline_potions && native {
            mac.saved[0].as_ref()?.potion_config()?.rules()
        } else {
            return None;
        };
        for (rule, (bar, current, max)) in rules.into_iter().zip([
            ("hp", hp.current_health, hp.max_health),
            ("mp", mp.current_mana, mp.max_mana),
        ]) {
            if !rule.checked
                || rule.percent > 100
                || u64::from(current) * 100 >= u64::from(max) * u64::from(rule.percent)
            {
                continue;
            }
            for (slot, item) in bag.items() {
                if !matches!(slot, MainInventorySlot::Bag(_))
                    || item.reference.common.ref_id != rule.item
                    || kind(item) != Some(bar)
                {
                    continue;
                }
                if crate::game::inventory::ready_item_reuse(
                    &p.timers,
                    item.reference,
                    matches!(p.character.race, silkroad_game_base::Race::European),
                    status.bad_status.bitmask_u32(),
                    now,
                )
                .is_none()
                {
                    break;
                }
                return Some(ItemUseRequest {
                    slot: slot.into(),
                    type_id: item.reference.common.type_id.to_packed_le_bytes(),
                    extra: vec![],
                });
            }
        }
        None
    }
}

#[cfg(test)]
pub(super) fn check_packed_slots(field: Position) {
    use crate::game::stall::tests::{slot, stack};
    use silkroad_game_base::Inventory;
    let mut bag = PlayerInventory::for_test(32);
    let mut inv = Inventory::new(32);
    for (raw, id) in [(17, 61), (18, 5), (19, 12)] {
        inv.set_item(slot(raw), stack(WorldData::items().find_id(id).unwrap(), 2))
            .unwrap();
    }
    for (raw, id, qty) in [(20, 35228, 939), (21, 35240, 603), (22, 5912, 499), (23, 5913, 501)] {
        inv.set_item(slot(raw), stack(WorldData::items().find_id(id).unwrap(), qty))
            .unwrap();
    }
    for (id, bar) in [
        (5912, "hp"),
        (5913, "mp"),
        (35225, "hp"),
        (35226, "hp"),
        (35227, "hp"),
        (35228, "hp"),
        (35237, "mp"),
        (35238, "mp"),
        (35239, "mp"),
        (35240, "mp"),
    ] {
        assert_eq!(kind(&stack(WorldData::items().find_id(id).unwrap(), 1)), Some(bar));
    }
    assert!(!silk_bag("ITEM_EVENT_HP_SUPERSET_5_BAG", "HP"));
    assert!(!silk_bag("ITEM_MALL_HP_SUPERSET_5_BAG", "MP"));
    assert!(!silk_bag("ITEM_PRE_MALL_HP_INC_430_POTION", "HP"));
    bag.apply_quest_inventory(inv);
    let rows = supply::inventory(&bag);
    assert!(rows
        .iter()
        .any(|r| r["id"] == 35228 && r["potion"] == "hp" && r["count"] == 939));
    let mut run = Run::new(field);
    let mut p = Player::for_test("Dose");
    p.character.state = SpawningState::Finished;
    let mut mac = MacroSession::default();
    let now = Duration::from_secs(1);
    let status = ActiveStatusEffects::default();
    let select = |run: &Run, mac: &MacroSession, p: &Player, h, m, offline| {
        let mut hp = Health::new(100);
        hp.current_health = h;
        let mut mp = Mana::with_max(100);
        mp.current_mana = m;
        run.dose(offline, mac, &bag, p, &hp, &mp, &status, now).map(|r| r.slot)
    };
    run.plan = Some(Plan {
        hp_potion: Slot {
            checked: true,
            item: 5,
            percent: 70,
        },
        mp_potion: Slot {
            checked: true,
            item: 12,
            percent: 40,
        },
        ..default()
    });
    assert_eq!(select(&run, &mac, &p, 70, 40, false), None);
    assert_eq!(select(&run, &mac, &p, 69, 39, false), Some(18));
    assert_eq!(select(&run, &mac, &p, 70, 39, false), Some(19));
    for (hp, mp, hp_slot, mp_slot) in [(35228, 35240, 20, 21), (5912, 5913, 22, 23)] {
        run.plan.as_mut().unwrap().hp_potion.item = hp;
        run.plan.as_mut().unwrap().mp_potion.item = mp;
        assert_eq!(select(&run, &mac, &p, 69, 60, false), Some(hp_slot));
        assert_eq!(select(&run, &mac, &p, 95, 39, false), Some(mp_slot));
        run.plan.as_mut().unwrap().offline = true;
        assert_eq!(select(&run, &mac, &p, 69, 39, true), Some(hp_slot));
        run.plan.as_mut().unwrap().offline = false;
    }
    run.plan.as_mut().unwrap().hp_potion.item = 35225;
    assert_eq!(select(&run, &mac, &p, 69, 90, false), None);
    run.plan.as_mut().unwrap().hp_potion.item = 5;
    run.plan.as_mut().unwrap().mp_potion.item = 12;
    mac.enabled = MACRO_POTION;
    assert_eq!(select(&run, &mac, &p, 50, 20, false), None);
    run.plan.as_mut().unwrap().offline = true;
    assert_eq!(select(&run, &mac, &p, 50, 20, true), Some(18));
    run.plan.as_mut().unwrap().hp_potion.item = 12;
    assert_eq!(select(&run, &mac, &p, 50, 90, true), None);
    run.plan.as_mut().unwrap().hp_potion.item = 5;
    let (family, _, _) = crate::game::inventory::ready_item_reuse(
        &p.timers,
        WorldData::items().find_id(5).unwrap(),
        matches!(p.character.race, silkroad_game_base::Race::European),
        0,
        now,
    )
    .unwrap();
    p.timers.items.insert(family, now + Duration::from_secs(2));
    assert_eq!(select(&run, &mac, &p, 50, 90, true), None);
}
