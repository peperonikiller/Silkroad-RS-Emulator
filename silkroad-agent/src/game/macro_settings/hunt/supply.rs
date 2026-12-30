//! Opt-in online resupply. All purchases, repairs and consumables go through
//! the normal game handlers. Advance only after observing their result.
use super::*;
use crate::agent::goal::AgentGoal;
use crate::comp::{
    npc::{NpcMenu, NPC},
    player::PendingReturnScroll,
};
use crate::ext::Navmesh;
use cgmath::Vector2;
use silkroad_game_base::{GlobalLocation, MainInventorySlot};
use silkroad_protocol::inventory::{InventoryOperation, InventoryOperationRequest, ItemRepairRequest, ReverseTarget};

#[derive(Default, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Config {
    pub enabled: bool,
    hp: u32,
    mp: u32,
    pill: u32,
    hp_qty: u16,
    mp_qty: u16,
    pill_qty: u16,
    returns: u16,
    arrows: u16,
    horses: u16,
    route: String,
}
const SCROLL: u32 = 61;
const ARROW: u32 = 62;
const HORSE: u32 = 2137;
// Explicit 1.696 travel supplies in consumption order. Quest and special-destination
// scrolls can have the same type. Prefer event stock before purchased scrolls.
const REVERSE: &[u32] = &[24423, 33763, 41178, 41612, 3795, 42963, 35208];
// One-second high-speed, five- and fifteen-second accelerated, then ordinary
// thirty-second returns. The packed test checks cast times and destinations.
const TOWN: &[u32] = &[24422, 41611, 3769, 35207, 24640, 2199, 2198, 19226, 39008, SCROLL];

fn scroll_kind(id: u32) -> Option<&'static str> {
    match id {
        SCROLL | 19226 | 39008 => Some("town"),
        _ if TOWN.contains(&id) => Some("fast"),
        _ if REVERSE.contains(&id) => Some("reverse"),
        _ => None,
    }
}
impl Config {
    pub fn valid(&self) -> bool {
        !self.enabled
            || (matches!(self.hp, 5..=8)
                && matches!(self.mp, 12..=15)
                && matches!(self.pill, 40652..=40654)
                && self.hp_qty <= 2000
                && self.mp_qty <= 2000
                && self.pill_qty <= 1000
                && self.returns <= 100
                && self.horses <= 10
                && self.arrows <= 10000
                && matches!(self.route.as_str(), "walk" | "horse" | "reverse")
                && (self.route != "horse" || self.horses > 0)
                && self.goals()[..4].iter().any(|p| p.1 > 0))
    }
    fn needed(&self, bag: &PlayerInventory) -> Option<(u32, u32)> {
        self.goals().into_iter().find_map(|(id, want)| {
            // A zero shopping target still leaves one way back to town.
            let want = if id == SCROLL && want == 0 && consume(bag, TOWN).is_none() {
                1
            } else {
                want
            };
            let need = u32::from(want).saturating_sub(count(bag, id));
            (need > 0).then_some((id, need))
        })
    }
    fn goals(&self) -> [(u32, u16); 6] {
        [
            (self.hp, self.hp_qty),
            (self.mp, self.mp_qty),
            (self.pill, self.pill_qty),
            (ARROW, self.arrows),
            (SCROLL, self.returns),
            (HORSE, if self.route == "horse" { self.horses } else { 0 }),
        ]
    }
    pub fn low(&self, bag: &PlayerInventory) -> bool {
        self.enabled
            && self.goals()[..4]
                .iter()
                .any(|&(id, want)| want > 0 && count(bag, id) <= u32::from(want) / 10)
    }
}
// A rule follows a reference ID across bag slots. Re-evaluate the actual stack
// before checkout. The normal manual sale policy is intentionally broader.
fn eligible(item: &silkroad_game_base::Item) -> Result<u64, &'static str> {
    use silkroad_data::itemdata::RefItemRarity;
    use silkroad_definitions::TypeId;
    let r = item.reference;
    let id = r.common.ref_id;
    if id == HORSE || scroll_kind(id).is_some() {
        return Err("Travel supply");
    }
    if !r.public_drop
        || !r.can_trade
        || !r.allows_ground_loot()
        || !matches!(r.common.type_id, TypeId(3, 1 | 3, _, _))
        || r.common.id.split('_').any(|k| {
            matches!(
                k,
                "PRE" | "MALL" | "CASH" | "COS" | "AVATAR" | "EVENT" | "QUEST" | "GACHA"
            )
        })
        || drive::excluded("event", &r.common.type_id, &r.common.id, false)
        || drive::excluded("tokens", &r.common.type_id, &r.common.id, false)
    {
        return Err("Protected item");
    }
    if !matches!(r.rarity, RefItemRarity::General)
        || item.magic != [0; 11]
        || item.advanced != 0
        || item.sockets != [-1; 3]
        || item.type_data.upgrade_level().unwrap_or_default() != 0
    {
        return Err("Rare or enhanced");
    }
    crate::game::inventory::merchant::sale_price(item)
        .ok()
        .filter(|price| *price > 0)
        .ok_or("No resale value")
}
pub(super) fn inventory(bag: &PlayerInventory) -> Vec<serde_json::Value> {
    bag.items()
        .filter(|(slot, _)| matches!(slot, MainInventorySlot::Bag(_)))
        .map(|(slot, item)| {
            let quote = eligible(item);
            json!({"slot":u8::from(slot),"id":item.reference.common.ref_id,"code":item.reference.common.id,
            "plus":item.type_data.upgrade_level().unwrap_or_default(),"count":item.stack_size(),
            "scroll":scroll_kind(item.reference.common.ref_id),
            "potion":protection::kind(item),"unit":quote.ok(),"reason":quote.err()})
        })
        .collect()
}
#[derive(Clone, Copy)]
struct AutoSale {
    seq: i64,
    slot: u8,
    id: u32,
    amount: u16,
    npc: u32,
}
impl AutoSale {
    fn next(plan: &Plan, bag: &PlayerInventory, seq: i64) -> Option<Self> {
        if !plan.supply.enabled || plan.sell_ids.is_empty() {
            return None;
        }
        bag.items().find_map(|(slot, item)| {
            let id = item.reference.common.ref_id;
            if !matches!(slot, MainInventorySlot::Bag(_))
                || !plan.sell_ids.contains(&id)
                || id == plan.speed_drug
                || plan.hp_potion.reserved(id)
                || plan.mp_potion.reserved(id)
                || plan.supply.goals().iter().any(|&(k, n)| k == id && n > 0)
                || eligible(item).is_err()
            {
                return None;
            }
            Some(Self {
                seq,
                slot: slot.into(),
                id,
                amount: item.stack_size(),
                npc: 0,
            })
        })
    }
    pub(in crate::game) fn request(&self, run: &Run) -> Option<InventoryOperation> {
        let plan = run.plan.as_ref()?;
        if run.seq != self.seq
            || !plan.supply.enabled
            || !plan.sell_ids.contains(&self.id)
            || !matches!(run.trip.as_ref()?.stage, Stage::VerifySale(id,_) if id==self.id)
        {
            return None;
        }
        Some(InventoryOperation {
            data: InventoryOperationRequest::SellItem {
                slot: self.slot,
                amount: self.amount,
                npc_unique_id: self.npc,
            },
        })
    }
    pub(in crate::game) fn valid(&self, bag: &PlayerInventory) -> bool {
        bag.items().any(|(slot, item)| {
            matches!(slot, MainInventorySlot::Bag(_))
                && u8::from(slot) == self.slot
                && item.reference.common.ref_id == self.id
                && item.stack_size() == self.amount
                && eligible(item).is_ok()
        })
    }
}

// Server-only one-shot order. Never open a client dialog on the player's behalf.
#[derive(Component)]
pub(in crate::game) struct Visit {
    pub npc: u32,
    pub model: u32,
    seq: i64,
    sale: Option<AutoSale>,
}
pub(in crate::game) enum Order {
    Trade(InventoryOperationRequest),
    Repair(ItemRepairRequest),
}
impl Visit {
    pub(in crate::game) fn order(&self, run: &Run, bag: &PlayerInventory) -> Option<Order> {
        let plan = run.plan.as_ref()?;
        if self.seq != run.seq || !plan.supply.enabled || plan.offline || bag.busy() {
            return None;
        }
        match run.trip.as_ref()?.stage {
            Stage::VerifySale(_, _) => {
                let sale = self.sale?;
                if !sale.valid(bag) || sale.npc != self.npc {
                    return None;
                }
                Some(Order::Trade(sale.request(run)?.data))
            },
            Stage::VerifyBuy(id, before) if before == count(bag, id) => {
                let (item, need) = plan.supply.needed(bag)?;
                if item != id {
                    return None;
                }
                let buy = offer(self.model, item, need)?;
                Some(Order::Trade(InventoryOperationRequest::BuyItem {
                    tab: buy.tab,
                    slot: buy.slot,
                    amount: buy.amount,
                    npc_unique_id: self.npc,
                }))
            },
            Stage::VerifyRepair => Some(Order::Repair(ItemRepairRequest {
                npc_unique_id: self.npc,
                repair_type: 0x82,
                slot: None,
            })),
            _ => None,
        }
    }
}
fn count(bag: &PlayerInventory, id: u32) -> u32 {
    bag.items()
        .filter(|(slot, i)| matches!(slot, MainInventorySlot::Bag(_)) && i.reference.common.ref_id == id)
        .map(|(_, i)| u32::from(i.stack_size()))
        .sum()
}
fn town_scrolls(bag: &PlayerInventory) -> u32 {
    TOWN.iter().map(|id| count(bag, *id)).sum()
}
pub(crate) fn has_return(bag: &PlayerInventory) -> bool {
    consume(bag, TOWN).is_some()
}
fn consume(bag: &PlayerInventory, ids: &[u32]) -> Option<ItemUseRequest> {
    let (slot, item) = ids.iter().find_map(|&id| {
        bag.items().find(|(slot, item)| {
            matches!(slot, MainInventorySlot::Bag(_))
                && item.reference.common.ref_id == id
                && item.reference.common.service
                && item.stack_size() > 0
        })
    })?;
    let slot = u8::from(slot);
    Some(ItemUseRequest {
        slot,
        type_id: item.reference.common.type_id.to_packed_le_bytes(),
        extra: if REVERSE.contains(&item.reference.common.ref_id) {
            ReverseTarget::Recall.encode(slot)
        } else {
            vec![]
        },
    })
}
#[derive(Debug, Clone, Copy)]
enum Stage {
    Return,
    WaitTown(u32),
    Approach,
    Shop,
    VerifySale(u32, u32),
    VerifyBuy(u32, u32),
    VerifyRepair,
    Depart,
    WaitReverse,
    Mount,
    Back,
    Dismount,
}
pub(super) struct Trip {
    stage: Stage,
    next: Duration,
    deadline: Duration,
    repaired: bool,
    last: Position,
    moved: Duration,
    vehicle: Option<u32>,
    route: route::Route,
    path: Vec<travel::Step>,
    search: Option<Box<travel::Search>>,
    pending_gate: Option<(Position,Position)>,
    checked_town: bool,
    entrance: Option<travel::Portal>,
    selected: Option<Entity>,
}
impl Trip {
    pub fn new(now: Duration, at: Position) -> Self {
        Self {
            stage: Stage::Return,
            next: now + Duration::from_secs(1),
            deadline: now + Duration::from_secs(600),
            repaired: false,
            last: at,
            moved: now,
            vehicle: None,
            route: route::Route::default(),
            path: vec![], search: None, pending_gate: None,
            checked_town:false, entrance:None, selected:None,
        }
    }
    pub fn loading(&self) -> bool {
        self.pending_gate.is_some() || matches!(self.stage, Stage::WaitTown(_) | Stage::WaitReverse)
    }
    fn go(&mut self, stage: Stage, now: Duration) {
        self.stage = stage;
        self.route = route::Route::default();
        self.moved = now;
    }
}
type Npcs<'w, 's> = Query<'w, 's, (Entity, &'static GameEntity, &'static Position, &'static NPC)>;
#[derive(Clone, Copy)]
struct Purchase {
    item: u32,
    tab: u8,
    slot: u8,
    amount: u16,
}
fn offer(npc: u32, id: u32, need: u32) -> Option<Purchase> {
    let limit = WorldData::items().find_id(id)?.max_stack_size.max(1);
    WorldData::shop_goods(npc)
        .filter(|(_, _, o)| {
            o.item_id == id && o.tokens.is_empty() && o.honor_points == 0 && o.guild_points == 0 && o.units > 0
        })
        .filter_map(|(tab, slot, o)| {
            let amount = need.min(u32::from(limit)) as u16 / o.units;
            (amount > 0).then_some(Purchase {
                item: id,
                tab,
                slot,
                amount,
            })
        })
        .min_by_key(|p| (p.tab, p.slot))
}
/// Minimap metres use a south-west origin at outdoor tile (135, 92).
/// Only the server resolves ground height. No position is teleported.
pub(super) fn select_training(
    run: &mut Run,
    from: Position,
    nav: Option<&Navmesh>,
    now: Duration,
) -> Result<(), &'static str> {
    let Some(plan) = &run.plan else { return Ok(()) };
    if plan.destination.as_deref()==Some("dungeon") {
        let nav=nav.ok_or("Dungeon navigation unavailable")?;
        let center=travel::resolve(nav,from,plan)?;
        let local=dungeon::same_map(&from,&center);
        if plan.offline {
            if center.location().region().id()==0x801a || from.copy_number()!=0 {return Err("Enter private instances online")}
            run.center=center;
            run.trip=Some(Trip::new(now,from));
            run.state="Preparing return scroll";
            return Ok(())
        }
        if !local || from.distance_to(&center)>(plan.radius as f32*10.).powi(2) || !nav.clear_segment(&from,&center,|_|true) {
            let mut trip=Trip::new(now,from);
            trip.deadline=now+Duration::from_secs(3600);
            if is_town(from.location().region()) && plan.supply.enabled {
                trip.go(Stage::Shop,now);
            } else {trip.go(Stage::Approach,now)}
            run.trip=Some(trip);
            run.state="Planning dungeon route";
        }
        run.center=center;
        return Ok(())
    }
    if plan.offline && (plan.training.is_none() || plan.destination.as_deref()!=Some("world")){return Err("Save a training center first")}
    if !plan.offline && from.location().region().is_dungeon() && plan.destination.as_deref()==Some("world") {
        return Err("Leave the dungeon before starting an outdoor hunt")
    }
    if !plan.offline && from.location().region().is_dungeon() {
        let nav = nav.ok_or("Dungeon navigation unavailable")?;
        let center = dungeon::destination(from, nav, plan.dungeon_training.as_ref())?;
        if center.distance_to(&from) > (plan.radius as f32 * 10.).powi(2)
            || !nav.clear_segment(&from, &center, |_| true)
        {
            dungeon::step(nav, &from, &center).ok_or("Dungeon center unreachable. Try Follow me")?;
            let mut trip = Trip::new(now, from);
            trip.go(Stage::Approach, now);
            run.trip = Some(trip);
            run.state = "Walking to dungeon center";
        }
        run.center = center;
        return Ok(());
    }
    let Some([x, y]) = plan.training else { return Ok(()) };
    if from.copy_number() != 0 {
        return Err("Start in the open field");
    }
    let target = GlobalLocation(Vector2::new((x + 135. * 192.) * 10., (y + 92. * 192.) * 10.));
    if !(0.0..256. * 1920.).contains(&target.0.x)
        || !(0.0..128. * 1920.).contains(&target.0.y)
        || is_town(target.region())
        || target.region().is_dungeon()
    {
        return Err("Choose a wilderness training area");
    }
    let nav = nav.ok_or("Navigation unavailable")?;
    let height = nav.walkable_height(target).ok_or("Choose a walkable training area")?;
    let center = Position::new(target.with_y(height), from.rotation());
    if nav.trapped(center.position()) {
        return Err("Training center blocked");
    }
    if plan.offline {
        run.trip=Some(Trip::new(now,from));
        run.state="Preparing return scroll";
    } else if is_town(from.location().region()) {
        if !plan.supply.enabled && plan.destination.is_none() {
            return Err("Enable Loop for online town starts");
        }
        let mut trip = Trip::new(now, from);
        trip.go(if plan.supply.enabled {Stage::Shop} else {Stage::Approach}, now);
        run.trip = Some(trip);
        run.state = "Starting town loop";
    } else if center.distance_to(&from) > (plan.radius as f32 * 10.).powi(2) {
        let mut trip = Trip::new(now, from);
        trip.go(Stage::Approach, now);
        run.trip = Some(trip);
        run.state = "Walking to training";
    }
    run.center = center;
    Ok(())
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Requests<'w> {
    uses: MessageWriter<'w, PlayerInputEvent<ItemUseRequest>>,
    gates: Option<ResMut<'w, Messages<PlayerInputEvent<silkroad_protocol::world::GateTravel>>>>,
    #[cfg(feature = "riding-horses")]
    ride: MessageWriter<'w, PlayerInputEvent<silkroad_protocol::mounts::RideRequest>>,
}
pub(crate) fn drive(
    mut commands: Commands,
    mut players: Query<(
        Entity,
        &mut Run,
        &Player,
        &PlayerInventory,
        &Position,
        &GameEntity,
        &mut GoalTracker,
        Has<PendingReturnScroll>,
        Has<crate::agent::state::Moving>,
    )>,
    npcs: Npcs,
    settings: Option<Res<crate::config::GameConfig>>,
    travelers: Query<(&crate::comp::exp::Leveled,&crate::comp::gold::GoldPouch,Option<&crate::game::target::Target>)>,
    gates: Query<(Entity,&GameEntity,&Position,&crate::game::recovery::ReturnGate)>,
    nav: Option<Res<Navmesh>>,
    time: Res<Time>,
    #[cfg(feature = "riding-horses")] rides: Option<Res<crate::game::mounts::Rides>>,
    mut req: Requests,
) {
    let now = time.elapsed();
    let mut route_budget = Duration::from_millis(3);
    for (e, mut run, p, bag, pos, actor, mut goal, scroll, moving) in &mut players {
        let Some(mut trip) = run.trip.take() else { continue };
        // Only the instance handler can assign a party copy. Adopt its number
        // after a requested admission, never a number supplied by the browser.
        if pos.copy_number()!=0 && pos.location().region().id()==0x801a
            && trip.selected.is_some() && trip.pending_gate.is_some_and(|(_,a)| a.location().region()==pos.location().region())
            && run.center.location().region()==pos.location().region() {
            run.center=pos.beside(run.center.position(),run.center.rotation());
            if let Some((_,arrival))=&mut trip.pending_gate {
                *arrival=pos.beside(arrival.position(),arrival.rotation());
            }
        }
        let Some(plan) = run.plan.as_ref() else {
            continue;
        };
        let cfg = &plan.supply;
        let result = (|| -> Result<Option<&'static str>, &'static str> {
            if now > trip.deadline {
                return Err("Supply trip timed out");
            }
            if now < trip.next || p.character.state != SpawningState::Finished || bag.busy() || scroll {
                return Ok(Some(run.state));
            }
            trip.next = now + Duration::from_millis(850);
            let nav = nav.as_deref().ok_or("Navigation unavailable")?;
            #[cfg(feature = "riding-horses")]
            let mount = rides
                .as_deref()
                .filter(|r| r.mounted(e))
                .map(|r| r.actor(e, *actor).unique_id);
            #[cfg(not(feature = "riding-horses"))]
            let mount: Option<u32> = None;
            if mount.is_some() && !matches!(trip.stage, Stage::Mount | Stage::Back | Stage::Dismount) {
                return Err("Dismount before resupply");
            }
            if pos.distance_to(&trip.last) > 25.0 {
                trip.last = *pos;
                trip.moved = now
            }
            if now.saturating_sub(trip.moved) > Duration::from_secs(40) {
                return Err("Supply trip stalled");
            }
            if let Some((source,arrival))=trip.pending_gate {
                if dungeon::same_map(pos,&arrival) && pos.gap_to(&arrival)<180f32.powi(2) {
                    trip.pending_gate=None;
                    trip.entrance=None;
                    trip.route=default();
                    trip.selected=None;
                    trip.moved=now;
                } else if !dungeon::same_map(pos,&source) || pos.distance_to(&source)>1200f32.powi(2) {
                    return Err("Unexpected teleport. Check the route");
                } else if trip.selected.is_some() || moving || pos.distance_to(&source)<10f32.powi(2) {
                    return Ok(Some("Waiting for gate"));
                } else {
                    return Err("Entrance blocked or gate refused")
                }
            }
            if matches!(trip.stage,Stage::Approach|Stage::Back|Stage::Depart)
                && (plan.destination.is_some() && run.center.location().region().is_dungeon() || plan.town_gates && !trip.checked_town && is_town(pos.location().region())) {
                use crate::comp::exp::Experienced;
                use silkroad_protocol::world::{GateTravel,GateTravelTarget};
                let (level,gold,target)=travelers.get(e).map_err(|_|"Travel unavailable")?;
                let settings=settings.as_deref().ok_or("Travel unavailable")?;
                let cap=settings.max_level;
                if pos.location().region().is_dungeon() {
                    if moving {return Ok(Some("Walking through dungeon"))}
                    if dungeon::same_map(pos,&run.center) && pos.gap_to(&run.center)<=900. && nav.clear_segment(pos,&run.center,|_|true) {return Ok(None)}
                    if trip.path.is_empty() {
                        let search=trip.search.get_or_insert_with(||Box::new(travel::Search::new(*pos)));
                        let Some(path)=search.advance(nav,&run.center,level.current_level(),cap,&mut route_budget)? else {
                            trip.next=now;
                            trip.moved=now;
                            return Ok(Some("Planning floor route"))
                        };
                        trip.path=path;
                        trip.search=None;
                    }
                    let mut leg=None;
                    while let Some(step)=trip.path.last().copied(){
                        if !dungeon::same_map(pos,&step.at) || pos.distance_to(&step.at)>800f32.powi(2) || !nav.clear_segment(pos,&step.at,|p|p.region()==pos.location().region()){break}
                        trip.path.pop();
                        leg=Some(step);
                        if step.arrival.is_some(){break}
                    }
                    let step=leg.ok_or("Dungeon path blocked")?;
                    if let Some(arrival)=step.arrival {
                        if pos.copy_number()!=0 || settings.disabled_regions.contains(&arrival.location().region().id()){return Err("Floor change unavailable")}
                        trip.pending_gate=Some((step.at,arrival));
                    }
                    goal.switch_goal(AgentGoal::moving_to(step.at.position()));
                    return Ok(Some("Walking through dungeon"))
                }
                let mut aim=run.center;
                let priest = if aim.location().region().id()==0x801a {
                    if !plan.allow_keys || plan.offline {return Err("Enable ticket use and start online for Vicious Shadows")}
                    let (npc,ge,at,_)=npcs.iter().find(|(_,ge,at,_)|
                        crate::game::instance::is_shadow_priest(ge.ref_id,settings) && dungeon::same_map(pos,at)
                    ).ok_or("Vicious Shadows priest unavailable")?;
                    aim=*at;
                    Some((npc,ge.unique_id))
                } else {None};
                if priest.is_none() && aim.location().region().is_dungeon() {
                    if !settings.systems.caves {return Err("Dungeon gates disabled")}
                    if trip.entrance.is_none() {
                        trip.entrance=Some(travel::entrance(nav,&aim,level.current_level(),cap)?);
                    }
                    aim=trip.entrance.unwrap().at;
                }
                if plan.town_gates && !plan.offline && !trip.checked_town && is_town(pos.location().region())
                    && crate::game::jobs::side_of(bag).is_none()
                    && !(matches!(trip.stage,Stage::Depart) && cfg.route=="reverse" && !aim.location().region().is_dungeon() && trip.entrance.is_none()
                        && p.reverse.destination(ReverseTarget::Recall).is_some_and(|r|r.distance_to(&run.center)<=(plan.radius as f32*10.).powi(2))) {
                    let mut best=None;
                    for (gate,ge,at,info) in &gates {
                        if !dungeon::same_map(pos,at) || pos.distance_to(at)>5000f32.powi(2) {continue}
                        for link in WorldData::gate_links().iter().filter(|l|l.source_id==info.teleport_id && l.available(level.current_level(),cap)) {
                            let Some((src,dst))=crate::game::caves::ends(link) else {continue};
                            if !WorldData::city_gate(&src.code) || !WorldData::city_gate(&dst.code) || settings.disabled_regions.contains(&dst.spawn_region.id()) {continue}
                            if link.key().is_some() && (!plan.allow_keys || !crate::game::recovery::has_key(link,bag)) {continue}
                            let Some(arrival)=crate::game::recovery::gate_position(link.target_id,nav) else {continue};
                            let portal=travel::Portal{at:*at,arrival};
                            if travel::faster(pos,&aim,&portal,gold.amount(),link.fare(level.max_level_reached()),plan.gold_reserve) {
                                let score=pos.distance_to(at).sqrt()+arrival.distance_to(&aim).sqrt();
                                if best.as_ref().is_none_or(|(s,..):&(f32,Entity,u32,u16,travel::Portal)|score<*s) {best=Some((score,gate,ge.unique_id,link.target_id,portal))}
                            }
                        }
                    }
                    if let Some((_,gate,unique_id,id,port))=best{
                        if moving {return Ok(Some("Walking to town gate"))}
                        if pos.gap_to(&port.at)>250f32.powi(2) {
                            if let Some(wp)=trip.route.next(nav,pos.position(),port.at.location(),&mut route_budget)? {goal.switch_goal(AgentGoal::moving_to(wp))}
                            else {trip.next=now}
                            return Ok(Some("Walking to town gate"))
                        }
                        if trip.selected!=Some(gate) || target.map(|t|t.entity())!=Some(gate) {
                            commands.entity(e).try_insert(crate::game::target::Target::new(gate));
                            trip.selected=Some(gate);
                            return Ok(Some("Selecting town gate"))
                        }
                        req.gates.as_mut().ok_or("Town gates unavailable")?.write(PlayerInputEvent::new(e,GateTravel{unique_id,target:GateTravelTarget::City(id.into())}));
                        trip.pending_gate=Some((port.at,port.arrival));
                        trip.checked_town=true;
                        return Ok(Some("Taking town gate"))
                    }
                    trip.checked_town=true;
                }
                if let Some((npc,unique_id))=priest {
                    if moving {return Ok(Some("Walking to the priest"))}
                    if pos.gap_to(&aim)>200f32.powi(2) {
                        if let Some(wp)=trip.route.next(nav,pos.position(),aim.location(),&mut route_budget)? {goal.switch_goal(AgentGoal::moving_to(wp))}
                        else {trip.next=now}
                        return Ok(Some("Walking to the priest"))
                    }
                    if trip.selected!=Some(npc) || target.map(|t|t.entity())!=Some(npc) {
                        commands.entity(e).try_insert(crate::game::target::Target::new(npc));
                        trip.selected=Some(npc);
                        return Ok(Some("Selecting the priest"))
                    }
                    let arrival=crate::game::recovery::gate_position(341,nav).ok_or("Vicious Shadows closed")?;
                    req.gates.as_mut().ok_or("Gate unavailable")?.write(PlayerInputEvent::new(e,GateTravel{unique_id,target:GateTravelTarget::City(341)}));
                    trip.pending_gate=Some((aim,arrival));
                    return Ok(Some("Requesting party admission"))
                }
                if let Some(port)=trip.entrance {
                    if moving {return Ok(Some("Walking to dungeon entrance"))}
                    if let Some(wp)=trip.route.next(nav,pos.position(),port.at.location(),&mut route_budget)? {
                        if wp.to_location().0==port.at.location().0 {trip.pending_gate=Some((port.at,port.arrival))}
                        goal.switch_goal(AgentGoal::moving_to(wp));
                    } else {trip.next=now}
                    return Ok(Some("Walking to dungeon entrance"))
                }
            }
            let mut walk = |to: &Position, state: &'static str| -> Result<Option<&'static str>, &'static str> {
                if !moving {
                    let Some(wp) = trip.route.next(nav, pos.position(), to.location(), &mut route_budget)? else {
                        trip.next = now;
                        // Yielding a bounded search is not a failed movement attempt.
                        // The trip deadline still applies if no path can be found.
                        trip.moved = now;
                        return Ok(Some("Planning walking route"));
                    };
                    goal.switch_goal(AgentGoal::moving_to(wp));
                }
                Ok(Some(state))
            };
            match trip.stage {
                Stage::Approach => {
                    if !dungeon::same_map(pos, &run.center) {
                        return Err("Left the training map");
                    }
                    if pos.location().region().is_dungeon() {
                        if moving { return Ok(Some("Walking to dungeon center")); }
                        if pos.gap_to(&run.center) <= 30_f32.powi(2)
                            && nav.clear_segment(pos, &run.center, |_| true)
                        {
                            return Ok(None);
                        }
                        let step = dungeon::step(nav, pos, &run.center).ok_or("Dungeon path blocked")?;
                        goal.switch_goal(AgentGoal::moving_to(step));
                        return Ok(Some("Walking to dungeon center"));
                    }
                    if pos.copy_number() != 0
                        || pos.location().region().is_dungeon()
                        || (is_town(pos.location().region()) && plan.destination.is_none())
                    {
                        return Err("Training route left the field");
                    }
                    if pos.distance_to(&run.center) > 30.0f32.powi(2) {
                        return walk(&run.center, "Walking to training");
                    }
                    if moving {
                        return Ok(Some("Arriving at training area"));
                    }
                    Ok(None)
                },
                Stage::Return => {
                    if moving {
                        return Ok(Some("Waiting to return"));
                    }
                    if !plan.offline && cfg.route == "reverse" && consume(bag, REVERSE).is_none() {
                        return Err("Missing reverse return scroll");
                    }
                    let item = consume(bag, TOWN).ok_or("Missing town return scroll")?;
                    req.uses.write(PlayerInputEvent::new(e, item));
                    trip.go(Stage::WaitTown(town_scrolls(bag)), now);
                    Ok(Some("Returning to town"))
                },
                Stage::WaitTown(before) => {
                    if town_scrolls(bag) >= before || !is_town(pos.location().region()) {
                        return Err("Town return interrupted");
                    }
                    if plan.offline {
                        trip.go(Stage::Approach, now);
                        trip.deadline = now + Duration::from_secs(3600);
                        return Ok(Some("Traveling to training area"))
                    }
                    trip.go(Stage::Shop, now);
                    Ok(Some("Planning town stops"))
                },
                Stage::VerifySale(item, before) => {
                    if count(bag, item) >= before {
                        return Err("Sale unconfirmed. Check bag");
                    }
                    trip.go(Stage::Shop, now);
                    Ok(Some("Sale completed"))
                },
                Stage::VerifyBuy(item, before) => {
                    if count(bag, item) <= before {
                        return Err("Purchase failed. Check gold and bag space");
                    }
                    trip.go(Stage::Shop, now);
                    Ok(Some("Checking supplies"))
                },
                Stage::VerifyRepair => {
                    if !crate::game::inventory::repairs_done(bag) {
                        return Err("Repair incomplete. Check gold");
                    }
                    trip.repaired = true;
                    trip.go(Stage::Shop, now);
                    Ok(Some("Repaired"))
                },
                Stage::Shop => {
                    let sale = AutoSale::next(plan, bag, run.seq);
                    let needed = if sale.is_some() { None } else { cfg.needed(bag) };
                    if sale.is_none() && needed.is_none() && trip.repaired {
                        trip.go(Stage::Depart, now);
                        return Ok(Some("Supplies ready"));
                    }
                    let (model, spot, buy) = npcs
                        .iter()
                        .filter_map(|(_, model, spot, info)| {
                            if info.menu != NpcMenu::Shop
                                || !is_town(spot.location().region())
                                || pos.distance_to(spot) > 5000.0f32.powi(2)
                            {
                                return None;
                            }
                            let buy = if let Some((id, n)) = needed {
                                Some(offer(model.ref_id, id, n)?)
                            } else {
                                if !WorldData::character_code(model.ref_id)?.ends_with("_SMITH") {
                                    return None;
                                }
                                None
                            };
                            Some((model, spot, buy))
                        })
                        .min_by_key(|(model, spot, _)| (pos.distance_to(spot) as u32, model.unique_id))
                        .ok_or("No matching gold merchant nearby")?;
                    let uid = model.unique_id;
                    if pos.gap_to(spot) > 80.0f32.powi(2) {
                        return walk(spot, "Walking to merchant");
                    }
                    if moving {
                        return Ok(Some("Arriving at merchant"));
                    }
                    let sale = sale.map(|mut s| {
                        s.npc = uid;
                        s
                    });
                    commands.entity(e).insert(Visit {
                        npc: uid,
                        model: model.ref_id,
                        seq: run.seq,
                        sale,
                    });
                    if let Some(sale) = sale {
                        trip.go(Stage::VerifySale(sale.id, count(bag, sale.id)), now);
                        return Ok(Some("Selling selected loot"));
                    }
                    if let Some(b) = buy {
                        trip.go(Stage::VerifyBuy(b.item, count(bag, b.item)), now);
                        Ok(Some("Buying supplies"))
                    } else {
                        trip.go(Stage::VerifyRepair, now);
                        Ok(Some("Repairing gear"))
                    }
                },
                Stage::Depart => {
                    match cfg.route.as_str() {
                        "reverse" => {
                            if !p
                                .reverse
                                .destination(ReverseTarget::Recall)
                                .is_some_and(|r| r.distance_to(&run.center) <= (plan.radius as f32 * 10.).powi(2))
                            {
                                trip.go(Stage::Back, now);
                                return Ok(Some("Recall outside circle. Walking to training"));
                            }
                            let item = consume(bag, REVERSE).ok_or("Missing reverse scroll")?;
                            req.uses.write(PlayerInputEvent::new(e, item));
                            trip.go(Stage::WaitReverse, now);
                        },
                        "horse" => {
                            let item = consume(bag, &[HORSE]).ok_or("Missing red horse")?;
                            req.uses.write(PlayerInputEvent::new(e, item));
                            trip.go(Stage::Mount, now);
                        },
                        _ => trip.go(Stage::Back, now),
                    }
                    Ok(Some("Leaving town"))
                },
                Stage::WaitReverse => {
                    if is_town(pos.location().region()) {
                        return Err("Reverse return interrupted");
                    }
                    trip.go(Stage::Back, now);
                    Ok(Some("Arriving at recall point"))
                },
                Stage::Mount => {
                    trip.vehicle = Some(mount.ok_or("Horse unavailable")?);
                    trip.go(Stage::Back, now);
                    Ok(Some("Riding to training"))
                },
                Stage::Back => {
                    if mount != trip.vehicle {
                        return Err("Mount changed");
                    }
                    if pos.distance_to(&run.center) > 30.0f32.powi(2) {
                        return walk(&run.center, "Returning to training");
                    }
                    if moving {
                        return Ok(Some("Arriving at training area"));
                    }
                    #[cfg(feature = "riding-horses")]
                    if let Some(vehicle) = trip.vehicle {
                        req.ride.write(PlayerInputEvent::new(
                            e,
                            silkroad_protocol::mounts::RideRequest {
                                mounted: false,
                                vehicle,
                            },
                        ));
                        trip.go(Stage::Dismount, now);
                        return Ok(Some("Dismounting"));
                    }
                    Ok(None)
                },
                Stage::Dismount => {
                    if mount.is_some() {
                        return Err("Dismount failed");
                    }
                    Ok(None)
                },
            }
        })();
        match result {
            Ok(Some(state)) => {
                run.state = state;
                run.trip = Some(trip)
            },
            Ok(None) => {
                run.state = if matches!(trip.stage, Stage::Approach) {
                    "At training area"
                } else {
                    "Resupplied"
                };
                run.next = now + Duration::from_secs(1)
            },
            Err(reason) => {
                goal.reset();
                run.state = reason;
                run.plan = None
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::stall::tests::{slot, stack};
    use silkroad_game_base::{GlobalPosition, Heading, Inventory};

    #[test]
    fn navigation_uses_walkable_fragments_only() {
        let at = |x: f32| {
            Position::new(
                GlobalPosition(cgmath::Vector3::new(10000. + x, 0., 10000.)),
                Heading(0.),
            )
        };
        let region = at(0.).location().region();
        let nav = Navmesh::flat_for_test(region);
        let mut run = Run::new(at(0.));
        run.plan = Some(Plan {
            radius: 30,
            training: Some(xy(&at(1000.))),
            ..default()
        });
        select_training(&mut run, at(0.), Some(&nav), Duration::ZERO).unwrap();
        assert!(matches!(run.trip.take().unwrap().stage, Stage::Approach));
        assert!(run.center.distance_to(&at(1000.)) < 0.1);
        select_training(&mut run, at(800.), Some(&nav), Duration::ZERO).unwrap();
        assert!(run.trip.is_none());
        run.plan.as_mut().unwrap().offline=true;
        run.plan.as_mut().unwrap().destination=Some("world".into());
        select_training(&mut run, at(800.), Some(&nav), Duration::ZERO).unwrap();
        assert!(matches!(run.trip.take().unwrap().stage,Stage::Return));
        run.plan.as_mut().unwrap().training = Some([1e9, 1e9]);
        assert!(select_training(&mut run, at(0.), Some(&nav), Duration::ZERO).is_err());
        let mut route = route::Route::default();
        let mut exhausted = Duration::ZERO;
        assert!(route
            .next(&nav, at(0.).position(), at(1000.).location(), &mut exhausted)
            .unwrap()
            .is_none());
        let next = |nav: &Navmesh, x: f32| {
            let mut route = route::Route::default();
            for _ in 0..1000 {
                let mut budget = Duration::from_millis(3);
                match route.next(nav, at(0.).position(), at(x).location(), &mut budget) {
                    Ok(None) => continue,
                    Ok(Some(p)) => return Some(p),
                    Err(_) => return None,
                }
            }
            panic!("route never resolved")
        };
        let goal = next(&nav, 1000.).unwrap();
        assert!(goal.0.x <= 10850.);
        let wall = Navmesh::walled_for_test(region, Some(650.));
        if let Some(point) = next(&wall, 450.) {
            assert!(point.0.x < 10250.);
        }
    }

    #[test]
    #[ignore = "Requires an isolated 1.696 Data.pk2"]
    fn packed_town_exit() {
        use cgmath::MetricSpace;
        let data = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_DATA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        let nav = Navmesh::from(
            silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |r| {
                let n = u16::from(r);
                (155..=172).contains(&(n % 256)) && (89..=101).contains(&(n / 256))
            })
            .unwrap(),
        );
        let at = |x: f32, y: f32| {
            let p = GlobalLocation(Vector2::new((x + 135. * 192.) * 10., (y + 92. * 192.) * 10.));
            p.with_y(nav.walkable_height(p).unwrap())
        };
        let field = at(4990.5, 327.2);
        let smith = at(6369.27, 1100.67);
        for (start, finish) in [
            (at(6179., 1017.), field),
            (smith, field),
            (at(6422.3, 1028.3), smith),
            (field, smith),
        ] {
            let mut route = route::Route::default();
            let mut pos = start;
            let mut legs = 0;
            let mut distance = 0.;
            for _ in 0..20000 {
                let mut budget = Duration::from_millis(3);
                let Some(next) = route.next(&nav, pos, finish.to_location(), &mut budget).unwrap() else {
                    continue;
                };
                let d = pos.to_location().0.distance(next.to_location().0);
                assert!((1.0..=850.).contains(&d));
                assert_eq!(nav.raider_walk(pos, next.to_location(), |_| true), Some(next.0.y));
                distance += d;
                pos = next;
                legs += 1;
                assert!(legs < 80);
                if pos.to_location().0.distance(finish.to_location().0) <= 30. {
                    break;
                }
            }
            assert!(pos.to_location().0.distance(finish.to_location().0) <= 30.);
            println!("{legs} legs, {:.1} m", distance / 10.);
        }
    }

    #[test]
    #[ignore = "Requires an isolated 1.696 Media.pk2"]
    fn packed_supply_steps() {
        let path = std::path::PathBuf::from(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap());
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, crate::world::BLOWFISH_KEY).unwrap();
        WorldData::load_data_from(&media).unwrap();
        for (shop, item) in [
            (2003, 62),
            (2005, 5),
            (2005, 12),
            (2005, 40652),
            (2008, 61),
            (2009, 2137),
        ] {
            assert_eq!(offer(shop, item, 1).unwrap().amount, 1)
        }
        assert!(offer(2005, 55, 1).is_none());
        assert!(WorldData::character_code(2003).unwrap().ends_with("_SMITH"));
        let mut app = App::new();
        let town = Position::new(
            silkroad_game_base::LocalPosition(
                silkroad_definitions::Region::from(25000),
                cgmath::Vector3::new(900., 0., 900.),
            )
            .to_global(),
            Heading(0.),
        );
        let field = Position::new(GlobalPosition(cgmath::Vector3::new(10000., 0., 10000.)), Heading(0.));
        protection::check_packed_slots(field);
        let mut player = Player::for_test("Traveller");
        player.character.state = SpawningState::Finished;
        let mut run = Run::new(field);
        let supply = Config {
            enabled: true,
            hp: 5,
            mp: 12,
            pill: 40652,
            hp_qty: 10,
            route: "walk".into(),
            ..default()
        };
        let with_item = |id: u32, n: u16| {
            let mut bag = PlayerInventory::for_test(32);
            let mut inv = Inventory::new(32);
            for (raw, id, qty) in [(17, 61, 1), (18, id, n)] {
                inv.set_item(slot(raw), stack(WorldData::items().find_id(id).unwrap(), qty))
                    .unwrap()
            }
            bag.apply_quest_inventory(inv);
            bag
        };
        // Use the real item references and stack quantities, without touching a live bag.
        use silkroad_definitions::TypeId;
        let travel_bag = |entries: &[(u32, u16)]| {
            let mut inv = Inventory::new(32);
            for (offset, &(id, qty)) in entries.iter().enumerate() {
                inv.set_item(
                    slot(17 + offset as u8),
                    stack(WorldData::items().find_id(id).unwrap(), qty),
                )
                .unwrap();
            }
            let mut bag = PlayerInventory::for_test(32);
            bag.apply_quest_inventory(inv);
            bag
        };
        let premium = travel_bag(&[(35207, 10), (35208, 12)]);
        let rows = inventory(&premium);
        assert!(rows.iter().any(|i| i["scroll"] == "reverse" && i["count"] == 12));
        assert!(rows.iter().any(|i| i["scroll"] == "fast" && i["count"] == 10));
        assert!(rows.iter().all(|i| i["reason"] == "Travel supply"));
        let town_use = consume(&premium, TOWN).unwrap();
        assert_eq!(town_use.slot, 17);
        assert!(town_use.extra.is_empty());
        let mut previous = 0;
        for &id in TOWN {
            let reference = WorldData::items().find_id(id).unwrap();
            assert!(
                reference.common.id.contains("RETURN_SCROLL_HIGH_SPEED")
                    || reference.common.id.contains("SCROLL_RETURN")
            );
            assert!(reference.params[0] >= previous);
            previous = reference.params[0];
            assert!(matches!(reference.common.type_id, TypeId(3, 3, 3, 1)));
            let bag = travel_bag(&[(id, 1)]);
            assert!(consume(&bag, REVERSE).is_none());
            assert_eq!(consume(&bag, TOWN).unwrap().slot, 17);
        }
        for &id in REVERSE {
            let reference = WorldData::items().find_id(id).unwrap();
            assert!(reference.common.id.contains("REVERSE_RETURN_SCROLL"));
            assert!(matches!(reference.common.type_id, TypeId(3, 3, 3, 3)));
            let bag = travel_bag(&[(id, 1)]);
            assert!(consume(&bag, TOWN).is_none());
            let request = consume(&bag, REVERSE).unwrap();
            assert_eq!(request.slot, 17);
            assert_eq!(request.type_id, reference.common.type_id.to_packed_le_bytes());
            assert!(matches!(
                ReverseTarget::parse(&request.extra, request.slot),
                Some(ReverseTarget::Recall)
            ));
        }
        let mixed = travel_bag(&[(35207, 10), (35208, 12), (61, 1), (24423, 1)]);
        assert_eq!(consume(&mixed, TOWN).unwrap().slot, 17);
        assert_eq!(consume(&mixed, REVERSE).unwrap().slot, 20);
        assert!(consume(&travel_bag(&[(9230, 1)]), REVERSE).is_none());
        assert!(consume(&travel_bag(&[(2128, 1)]), TOWN).is_none());
        let ordinary_first = travel_bag(&[(61, 1), (2198, 1), (35207, 1)]);
        assert_eq!(consume(&ordinary_first, TOWN).unwrap().slot, 19);
        assert_eq!(supply.needed(&travel_bag(&[(5, 10), (35208, 12)])), Some((SCROLL, 1)));
        assert_eq!(supply.needed(&travel_bag(&[(5, 10), (35207, 1)])), None);
        let bulk = Config {
            returns: 4,
            ..default()
        };
        assert_eq!(bulk.needed(&travel_bag(&[(61, 1), (35207, 1)])), Some((SCROLL, 3)));
        let make_bag = |n| with_item(5, n);
        assert!(supply.low(&make_bag(1)));
        assert!(!supply.low(&make_bag(2)));
        let mut plan = Plan {
            supply,
            sell_ids: vec![5, 7, 61],
            ..default()
        };
        assert!(AutoSale::next(&plan, &make_bag(1), 0).is_none());
        // 1.696 HP potion 02 has zero resale value. Potion 04 pays 140.
        plan.supply.hp = 7;
        assert!(AutoSale::next(&plan, &make_bag(1), 0).is_none());
        assert!(AutoSale::next(&plan, &with_item(7, 1), 0).is_none());
        plan.supply.hp = 5;
        let sale = AutoSale::next(&plan, &with_item(7, 1), 0).expect("ordinary HP stack");
        assert!(sale.valid(&with_item(7, 1)));
        assert!(!sale.valid(&with_item(7, 2)));
        assert!(!sale.valid(&with_item(8, 1)));
        assert!(sale.request(&run).is_none());
        let named = WorldData::quests()
            .iter()
            .filter(|q| crate::management::admin::catalogue::quest_label(&q.name_key).is_some())
            .count();
        assert!(named > 500, "only {named} quest names loaded");
        plan.training = Some(xy(&field));
        run.plan = Some(plan);
        let outdoor = Navmesh::flat_for_test(field.location().region());
        select_training(&mut run, town, Some(&outdoor), Duration::ZERO).unwrap();
        assert!(matches!(run.trip.take().unwrap().stage, Stage::Shop));
        assert!(run.center.distance_to(&field) < 0.1);
        run.trip = Some(Trip::new(Duration::ZERO, field));
        app.init_resource::<Time>()
            .insert_resource(Navmesh::flat_for_test(town.location().region()))
            .add_message::<PlayerInputEvent<ItemUseRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::mounts::RideRequest>>()
            .add_systems(Update, drive);
        let owner = app
            .world_mut()
            .spawn((
                run,
                player,
                // The simulated town arrival below leaves one of these two scrolls.
                travel_bag(&[(61, 2), (5, 1)]),
                field,
                GameEntity {
                    unique_id: 1,
                    ref_id: 1907,
                },
                GoalTracker::default(),
            ))
            .id();
        let mut add = |uid| {
            app.world_mut()
                .spawn((
                    town,
                    GameEntity {
                        unique_id: uid,
                        ref_id: uid,
                    },
                    NPC {
                        menu: NpcMenu::Shop,
                        raw_heading: 0,
                        option_mask: 0x17,
                        travel: None,
                    },
                ))
                .id()
        };
        add(2005);
        add(2003);
        add(2008);
        let tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs(1));
            app.update();
        };
        macro_rules! emitted {
            ($t:ty) => {
                app.world_mut()
                    .resource_mut::<Messages<PlayerInputEvent<$t>>>()
                    .drain()
                    .next()
                    .unwrap()
                    .input
            };
        }
        tick(&mut app);
        assert_eq!(emitted!(ItemUseRequest).slot, 17);
        app.world_mut().entity_mut(owner).insert((town, with_item(7, 2)));
        tick(&mut app);
        tick(&mut app);
        let take_order = |app: &mut App| {
            let visit = app.world_mut().entity_mut(owner).take::<Visit>().unwrap();
            let run = app.world().get::<Run>(owner).unwrap();
            let bag = app.world().get::<PlayerInventory>(owner).unwrap();
            let order = visit.order(run, bag).expect("valid server order");
            if let Order::Trade(request) = order {
                use crate::comp::gold::GoldPouch;
                use crate::game::inventory::{checkout::Draft, merchant::supply_trade};
                let mut draft = Draft::new(bag, GoldPouch::new(1_000_000));
                supply_trade(&mut draft, visit.model, request).unwrap();
                assert_eq!(draft.debits.len() + draft.amounts.len(), 1);
                match request {
                    InventoryOperationRequest::SellItem { .. } => {
                        assert!(draft.gold.amount() > 1_000_000);
                        assert_eq!(count(&draft.inventory, 7), 0);
                        assert_eq!(draft.inventory.sold.len(), bag.sold.len());
                    },
                    InventoryOperationRequest::BuyItem { .. } => {
                        assert!(draft.gold.amount() < 1_000_000);
                        let item = if visit.model == 2008 { 61 } else { 5 };
                        assert_eq!(count(&draft.inventory, item), if item == 61 { 1 } else { 10 });
                    },
                    _ => panic!("unexpected merchant order"),
                }
            }
            let stale = Visit {
                seq: visit.seq + 1,
                ..visit
            };
            assert!(stale.order(run, bag).is_none());
            order
        };
        assert!(matches!(
            take_order(&mut app),
            Order::Trade(InventoryOperationRequest::SellItem {
                slot: 18,
                amount: 2,
                npc_unique_id: 2003
            })
        ));
        app.world_mut().entity_mut(owner).insert(make_bag(1));
        tick(&mut app);
        tick(&mut app);
        assert!(matches!(
            take_order(&mut app),
            Order::Trade(InventoryOperationRequest::BuyItem {
                amount: 9,
                npc_unique_id: 2005,
                ..
            })
        ));
        app.world_mut().entity_mut(owner).insert(make_bag(10));
        tick(&mut app);
        tick(&mut app);
        assert!(matches!(
            take_order(&mut app),
            Order::Repair(ItemRepairRequest {
                repair_type: 0x82,
                npc_unique_id: 2003,
                ..
            })
        ));
        tick(&mut app);
        tick(&mut app);
        tick(&mut app);
        app.world_mut().entity_mut(owner).insert(field);
        tick(&mut app);
        let r = app.world().get::<Run>(owner).unwrap();
        assert!(r.plan.is_some() && r.trip.is_none(), "{}", r.state);

        // Use the last premium fast return, buy a spare from the town trader,
        // repair, then reverse to the recorded position and resume the hunt.
        let now = app.world().resource::<Time>().elapsed();
        {
            let mut run = app.world_mut().get_mut::<Run>(owner).unwrap();
            run.plan.as_mut().unwrap().supply.route = "reverse".into();
            run.trip = Some(Trip::new(now, field));
        }
        app.world_mut()
            .entity_mut(owner)
            .insert(travel_bag(&[(5, 10), (35207, 1), (35208, 12)]));
        tick(&mut app);
        assert_eq!(emitted!(ItemUseRequest).slot, 18);
        app.world_mut().get_mut::<Player>(owner).unwrap().reverse.recall(field);
        app.world_mut()
            .entity_mut(owner)
            .insert((town, travel_bag(&[(5, 10), (35208, 12)])));
        tick(&mut app);
        tick(&mut app);
        assert!(matches!(
            take_order(&mut app),
            Order::Trade(InventoryOperationRequest::BuyItem {
                amount: 1,
                npc_unique_id: 2008,
                ..
            })
        ));
        app.world_mut()
            .entity_mut(owner)
            .insert(travel_bag(&[(5, 10), (35208, 12), (61, 1)]));
        tick(&mut app);
        tick(&mut app);
        assert!(matches!(
            take_order(&mut app),
            Order::Repair(ItemRepairRequest {
                repair_type: 0x82,
                npc_unique_id: 2003,
                ..
            })
        ));
        tick(&mut app);
        tick(&mut app);
        tick(&mut app);
        let back = emitted!(ItemUseRequest);
        assert_eq!(back.slot, 18);
        assert!(matches!(
            ReverseTarget::parse(&back.extra, back.slot),
            Some(ReverseTarget::Recall)
        ));
        app.world_mut().entity_mut(owner).insert(field);
        tick(&mut app);
        tick(&mut app);
        let r = app.world().get::<Run>(owner).unwrap();
        assert!(
            r.plan.is_some() && r.trip.is_none() && r.state == "Resupplied",
            "{}",
            r.state
        );
    }
}
