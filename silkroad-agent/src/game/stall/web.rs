//! Build a detached stall draft from exact, session-scoped bag snapshots.
use super::*;
use crate::game::exchange::OfferedItem;
use serde::Deserialize;
use serde_json::{json, Value};
use silkroad_game_base::{Inventory, ItemTypeData, MainInventorySlot};

#[derive(Default)]
pub(crate) struct Catalog(HashMap<u8, (OfferedItem, String)>);
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Request {
    pub title: String,
    pub offline: bool,
    pub goods: Vec<Line>,
}
#[derive(Deserialize)]
pub(crate) struct Line {
    pub slot: u8,
    pub token: String,
    pub amount: u16,
    pub price: u64,
}
#[derive(Component)]
pub(crate) struct Order {
    pub title: String,
    pub offline: bool,
    pub goods: Vec<(OfferedItem, u16, u64)>,
}
#[derive(Component)]
pub(crate) struct Detached;
#[derive(Component)]
pub(crate) struct Close;
pub(crate) fn retire(
    mut exits: MessageWriter<crate::event::ClientDisconnectedEvent>,
    q: Query<(Entity, Option<&crate::game::macro_settings::hunt::Run>), With<Detached>>,
    stalls: Res<Stalls>,
    time: Res<Time>,
) {
    for (e, run) in &q {
        if !stalls.owners.get(&e).is_some_and(|s| {
            s.selling_to.is_some()
                || run.is_some_and(|r| r.connected(time.elapsed())) && s.is_open() && s.listed().next().is_some()
        }) {
            exits.write(crate::event::ClientDisconnectedEvent(e));
        }
    }
}
#[derive(Component)]
pub(crate) struct ResultText(pub &'static str);

impl Catalog {
    pub fn rows(&mut self, bag: &Inventory) -> Vec<Value> {
        let mut fresh = HashMap::new();
        let mut rows = vec![];
        for (slot, item) in bag.items() {
            let MainInventorySlot::Bag(_) = slot else { continue };
            let raw = u8::from(slot);
            let Ok(offered) = OfferedItem::from_bag(bag, raw) else {
                continue;
            };
            let token = self
                .0
                .remove(&raw)
                .filter(|a| a.0 == offered)
                .map(|a| a.1)
                .unwrap_or_else(|| format!("{:032x}", rand::random::<u128>()));
            let plus = match item.type_data {
                ItemTypeData::Equipment { upgrade_level, .. } => upgrade_level,
                _ => 0,
            };
            rows.push(json!({"slot":raw,"token":token,"count":item.stack_size(),"plus":plus,"id":offered.reference,"code":item.reference.common.id}));
            fresh.insert(raw, (offered, token));
        }
        self.0 = fresh;
        rows
    }
    pub fn order(&self, r: Request) -> Option<Order> {
        if !(1..=STALL_SLOTS).contains(&r.goods.len()) {
            return None;
        }
        let mut goods = vec![];
        for line in r.goods {
            let (item, token) = self.0.get(&line.slot)?;
            if *token != line.token {
                return None;
            }
            goods.push((*item, line.amount, line.price));
        }
        Some(Order {
            title: r.title,
            offline: r.offline,
            goods,
        })
    }
}
impl Stalls {
    pub(crate) fn web_status(&self, e: Entity) -> Option<Value> {
        let stall = self.owners.get(&e)?;
        Some(
            json!({"title":stall.title,"open":stall.is_open(),"visitors":stall.visitors.len(),
            "listings":stall.listed().map(|(_,g)|json!({"slot":g.offered.raw(),"id":g.offered.reference,"amount":g.amount,"price":g.price})).collect::<Vec<_>>() }),
        )
    }
}
impl Order {
    pub(super) fn draft(&self, bag: &Inventory, now: Duration, spot: crate::comp::pos::Position) -> Result<Stall, u16> {
        let mut draft = Stall::new(0, String::new(), String::new(), spot);
        for (i, (expected, amount, price)) in self.goods.iter().enumerate() {
            let raw = expected.raw();
            if OfferedItem::from_bag(bag, raw).ok() != Some(*expected) {
                return Err(error::ITEM_LOCKED);
            }
            draft.add(bag, i as u8, raw, *amount, *price)?;
        }
        draft.set_open(true, now)?;
        Ok(draft)
    }
}
