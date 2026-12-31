//! Scrolls that raise the experience of kills for a while, and scrolls that let a dead player
//! rise on the spot. The bag and the effect are stored in one transaction.
use super::inventory::checkout::{Draft, Progress, Receipt, Store};
use super::crafting::{free, Occupied};
use super::hwan::BerserkLevel;
use super::inventory::current_unix_ms;
use super::revival::{Restore, RevivalEffect};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{exp::Leveled, gold::GoldPouch, inventory::PlayerInventory, net::Client, player::Player, Health};
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::itemdata::RefItemData;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, MainInventorySlot, SpawningState};
use silkroad_protocol::boosters::{BoosterIcon, ItemEffectEnded, ItemEffectStarted, LentItem, LentItemEnded, UseLentItem, UseLentItemResponse};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::character::FinishLoading;
use silkroad_protocol::world::CharacterPointsUpdate;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

#[path="tickets.rs"]
pub(crate) mod tickets;
#[path = "berserk_look.rs"]
mod look;
const BOOSTER: TypeId = TypeId(3, 3, 13, 21);
const EFFECT: TypeId = TypeId(3, 3, 3, 10);
const PACKAGE: TypeId = TypeId(3, 3, 13, 14);
const RESURRECTION: TypeId = TypeId(3, 3, 13, 6);

/// `[UIU1:..],[UIU1:..]` in the second parameter text of a package: the two items whose effects
/// it starts, first experience and then skill experience. Or the longer berserk alone.
const PACKAGES: [(u32, &[u32]); 12] = [
    (24196, &[24288, 24290]),
    (24197, &[24289, 24291]),
    (25606, &[25607, 25608]),
    (26397, &[26398, 26399]),
    (42623, &[24288, 24290]),
    (42624, &[24289, 24291]),
    (43058, &[24288, 24290]),
    (43059, &[43060, 43061]),
    // Energy of life, 1st to 4th degree.
    (23448, &[23442]),
    (23449, &[23443]),
    (23450, &[23444]),
    (23451, &[23445]),
];

/// `[UIL1:ITEM_ETC_SECOND_HWAN,A,3600,1]` of the energy of life: a potion that gives five berserk
/// points, once in 3600 seconds. The package runs as long, so there is one.
const REFILL: u32 = 23441;

/// Texts of B04C, from the table at 00CDE199.
mod codes {
    pub const INVALID_ITEM: u16 = 0x1803;
    pub const BUSY: u16 = 0x181E;
    /// "The item cannot be used at the moment."
    pub const NOT_NOW: u16 = 0x187A;
    /// "It is not allowed to be used."
    pub const CANNOT_BE_USED: u16 = 0x183E;
    pub const LEVEL_TOO_LOW: u16 = 0x186C;
    /// UIIT_MSG_HWANITEM_CANNOT_USE, "Insufficient ... Berserk Level"
    pub const BERSERK_LEVEL_TOO_LOW: u16 = 0x18F7;
    /// UIIT_MSG_STRGERR_ONLY_THE_DEAD_CAN_USE_RESURRECT_SCROLL
    pub const ONLY_FOR_THE_DEAD: u16 = 0x1887;
    /// "The selected item cannot be used together or the skill is already in use."
    pub const ALREADY_IN_USE: u16 = 0x1894;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Kind {
    Experience = 1,
    SkillExperience = 2,
    Berserk = 3,
    Time = 4,
    SkillTime = 5,
    Expert = 6,
    BerserkLook = 7,
}

impl Kind {
    // The official client asks for confirmation before discarding the current look.
    fn replaceable(self) -> bool {
        self == Kind::BerserkLook
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Boost {
    budget: tickets::Budget,
    kind: Kind,
    /// The item whose icon the client shows.
    item: u32,
    /// Seconds for the berserk.
    percent: u32,
    /// How often the player may still take the potion that comes with the longer berserk.
    refills: u8,
    /// Unix time in milliseconds. It also runs while the player is away.
    until: i64,
}

/// What still runs. A player gets this component when the stored rows are loaded.
#[derive(Component, Default)]
pub(crate) struct Boosters {
    running: Vec<Boost>,
    announced: bool,
    last_ticket: i64,
    next_ticket: i64,
}

#[cfg(test)]
pub(crate) fn plus_for_test(item: u32, until: i64) -> Boosters {
    Boosters { running: vec![Boost { budget: Default::default(), kind: Kind::Time, item, until, percent: 0, refills: 0 }], ..Default::default() }
}

#[test]
fn offline_hunting_only_for_unexpired_plus() {
    assert_eq!(plus_for_test(24305, 100).offline_hunt_until(99), Some(100));
    assert_eq!(plus_for_test(24305, 100).offline_hunt_until(100), None);
    assert_eq!(plus_for_test(24196, 100).offline_hunt_until(99), None);
    assert_eq!(Boosters::default().offline_hunt_until(1), None);
}

impl Boost {
    fn is_plus(&self) -> bool {
        Self::plus_ticket(self.item)
    }
    pub(crate) fn plus_ticket(item: u32) -> bool {
        matches!(item, 24305 | 35538 | 40560 | 40561 | 40579 | 40580 | 41008 | 41287 |
            41358 | 41366 | 42248 | 42249 | 43155 | 43156 | 43976 | 43979)
    }
}

impl Boosters {
    /// Explicit Global 1.696 Premium Gold Time PLUS tickets, including event durations.
    /// The subscription expiry, not the daily XP allowance, controls offline access.
    pub(crate) fn offline_hunt_until(&self, now: i64) -> Option<i64> {
        self.running.iter().filter(|b| b.until > now && matches!(b.kind, Kind::Time | Kind::Expert) && b.is_plus())
            .map(|b| b.until).max()
    }
    /// Whether a premium ticket runs, or one of PLUS.
    pub(crate) fn premium(&self, plus: bool, now: i64) -> bool {
        self.tickets(plus, now).next().is_some()
    }

    /// The same, with something left of the Gold Time of the day.
    pub(crate) fn gold_time(&self, plus: bool, now: i64) -> bool {
        self.tickets(plus, now).any(|boost| !boost.exhausted(now))
    }

    fn tickets(&self, plus: bool, now: i64) -> impl Iterator<Item = &Boost> {
        self.running.iter().filter(move |b| b.until > now && matches!(b.kind, Kind::Time | Kind::SkillTime) && (!plus || b.is_plus()))
    }

    /// The experience of a kill with the scroll of this kind.
    pub(crate) fn raise(&self, kind: Kind, points: u64, now: i64) -> u64 {
        let percent: u32 = self.running.iter().map(|b| b.bonus(kind,now)).sum();
        points.saturating_add((u128::from(points) * u128::from(percent) / 100) as u64)
    }

    /// How much longer a berserk lasts that starts now.
    pub(crate) fn longer_berserk(&self, now: i64) -> std::time::Duration {
        std::time::Duration::from_secs(self.energy(now).map_or(0, |boost| boost.percent.into()))
    }

    #[cfg(test)]
    pub(in crate::game) fn energy_for_test(until: i64) -> Self {
        let energy = Boost { budget:Default::default(),kind: Kind::Berserk, item: 23442, percent: 5, refills: 1, until };
        Self { running: vec![energy], announced: true, ..Default::default() }
    }

    fn energy(&self, now: i64) -> Option<&Boost> {
        self.running.iter().find(|boost| boost.kind == Kind::Berserk && boost.until > now)
    }

    pub(in crate::game) fn spend_refill(&mut self) {
        for boost in self.running.iter_mut().filter(|boost| boost.kind == Kind::Berserk) {
            boost.refills = boost.refills.saturating_sub(1);
        }
    }

    pub(in crate::game) fn start(&mut self, boosts: Vec<Boost>) {
        self.running.retain(|old| boosts.iter().all(|new| new.kind != old.kind));
        self.running.extend(boosts);
    }

    /// Ordinary boosts cannot be replaced. WHAN restarts with the new scroll's duration.
    fn blocks(&self, boosts: &[Boost], now: i64) -> bool {
        self.running.iter().any(|old| old.until > now && boosts.iter().any(|new| tickets::incompatible(old,new)))
    }
}

fn effects(reference: &RefItemData, find: impl Fn(u32) -> Option<&'static RefItemData>, now: i64) -> Vec<Boost> {
    if let Some(look) = look::effect(reference, now) {
        return vec![look];
    }
    if let Some(t)=tickets::get(reference.common.ref_id){
        return vec![Boost{kind:t.kind, budget:Default::default(),item:reference.common.ref_id,
            percent:t.xp.max(t.sp).max(1),refills:0,until:now+t.period}];
    }
    let boost = |kind, item: &RefItemData| {
        let (seconds, percent) = (item.params[0], item.params[2]);
        (seconds > 0 && percent > 0).then(|| Boost {
            budget:Default::default(),
            kind,
            item: item.common.ref_id,
            percent: percent as u32,
            refills: u8::from(kind == Kind::Berserk && reference.common.type_id == PACKAGE),
            until: now + seconds as i64 * 1000,
        })
    };
    let effect = |item: &RefItemData| match &(item.params[1] as u32).to_be_bytes() {
        b"peru" => boost(Kind::Experience, item),
        b"psru" | b"seru" => boost(Kind::SkillExperience, item),
        b"\0pht" => boost(Kind::Berserk, item),
        _ => None,
    };
    let found: Vec<_> = match reference.common.type_id {
        BOOSTER => {
            let kinds: &[Kind] = match reference.params[1] {
                1 => &[Kind::Experience],
                2 => &[Kind::SkillExperience],
                3 => &[Kind::Experience, Kind::SkillExperience],
                _ => &[],
            };
            kinds.iter().map(|&kind| boost(kind, reference)).collect()
        },
        EFFECT => vec![effect(reference)],
        PACKAGE => PACKAGES
            .iter()
            .find(|(package, _)| *package == reference.common.ref_id)
            .map_or_else(Vec::new, |(_, parts)| parts.iter().map(|&part| find(part).and_then(effect)).collect()),
        _ => Vec::new(),
    };
    // A package with a part that is not understood does nothing.
    found.into_iter().collect::<Option<Vec<_>>>().unwrap_or_default()
}

fn icon(boost: &Boost, now: i64, client: &Client) {
    // A look belongs to the character, not the generic item effect list.
    if boost.kind == Kind::BerserkLook {
        return;
    }
    if let Some(reference) = WorldData::items().find_id(boost.item) {
        show(boost, reference, now, client);
    }
}

fn show(boost: &Boost, reference: &RefItemData, now: i64, client: &Client) {
    if boost.display(now, client){return}
    let left = (boost.until - now).max(0);
    let seconds = (left as u64).div_ceil(1000) as u32;
    if reference.common.type_id == BOOSTER {
        client.send(BoosterIcon::new(boost.item, seconds));
        return;
    }
    // The longer berserk has no icon of its own. The client shows the one of its package, and
    // the list behind that icon keeps an old entry until it is taken away.
    if let Some(package) = boost.package() {
        client.send(LentItemEnded { package, item: REFILL });
        if seconds > 0 {
            client.send(LentItem { package, seconds, item: REFILL, uses: boost.refills });
        }
    }
    let (item, effect) = (boost.item, reference.params[1] as u32);
    if seconds == 0 {
        client.send(ItemEffectEnded { job: 0, item, effect });
    } else {
        client.send(ItemEffectStarted { job: 0, item, effect, value: boost.percent, seconds });
    }
}

fn icons(boosts: &[Boost], now: i64, client: &Client) {
    for (index, boost) in boosts.iter().enumerate() {
        // One item can raise both, and has one icon.
        if boosts[..index].iter().all(|other| other.item != boost.item) {
            icon(boost, now, client);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) enum Reply {
    Boost { used: ItemUseResponse, boosts: Vec<Boost> },
    Rise { used: ItemUseResponse, experience: u8 },
    Refill { package: u32 },
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        match self {
            Self::Boost { used, boosts } => {
                client.send(used);
                icons(&boosts, current_unix_ms(), client);
            },
            Self::Rise { used, .. } => client.send(used),
            Self::Refill { package } => {
                client.send(UseLentItemResponse::Success { package, item: REFILL });
                client.send(CharacterPointsUpdate::berserk(5));
            },
        }
    }

    pub(in crate::game) fn reject(&self, client: &Client) {
        match self {
            Self::Refill { .. } => client.send(UseLentItemResponse::Failure { error_code: codes::BUSY }),
            _ => client.send(ItemUseResponse::Failure { error_code: codes::BUSY }),
        }
    }
}

/// The scroll is paid. The player rises as soon as the recovery sees this, with
/// so many percent of the experience that the death took.
#[derive(Component, Clone, Copy)]
pub(in crate::game) struct Risen(pub(in crate::game) u8);

/// The item data says how much of the vitality comes back and gives one number for it. That it
/// means HP alone, as for the free revival of beginners, is an assumption.
pub(in crate::game) const RISEN: RevivalEffect = RevivalEffect { vitals: Restore(0, 100, 0, 0), experience: 0, followup: None };

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw & 0x7F).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    let kind = item.reference.common.type_id;
    let ours = kind == RESURRECTION
        || !effects(item.reference, |id| WorldData::items().find_id(id), 0).is_empty();
    ours.then_some((slot, item))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

/// Whether this request names a resurrection scroll that is really in the bag.
pub(crate) fn raises_the_dead(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some_and(|(_, item)| item.reference.common.type_id == RESURRECTION)
}

/// Takes one scroll from the draft.
fn plan(
    draft: &mut Draft,
    request: &ItemUseRequest,
    level: u8,
    berserk: BerserkLevel,
    dead: bool,
    boosters: &Boosters,
    now: i64,
) -> Result<Reply, u16> {
    let (slot, item) = scroll_at(&draft.inventory, request.slot).ok_or(codes::INVALID_ITEM)?;
    let kind = item.reference.common.type_id;
    if !request.is_for(kind) || !request.extra.is_empty() {
        return Err(codes::INVALID_ITEM);
    }
    if item.reference.required_level.is_some_and(|required| required.get() > level) {
        return Err(codes::LEVEL_TOO_LOW);
    }
    if item.reference.equip_requirements.up_to.is_some_and(|limit| level > limit.get()) {
        return Err(codes::CANNOT_BE_USED);
    }
    // The client does not look at this before it asks.
    if item.reference.equip_requirements.berserk_level.is_some_and(|lowest| berserk.0 < lowest.get()) {
        return Err(codes::BERSERK_LEVEL_TOO_LOW);
    }
    let boosts = effects(item.reference, |id| WorldData::items().find_id(id), now);
    if kind == RESURRECTION {
        if !dead {
            return Err(codes::ONLY_FOR_THE_DEAD);
        }
    } else if boosters.blocks(&boosts, now) {
        return Err(codes::ALREADY_IN_USE);
    }
    draft.inventory.take_from_slot(slot, 1).map_err(|_| codes::INVALID_ITEM)?;
    let used = ItemUseResponse::Success {
        slot: request.slot & 0x7F,
        remaining_amount: draft.inventory.get_item_at(slot).map_or(0, Item::stack_size),
        type_id: request.type_id,
    };
    if kind == RESURRECTION {
        // The second number of the item, 0, 60 or 100.
        let experience = item.reference.params[2].clamp(0, 100) as u8;
        return Ok(Reply::Rise { used, experience });
    }
    draft.progress = Some(Progress::Boost(boosts.clone()));
    Ok(Reply::Boost { used, boosts })
}

fn use_scroll(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Leveled,
        Option<&BerserkLevel>,
        &Health,
        Option<&Boosters>,
        Occupied,
        Has<super::arena::Contestant>,
        Has<Risen>,
        Option<&ActiveStatusEffects>,
    )>,
    mut store: Store,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, gold, level, berserk, health, boosters, occupied, contestant, risen, status)) =
            players.get_mut(event.player)
        else {
            continue;
        };
        let Some((_, item)) = scroll_at(&bag, event.input.slot) else { continue };
        let dead = health.is_dead();
        let resurrection = item.reference.common.type_id == RESURRECTION;
        let ready = if dead && resurrection {
            player.character.state == SpawningState::Finished && !occupied.2 && !risen
        } else {
            free(player, health, occupied)
        };
        let planned = match boosters {
            Some(_) if look::effect(item.reference, 0).is_some()
                && !status.is_some_and(|state| !state.is_berserk() && !state.is_action_blocked()) => Err(codes::NOT_NOW),
            Some(_) if resurrection && contestant => Err(codes::CANNOT_BE_USED),
            Some(boosters) if ready && !bag.busy() => {
                let mut draft = Draft::new(&bag, *gold);
                {
                    let berserk = berserk.copied().unwrap_or_default();
                    plan(&mut draft, &event.input, level.current_level(), berserk, dead, boosters, current_unix_ms())
                }
                    .map(|reply| (draft, reply))
            },
            _ => Err(codes::BUSY),
        };
        match planned {
            Ok((draft, reply)) => store.submit(event.player, player, &mut bag, draft, Receipt::Scroll(reply), client),
            Err(error_code) => {
                tracing::info!(
                    character = player.character.id,
                    item = item.reference.common.ref_id,
                    slot = event.input.slot,
                    word = ?event.input.type_id,
                    code = %format_args!("{error_code:#06x}"),
                    rest = event.input.extra.len(),
                    dead,
                    "704C scroll refused"
                );
                client.send(ItemUseResponse::Failure { error_code });
            },
        }
    }
}

/// Whether the player may drink the potion of this package now.
fn refill(boosters: &Boosters, request: &UseLentItem, points: u8, now: i64) -> Result<Progress, u16> {
    let energy = boosters
        .energy(now)
        .filter(|energy| energy.package() == Some(request.package) && request.item == REFILL)
        .ok_or(codes::INVALID_ITEM)?;
    // The macro of the client asks again and again, also when none is left.
    if points >= 5 || energy.refills == 0 {
        return Err(codes::NOT_NOW);
    }
    Ok(Progress::Berserk { from: points, lent: true })
}

fn use_refill(
    mut requests: MessageReader<PlayerInputEvent<UseLentItem>>,
    mut players: Query<(
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Health,
        &ActiveStatusEffects,
        Option<&Boosters>,
        Occupied,
    )>,
    mut store: Store,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, gold, health, status, boosters, occupied)) = players.get_mut(event.player)
        else {
            continue;
        };
        let ready = free(player, health, occupied) && !bag.busy() && !status.is_action_blocked() && !status.is_berserk();
        let planned = match boosters.filter(|_| ready) {
            Some(boosters) => refill(boosters, &event.input, player.character.berserk_points, current_unix_ms()),
            None => Err(codes::BUSY),
        };
        match planned {
            Ok(progress) => {
                let mut draft = Draft::new(&bag, *gold);
                draft.progress = Some(progress);
                let reply = Reply::Refill { package: event.input.package };
                store.submit(event.player, player, &mut bag, draft, Receipt::Scroll(reply), client);
            },
            Err(error_code) => client.send(UseLentItemResponse::Failure { error_code }),
        }
    }
}

impl Boost {
    /// The item of the bag that started the longer berserk.
    fn package(&self) -> Option<u32> {
        PACKAGES.iter().find(|(_, parts)| self.kind == Kind::Berserk && **parts == [self.item]).map(|(package, _)| *package)
    }

    fn stored((kind, item, percent, refills, until, day, spent, carry, hit): Row) -> Option<Self> {
        let kind = match kind {
            1 => Kind::Experience,
            2 => Kind::SkillExperience,
            3 => Kind::Berserk,
            4 => Kind::Time,
            5 => Kind::SkillTime,
            6 => Kind::Expert,
            7 if look::duration(item as u32).is_some() => Kind::BerserkLook,
            _ => return None,
        };
        Some(Self { budget:tickets::Budget{day,spent,carry,hit},kind, item: item as u32, percent: percent as u32, refills: refills as u8, until })
    }

    /// Only a confirmed appearance change may replace a still-running row.
    pub(in crate::game) async fn write(
        &self,
        connection: &mut sqlx::PgConnection,
        character: i32,
        now: i64,
    ) -> Result<bool, sqlx::Error> {
        let written = sqlx::query(
            "INSERT INTO character_boosters AS stored(character_id, kind, item_ref_id, percent, expires_at_ms, refills)
             VALUES ($1, $2, $3, $4, $5, $7)
             ON CONFLICT(character_id, kind) DO UPDATE SET item_ref_id = EXCLUDED.item_ref_id,
             percent = EXCLUDED.percent, expires_at_ms = EXCLUDED.expires_at_ms, refills = EXCLUDED.refills,
             ticket_day=0,ticket_spent=0,ticket_carry=0,ticket_hit=0
             WHERE stored.expires_at_ms <= $6 OR $8",
        )
        .bind(character)
        .bind(self.kind as i16)
        .bind(self.item as i32)
        .bind(self.percent as i32)
        .bind(self.until)
        .bind(now)
        .bind(i16::from(self.refills))
        .bind(self.kind.replaceable())
        .execute(connection)
        .await?;
        Ok(written.rows_affected() == 1)
    }
}

/// False when the potion is not there any more. The caller fills the points up.
pub(in crate::game) async fn write_refill(
    connection: &mut sqlx::PgConnection,
    character: i32,
    now: i64,
) -> Result<bool, sqlx::Error> {
    let written = sqlx::query(
        "UPDATE character_boosters SET refills = refills - 1
         WHERE character_id = $1 AND kind = $2 AND refills > 0 AND expires_at_ms > $3",
    )
    .bind(character)
    .bind(Kind::Berserk as i16)
    .bind(now)
    .execute(connection)
    .await?;
    Ok(written.rows_affected() == 1)
}

/// Kind, item, percent, refills and the end.
type Row = (i16, i32, i32, i16, i64, i64, i64, i64, i64);

#[derive(Component)]
struct Loading(Option<Receiver<Result<Vec<Row>, sqlx::Error>>>);

fn load(
    mut waiting: Query<(Entity, &Player, Option<&mut Loading>), (With<Client>, Without<Boosters>)>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut cmd: Commands,
) {
    for (entity, player, loading) in &mut waiting {
        let Some(mut loading) = loading else {
            let (pool, character) = ((**pool).clone(), player.character.id as i32);
            // Behind every queued change, from this session or the last.
            let result = writes.enqueue(&tasks, player.user.id, async move {
                sqlx::query_as(
                    "SELECT kind, item_ref_id, percent, refills, expires_at_ms, ticket_day,ticket_spent,ticket_carry,ticket_hit FROM character_boosters WHERE character_id = $1",
                )
                .bind(character)
                .fetch_all(&pool)
                .await
            });
            cmd.entity(entity).try_insert(Loading(Some(result)));
            continue;
        };
        let Some(result) = loading.0.as_mut().map(Receiver::try_recv) else { continue };
        match result {
            Err(TryRecvError::Empty) => {},
            Ok(Ok(rows)) => {
                let now = current_unix_ms();
                let running = rows.into_iter().filter_map(Boost::stored).filter(|boost| boost.until > now).collect();
                cmd.entity(entity).try_remove::<Loading>().try_insert(Boosters { running, ..Default::default() });
            },
            // Without them every use is refused until the next login.
            failed => {
                tracing::warn!(character = player.character.id, ?failed, "Failed to load boosters");
                loading.0 = None;
            },
        }
    }
}

/// A loading screen clears the icons.
fn announce(
    mut loaded: MessageReader<PlayerInputEvent<FinishLoading>>,
    mut players: Query<(&Client, &Player, &mut Boosters)>,
) {
    for event in loaded.read() {
        if let Ok((.., mut boosters)) = players.get_mut(event.player) {
            boosters.announced = false;
        }
    }
    let now = current_unix_ms();
    for (client, player, mut boosters) in &mut players {
        if player.character.state != SpawningState::Finished {
            continue;
        }
        if !boosters.announced {
            boosters.announced = true;
            let running: Vec<_> = boosters.running.iter().filter(|boost| boost.until > now).copied().collect();
            icons(&running, now, client);
        }
        if boosters.running.iter().any(|boost| boost.until <= now) {
            let over: Vec<_> = boosters.running.extract_if(.., |boost| boost.until <= now).collect();
            icons(&over, now, client);
        }
    }
}

pub(super) fn install(app: &mut App) {
    look::install(app);
    app.add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<PlayerInputEvent<UseLentItem>>()
        .add_systems(Update, (load, use_scroll, use_refill).chain().after(super::inventory::checkout::finish))
        .add_systems(PostUpdate, (tickets::combat,tickets::maintain,announce).chain().after(super::join::load_finished));
}

#[cfg(test)]
#[path = "boosters_tests.rs"]
mod tests;
