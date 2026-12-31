//! What the quests for the berserk level (346 to 373) ask for besides hunts and deliveries: the
//! Test Arena, bells, traps, crystals and the pill. The numbers of the speeches, the items and the
//! monsters are those of the client. See docs/systems/test-arena.md for the local choices.
use super::*;
use crate::agent::state::{Dead, Moving};
use crate::comp::monster::SpawnedBy;
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition, SpawnMonster};
use crate::ext::ActionIdCounter;
use crate::game::gathering::{Gathered, Gathering, Pace};
use crate::game::ground::{Plant, Sprung};
use crate::game::hwan::BerserkLevel;
use crate::game::instance::{EnterTrial, FoeFell, TrialSurvived};
use crate::sync::{SynchronizationCollector, Update as Broadcast};
use silkroad_definitions::Region;
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::dungeon::codes::enter::UNAVAILABLE;
use silkroad_protocol::world::{BerserkLevelUpdate, GateTravelResult};
use std::collections::HashMap;

/// A speech and the answer below it.
pub(super) type Step = (u8, u8);

/// Items that come and go with the quest. None of them is an objective.
pub(super) struct Kit {
    pub(super) item: u32,
    amount: u16,
    /// Handed out with the quest, and not at the way into the Test Arena.
    on_accept: bool,
    /// Comes with the first one and is not replaced on its own.
    with: Option<(u32, u16)>,
}

struct Entry {
    first: &'static [Step],
    /// After a failure.
    again: &'static [Step],
    full: u8,
}

/// Something that monsters leave for the player to work with.
struct Supply {
    item: u32,
    monsters: &'static [u32],
    /// Only the giants among them have it.
    giants: bool,
    keep: u16,
    /// Shown when the player has all of it.
    enough: u8,
}

/// A circle on the map, by region, local x and z.
pub(super) struct Area {
    region: (u8, u8),
    x: f32,
    z: f32,
    radius: f32,
}

#[derive(Clone, Copy)]
pub(super) enum Usage {
    /// Wakes a monster next to the player.
    Summon { item: u32, monster: u32, area: &'static Area, not_here: u8 },
    /// A trap that catches one of two spirits. The first one is what the quest wants.
    Capture { item: u32, skill: u32, spirits: [u32; 2], failed: u8, full: u8, wrong_one: u8 },
    /// A trap for the Test Arena.
    Eradicate { item: u32, skill: u32 },
    Refine { item: u32, targets: &'static [u32], product: u32, wrong_target: u8 },
    Dig { item: u32, area: &'static Area, product: u32, not_here: u8, failed: u8 },
    /// Works once, in one place.
    Plant { item: u32, area: &'static Area, not_here: u8 },
    /// Finds a plant in each of these places, in this order.
    Gather { item: u32, places: &'static [(Area, u32)], not_here: u8, full: u8, failed: u8 },
    /// Works anywhere on these maps. One of the items is used up each time.
    Mine { item: u32, regions: &'static [u16], product: u32, needed: u16, not_here: u8, full: u8, failed: u8 },
    /// Leads the party to a fight. The item stays.
    Lure { item: u32, area: &'static Area, not_here: u8 },
}

/// What the foes of `instance/vault.rs` are worth.
struct Fight {
    foes: u8,
    /// Each of them counts, or only all of them together.
    each: bool,
    /// An item that turns into another one with every step.
    turns: Option<(u32, u32)>,
}

pub(super) struct Feat {
    pub(super) quest: u32,
    pub(super) kit: Option<Kit>,
    entry: Option<Entry>,
    supply: Option<Supply>,
    pub(super) usage: Option<Usage>,
    fight: Option<Fight>,
    /// The entry leads to the receiver, and nothing else has to be done.
    guides: bool,
    /// The receiver has two pages before the quest is over.
    pub(super) pill: &'static [Step],
}

/// Local choices. The client has texts for a success and a failure, but no chances.
const SPIRIT_CHANCES: [u32; 2] = [30, 40];
const DIG_CHANCE: u32 = 10;
/// Percent of the health of a captain that a Trap of Eradication takes. It kills a surgeon.
const CAPTAIN_LOSS: u64 = 5;
/// The data has no number of traps. They stack to 100 and 50.
const TRAPS: u16 = 10;
/// "You can use the Resplendent Crystals only once, so find about 20 of them."
const CRYSTALS: u16 = 20;
/// "Using the essence doesn't guarantee success in gathering the grass, so you will need sufficient
/// essence." The numbers are local choices.
const GRASS_CHANCE: u32 = 50;
const ESSENCES: u16 = 20;
/// How near the tree monster has to be, and the time before the bell wakes another ghost.
pub(super) const REACH: f32 = 200.;
const BELL_PAUSE: Duration = Duration::from_secs(60);
/// The reuse times of 23334, of 23339 and 23454, of the crystals, and of the essences and pickaxes
/// in itemdata.
const SPIRIT_TRAP_PAUSE: Duration = Duration::from_secs(60);
const ERADICATION_PAUSE: Duration = Duration::from_secs(10);
const CRYSTAL_PAUSE: Duration = Duration::from_secs(10);
const TOOL_PAUSE: Duration = Duration::from_secs(5);
/// Local choice, against a double click.
const LURE_PAUSE: Duration = Duration::from_secs(5);
/// A ghost that nobody fights goes back to sleep.
const AWAKE: Duration = Duration::from_secs(10 * 60);
const LYING: Duration = Duration::from_secs(3);

/// "Deep in the cemetery located to the southeast of Jangan" and "the ruins" of the European
/// quest: the markers of quest.txt, as near as the pixels of its map tell.
static CEMETERY: Area = Area { region: (172, 94), x: 0., z: 120., radius: 300. };
static RUINS: Area = Area { region: (71, 103), x: 0., z: 720., radius: 300. };
/// "In the southern part of Hyungno Homeland, between a collapsed stone pagoda and the standing
/// one": the two broken stone towers there. How far around them one can dig is inferred.
static PAGODAS: Area = Area { region: (157, 101), x: 667., z: 1386., radius: 950. };
/// The only gate among the objects of Cleopatra's Gate, for the European quest. Inferred.
static CLEOPATRA: Area = Area { region: (98, 101), x: 1700., z: 182., radius: 950. };

/// The gate of the Donwhang Stone Cave outside, from teleportbuilding.txt. The radius is local.
static STONE_CAVE: Area = Area { region: (148, 105), x: 1403., z: 1845., radius: 300. };
const fn peak(region: (u8, u8), x: f32, z: f32) -> Area {
    Area { region, x, z, radius: 400. }
}
/// The order of the speech, from the Brain Peak to the Tail Peak. The places are those of the seven
/// Guardrokies, which guard one peak each. How far around them the grass grows is local.
static PEAKS: [(Area, u32); 7] = [
    (peak((116, 94), 954., 1824.), 5933),
    (peak((107, 95), 1087., 341.), 5934),
    (peak((112, 93), 90., 179.), 5935),
    (peak((113, 91), 1895., 146.), 5936),
    (peak((109, 90), 1421., 3.), 5937),
    (peak((116, 87), 877., 83.), 5938),
    (peak((107, 87), 846., 227.), 5939),
];

/// quest.txt and characterdata.txt: Goat and Shaur, the tree monsters, Ishade and Hashade.
const MOUNTAIN_GOATS: &[u32] = &[3866, 3867];
const YEOHAS: &[u32] = &[1942, 1943];
const DOWBS: &[u32] = &[5860, 5862];
const ISHADES: &[u32] = &[2111, 2112];

const NOTHING: Feat = Feat { quest: 0, kit: None, entry: None, supply: None, usage: None, fight: None, guides: false, pill: &[] };
const PILL: &[Step] = &[(6, 7), (8, 9)];
const RITUAL: Entry = Entry { first: &[(3, 4)], again: &[(3, 4)], full: 8 };
const SECOND_RITUAL: Entry = Entry { full: 6, ..RITUAL };

const fn trial(quest: u32) -> Feat {
    Feat { quest, entry: Some(Entry { first: &[(4, 5)], again: &[(6, 5)], full: 0 }), ..NOTHING }
}

const fn second_trial(quest: u32, item: u32, skill: u32) -> Feat {
    Feat {
        quest,
        kit: Some(Kit { item, amount: TRAPS, on_accept: false, with: None }),
        entry: Some(Entry { first: &[(4, 5)], again: &[(7, 8), (9, 5)], full: 6 }),
        usage: Some(Usage::Eradicate { item, skill }),
        ..NOTHING
    }
}

const fn ritual(quest: u32, charm: u32, entry: Entry) -> Feat {
    Feat { quest, kit: Some(Kit { item: charm, amount: 1, on_accept: false, with: None }), entry: Some(entry), ..NOTHING }
}

const fn bell(quest: u32, area: &'static Area) -> Feat {
    Feat {
        quest,
        kit: Some(Kit { item: 23329, amount: 1, on_accept: true, with: None }),
        usage: Some(Usage::Summon { item: 23329, monster: 23475, area, not_here: 10 }),
        ..NOTHING
    }
}

const fn capture(quest: u32) -> Feat {
    Feat {
        quest,
        kit: Some(Kit { item: 23334, amount: TRAPS, on_accept: true, with: None }),
        usage: Some(Usage::Capture {
            item: 23334, skill: 30608, spirits: [23331, 23332], failed: 9, full: 11, wrong_one: 14,
        }),
        ..NOTHING
    }
}

const fn refine(quest: u32, targets: &'static [u32]) -> Feat {
    Feat {
        quest,
        supply: Some(Supply { item: 23340, monsters: MOUNTAIN_GOATS, giants: false, keep: 1, enough: 7 }),
        usage: Some(Usage::Refine { item: 23340, targets, product: 23341, wrong_target: 9 }),
        ..NOTHING
    }
}

const fn dig(quest: u32, area: &'static Area) -> Feat {
    Feat {
        quest,
        supply: Some(Supply { item: 23342, monsters: ISHADES, giants: false, keep: CRYSTALS, enough: 7 }),
        usage: Some(Usage::Dig { item: 23342, area, product: 23343, not_here: 9, failed: 10 }),
        ..NOTHING
    }
}

/// What subdues the monster of `captive_quests.rs`.
const fn tools(quest: u32, item: u32) -> Feat {
    Feat { quest, kit: Some(Kit { item, amount: captive::TOOLS, on_accept: true, with: None }), ..NOTHING }
}

/// The pickaxes break, and a day brings no more than one set of them. Both numbers are local: a set
/// is about enough for the ten stones.
const MINE_CHANCE: u32 = 50;
const PICKAXES: u16 = 20;
/// "Near the statue in the middle of the 1st level" and "the central cave on the 3rd level". The
/// second radius covers the cave. Both are local.
static STATUE: Area = Area { region: (7, 128), x: -37., z: 5608., radius: 400. };
static CENTRAL_CAVE: Area = Area { region: (5, 128), x: 0., z: 0., radius: 1000. };

/// "You can easily find Bi Young on the 3rd and 4th floor of the Qin-Shi Tomb."
const PICKAXE: Feat = Feat {
    quest: 286,
    kit: Some(Kit { item: 10556, amount: PICKAXES, on_accept: true, with: None }),
    usage: Some(Usage::Mine {
        item: 10556, regions: &[32773, 32772], product: 10557, needed: 10, not_here: 12, full: 14, failed: 13,
    }),
    ..NOTHING
};
const SHAITAN: Feat = Feat {
    quest: 141,
    kit: Some(Kit { item: 10292, amount: 1, on_accept: true, with: None }),
    entry: Some(Entry { first: &[(7, 28)], again: &[(7, 28)], full: 27 }),
    fight: Some(Fight { foes: 1, each: false, turns: None }),
    ..NOTHING
};
const TOMB_GENERALS: Feat = Feat {
    quest: 276,
    kit: Some(Kit { item: 10544, amount: 1, on_accept: true, with: Some((10542, 1)) }),
    usage: Some(Usage::Lure { item: 10544, area: &STATUE, not_here: 25 }),
    fight: Some(Fight { foes: 4, each: false, turns: Some((10542, 10543)) }),
    ..NOTHING
};
const SNAKE_GENERALS: Feat = Feat {
    quest: 287,
    kit: Some(Kit { item: 10561, amount: 1, on_accept: true, with: Some((10558, 4)) }),
    usage: Some(Usage::Lure { item: 10561, area: &CENTRAL_CAVE, not_here: 23 }),
    fight: Some(Fight { foes: 4, each: true, turns: Some((10558, 10559)) }),
    ..NOTHING
};
const GUARDIANS: Feat = Feat {
    quest: 294,
    entry: Some(Entry { first: &[(27, 28)], again: &[(27, 28)], full: 0 }),
    fight: Some(Fight { foes: 4, each: true, turns: None }),
    ..NOTHING
};

/// The scenes of `instance/scene.rs` and the last fight of the White Viper story. The end of a scene
/// counts as one foe.
const SCENE: Fight = Fight { foes: 1, each: false, turns: None };
const fn flame_sprite(quest: u32, first: &'static [Step], again: &'static [Step]) -> Feat {
    Feat { quest, entry: Some(Entry { first, again, full: 0 }), fight: Some(SCENE), ..NOTHING }
}
const LETTER: Feat = Feat { entry: Some(Entry { first: &[(5, 3)], again: &[(5, 3)], full: 0 }), guides: true, quest: 307, ..NOTHING };
/// Taken in the scene of 307.
const ESCAPE: Feat = Feat { quest: 308, fight: Some(SCENE), ..NOTHING };
const VIPER_BLOOD: Feat = Feat {
    quest: 311,
    entry: Some(Entry { first: &[(24, 23)], again: &[(24, 23)], full: 5 }),
    fight: Some(Fight { foes: 3, each: false, turns: Some((0, 10579)) }),
    ..NOTHING
};

const FLAG: Feat = Feat {
    quest: 418,
    kit: Some(Kit { item: 24638, amount: 1, on_accept: true, with: None }),
    usage: Some(Usage::Plant { item: 24638, area: &STONE_CAVE, not_here: 23 }),
    ..NOTHING
};

const RAINBOW: Feat = Feat {
    quest: 140,
    supply: Some(Supply { item: 5940, monsters: &[3874], giants: true, keep: ESSENCES, enough: 14 }),
    usage: Some(Usage::Gather { item: 5940, places: &PEAKS, not_here: 17, full: 16, failed: 18 }),
    ..NOTHING
};

const fn pill(quest: u32) -> Feat {
    Feat { quest, pill: PILL, ..NOTHING }
}

pub(super) static FEATS: [Feat; 35] = [
    tools(131, 5924),
    RAINBOW,
    SHAITAN,
    tools(265, 10525),
    TOMB_GENERALS,
    PICKAXE,
    SNAKE_GENERALS,
    GUARDIANS,
    tools(298, 10568),
    flame_sprite(304, &[(15, 3)], &[(15, 3)]),
    LETTER,
    ESCAPE,
    // WalYoung, the player and Leebaek. After a failure only the end of it.
    flame_sprite(310, &[(2, 3), (4, 5), (6, 7), (8, 0)], &[(8, 0)]),
    VIPER_BLOOD,
    trial(346),
    bell(349, &CEMETERY),
    capture(351),
    ritual(352, 23335, RITUAL),
    pill(353),
    second_trial(354, 23339, 30609),
    refine(356, YEOHAS),
    dig(357, &PAGODAS),
    ritual(358, 23344, SECOND_RITUAL),
    pill(359),
    trial(360),
    bell(363, &RUINS),
    capture(365),
    ritual(366, 23338, RITUAL),
    pill(367),
    second_trial(368, 23454, 30610),
    refine(370, DOWBS),
    dig(371, &CLEOPATRA),
    ritual(372, 23346, SECOND_RITUAL),
    pill(373),
    FLAG,
];

pub(super) fn of(quest: u32) -> Option<&'static Feat> {
    FEATS.iter().find(|feat| feat.quest == quest)
}

/// The berserk level that this quest gives, from column 16 of refquestreward.txt. 0 for the others.
pub(super) fn level_of(quest: u32) -> u8 {
    more::BERSERK_LEVELS.iter().find(|(id, _)| *id == quest).map_or(0, |&(_, level)| level)
}

impl Usage {
    pub(super) fn item(&self) -> u32 {
        match *self {
            Self::Summon { item, .. } | Self::Capture { item, .. } | Self::Eradicate { item, .. }
            | Self::Refine { item, .. } | Self::Dig { item, .. } | Self::Plant { item, .. } | Self::Gather { item, .. }
            | Self::Mine { item, .. } | Self::Lure { item, .. } => item,
        }
    }

    fn skill(&self) -> Option<u32> {
        match *self {
            Self::Capture { skill, .. } | Self::Eradicate { skill, .. } => Some(skill),
            _ => None,
        }
    }

    pub(super) fn pause(&self) -> Duration {
        match self {
            Self::Summon { .. } => BELL_PAUSE,
            Self::Capture { .. } => SPIRIT_TRAP_PAUSE,
            Self::Eradicate { .. } => ERADICATION_PAUSE,
            Self::Refine { .. } | Self::Plant { .. } => Duration::ZERO,
            Self::Lure { .. } => LURE_PAUSE,
            Self::Dig { .. } => CRYSTAL_PAUSE,
            Self::Gather { .. } | Self::Mine { .. } => TOOL_PAUSE,
        }
    }

    /// Takes a while and can fail in the words of the quest. See `gathering.rs`.
    pub(super) fn gathers(&self) -> bool {
        matches!(self, Self::Dig { .. } | Self::Gather { .. } | Self::Mine { .. })
    }
}

impl Feat {
    /// Nothing is left to do but to see the receiver.
    pub(super) fn delivers(&self) -> bool {
        !self.pill.is_empty() || self.guides
    }

    /// The giver leads this player to the receiver.
    pub(super) fn shows_the_way(&self, journal: &QuestJournal) -> bool {
        self.guides && journal.meets_shinmoo()
    }

    /// The speeches of the giver while the quest is open, if there is something to ask for.
    pub(super) fn steps(&self, failed: bool) -> Option<&'static [Step]> {
        match (&self.entry, &self.usage) {
            (Some(entry), _) => Some(if failed { entry.again } else { entry.first }),
            // "Need more traps?" 0 is the plain "OK".
            (None, Some(Usage::Capture { .. })) => Some(&[(4, 0)]),
            _ => None,
        }
    }

    /// What does not count for the objective and goes away with the quest.
    pub(super) fn loose_items(&self) -> impl Iterator<Item = u32> + '_ {
        let second_spirit = match self.usage {
            Some(Usage::Capture { spirits, .. }) => Some(spirits[1]),
            _ => None,
        };
        let with = self.kit.iter().filter_map(|kit| kit.with).map(|with| with.0);
        self.kit.iter().map(|kit| kit.item).chain(with).chain(self.supply.iter().map(|supply| supply.item)).chain(second_spirit)
    }

    pub(super) fn equips_at_the_start(&self) -> bool {
        self.kit.as_ref().is_some_and(|kit| kit.on_accept)
    }

    fn exists(&self) -> bool {
        self.loose_items().all(|id| quest_item(id, 1).is_some())
    }

    /// The bag with the kit filled up again. None without room for it.
    pub(super) fn equip(&self, bag: &mut Inventory) -> Option<()> {
        let Some(kit) = &self.kit else { return Some(()) };
        // What the first ones have turned into does not come back.
        let with = kit.with.filter(|_| held(bag, kit.item) == 0);
        for (item, amount) in [Some((kit.item, kit.amount)), with].into_iter().flatten() {
            for _ in held(bag, item)..u32::from(amount) {
                bag.add_item(quest_item(item, 1)?)?;
            }
        }
        Some(())
    }
}

pub(super) fn exist(quest: u32) -> bool {
    of(quest).is_none_or(Feat::exists)
}

/// The traps have the type of an ordinary trap and not that of a quest item.
pub(super) fn is_trap(item: u32) -> bool {
    FEATS.iter().filter_map(|feat| feat.usage.as_ref()).any(|usage| usage.skill().is_some() && usage.item() == item)
}

pub(super) fn held(bag: &Inventory, id: u32) -> u32 {
    bag.items().filter(|(_, item)| item.reference.ref_id() == id).map(|(_, item)| u32::from(item.stack_size())).sum()
}

impl Area {
    fn holds(&self, place: &Position) -> bool {
        let region = Region::from_xy(self.region.0, self.region.1);
        let middle = LocalPosition(region, Vector3::new(self.x, 0., self.z)).to_global().to_location();
        place.copy_number() == 0 && middle.0.distance2(place.location().0) <= self.radius.powi(2)
    }
}

/// Happens after the change was stored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Follow {
    Enter(u32),
    Rank(u8),
    Plant(u32),
    Notice(u32, u8),
    /// The next page of the conversation.
    Say(u32, u8),
    Capture(u32),
}

/// The answer to "Enter the Test Arena" or to a request for more traps.
pub(super) fn asked(
    rule: &StarterQuest, player: &QuestPlayerItem<'_, '_>, session: &mut QuestSession, bag: &mut PlayerInventory,
    writes: &mut QuestWrites,
) -> Option<u8> {
    let feat = of(rule.id())?;
    let enters = feat.entry.is_some().then_some(Follow::Enter(rule.id()));
    if rule.closed && enters.is_some() {
        player.client.send(GateTravelResult::Failure { code: UNAVAILABLE });
        return None;
    }
    if bag.busy() {
        return None;
    }
    if enters.is_none() && feat.kit.as_ref().is_some_and(|kit| held(bag, kit.item) > 0) {
        // "I have no spare traps."
        return Some(5);
    }
    let mut next = bag.preview();
    if feat.equip(&mut next).is_none() {
        return Some(feat.entry.as_ref().map_or(rule.more?.lines.full, |entry| entry.full));
    }
    let plan = InventoryPlan::new(bag, next, None);
    if plan.slots.is_empty() {
        session.follow.extend(enters);
        return None;
    }
    let write = writes.transition_inventory(
        player.player, rule.id(), QuestTransition::Exchange, bag, plan, None, QuestTerms::default(),
    )?;
    session.pending.push_back(QuestWrite { follow: enters, ..write });
    None
}

pub(crate) fn follow_up(
    mut players: Query<
        (Entity, &Client, &GameEntity, &mut QuestSession, Option<&mut BerserkLevel>), Without<Recovery>,
    >,
    rules: Res<StarterQuests>,
    collector: Res<SynchronizationCollector>,
    mut entering: MessageWriter<EnterTrial>,
    mut plants: MessageWriter<Plant>,
    mut captured: MessageWriter<captive::Captured>,
) {
    for (player, client, object, mut session, mut level) in &mut players {
        if session.follow.is_empty() {
            continue;
        }
        for follow in std::mem::take(&mut session.follow) {
            match follow {
                Follow::Enter(quest) => {
                    entering.write(EnterTrial { player, quest });
                },
                Follow::Rank(rank) => {
                    let Some(level) = level.as_mut().filter(|level| level.0 < rank) else { continue };
                    level.0 = rank;
                    let update = BerserkLevelUpdate { unique_id: object.unique_id, level: rank };
                    collector.send_update(Broadcast::update_all(player, update));
                },
                #[cfg(test)]
                Follow::Plant(_) if !WorldData::loaded() => {},
                Follow::Plant(skill) => {
                    if let Some(skill) = WorldData::skills().find_id(skill) {
                        plants.write(Plant { planter: EntityReference(player, *object), skill });
                    }
                },
                Follow::Say(quest, line) => {
                    if let Some(rule) = rules.by_id(quest) {
                        message(client, rule.line(line));
                    }
                },
                Follow::Capture(quest) => {
                    captured.write(captive::Captured { player, quest });
                },
                Follow::Notice(quest, line) => {
                    if let Some(rule) = rules.by_id(quest) {
                        client.send(QuestNotice { text_key: rule.line(line) });
                    }
                },
            }
        }
    }
}

fn used_item(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw & 0x7F).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    let ours = |usage: &Usage| usage.item() == item.reference.ref_id();
    FEATS.iter().any(|feat| feat.usage.as_ref().is_some_and(ours)).then_some((slot, item))
}

/// The item use belongs to a quest and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    let tool = || {
        let slot = bag.slot_from_raw(request.slot & 0x7F).ok()?;
        bag.get_item_at(slot).map(|item| captive::is_tool(item.reference.ref_id()))
    };
    used_item(bag, request.slot).is_some() || tool() == Some(true)
}

// The same numbers as for every other item.
pub(super) const INVALID_ITEM: u16 = 0x1803;
pub(super) const BUSY: u16 = 0x181E;
pub(super) const CANNOT_BE_USED: u16 = 0x183E;

pub(crate) fn use_item(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    (mut gathered, pace, mut commands): (MessageReader<Gathered>, Option<Res<Pace>>, Commands),
    mut players: Query<(QuestPlayer, &mut QuestSession, &mut PlayerInventory, (Has<Gathering>, Has<Moving>)), Without<Recovery>>,
    monsters: Query<(&GameEntity, &Position, &Health), With<Monster>>,
    ghosts: Query<&SpawnedBy, (With<Monster>, Without<Dead>)>,
    left: Query<&Drop>,
    rules: Res<StarterQuests>,
    time: Res<Time<Real>>,
    // By character, so that a new login does not end them.
    mut pauses: Local<HashMap<(u32, u32), Duration>>,
    mut writes: QuestWrites,
    mut spawns: MessageWriter<SpawnMonster>,
) {
    let now = time.elapsed();
    let mut begun = Vec::new();
    // Whatever was gathered goes through all of the checks once more.
    let finished = gathered.read().map(|bar| (&bar.request, Some(bar)));
    for (event, bar) in finished.chain(requests.read().map(|event| (event, None))) {
        let Ok((player, mut session, mut bag, (gathering, moving))) = players.get_mut(event.player) else { continue };
        let Some((slot, item)) = used_item(&bag, event.input.slot) else { continue };
        let id = item.reference.ref_id();
        // The slot and the client's type bytes can match a different quest tool.
        // The original use was acknowledged at start. Never use the replacement.
        if bar.is_some_and(|b| b.item != id) {
            continue;
        }
        let done = bar.is_some();
        let character = player.player.character.id;
        let fail = |error_code| player.client.send(ItemUseResponse::Failure { error_code });
        pauses.retain(|_, until| *until > now);
        let open = player.journal.quests.values().filter(|row| row.state == QuestState::Hunting).find_map(|row| {
            let usage = of(row.id)?.usage.filter(|usage| usage.item() == id)?;
            if bar.is_some_and(|b| b.quest != row.id || !usage.gathers()) {
                return None;
            }
            let index = row.objective_counts.iter().position(|&count| count == 0).unwrap_or(row.objective_counts.len());
            Some((rules.by_id(row.id)?, usage, index))
        });
        let Some((rule, usage, index)) = open.filter(|_| event.input.is_for(item.reference.common.type_id)) else {
            fail(INVALID_ITEM);
            continue;
        };
        if player.player.character.state != SpawningState::Finished || player.health.is_dead() || bag.busy()
            || session.busy() || gathering || begun.contains(&event.player) || (!done && pauses.contains_key(&(character, id)))
        {
            fail(BUSY);
            continue;
        }
        // One ghost at a time, until the player has what it left behind.
        if matches!(usage, Usage::Summon { .. })
            && (ghosts.iter().any(|by| matches!(by, SpawnedBy::Quest(owner) if *owner == character))
                || left.iter().any(|drop| drop.quest_id == Some(rule.id()) && drop.owner_character == Some(character)))
        {
            fail(BUSY);
            continue;
        }
        let place = player.position;
        // What makes the use impossible here, with the words of the quest.
        let refused = match usage {
            Usage::Summon { area, not_here, .. } | Usage::Dig { area, not_here, .. } | Usage::Plant { area, not_here, .. }
            | Usage::Lure { area, not_here, .. } => {
                (!area.holds(place)).then_some(Some(not_here))
            },
            Usage::Gather { places, not_here, .. } => {
                (!places.get(index).is_some_and(|(area, _)| area.holds(place))).then_some(Some(not_here))
            },
            Usage::Mine { regions, not_here, .. } => {
                let here = place.copy_number() == 0 && regions.contains(&place.position().region().id());
                (!here).then_some(Some(not_here))
            },
            Usage::Refine { targets, wrong_target, .. } => {
                let aimed = player.target.and_then(|target| monsters.get(target.entity()).ok());
                let fits = aimed.is_some_and(|(body, there, health)| {
                    targets.contains(&body.ref_id) && !health.is_dead() && place.gap_to(there) < REACH * REACH
                });
                (!fits).then_some(Some(wrong_target))
            },
            Usage::Capture { .. } => (place.copy_number() != 0).then_some(None),
            Usage::Eradicate { .. } => (place.copy_number() == 0).then_some(None),
        };
        if let Some(line) = refused {
            fail(CANNOT_BE_USED);
            if let Some(line) = line {
                player.client.send(QuestNotice { text_key: rule.line(line) });
            }
            continue;
        }
        let answer = |remaining_amount| ItemUseResponse::Success {
            slot: event.input.slot & 0x7F, remaining_amount, type_id: event.input.type_id,
        };
        if let Usage::Summon { monster, .. } = usage {
            // The bell stays. Nothing has to be stored.
            pauses.insert((character, id), now + usage.pause());
            player.client.send(answer(item.stack_size()));
            let mut location = place.location();
            location.0.x += 30.;
            spawns.write(SpawnMonster {
                ref_id: monster, location, beside: Some(*place), spawner: Some(SpawnedBy::Quest(character)), rarity: None,
            });
            continue;
        }
        if let Some(pace) = pace.as_deref().filter(|_| usage.gathers() && !done) {
            // It takes somebody who stands still.
            if moving {
                fail(BUSY);
                continue;
            }
            // Nothing is used up before the bar is full.
            pauses.insert((character, id), now + usage.pause());
            player.client.send(answer(item.stack_size()));
            begun.push(event.player);
            commands.entity(event.player).try_insert(pace.begin(rule.id(), id, event.input.clone(), &player, now));
            continue;
        }
        if matches!(usage, Usage::Lure { .. }) {
            // `instance/vault.rs` looks at the party and says why it cannot begin.
            pauses.insert((character, id), now + usage.pause());
            player.client.send(answer(item.stack_size()));
            session.follow.push(Follow::Enter(rule.id()));
            continue;
        }
        let mut next = bag.preview();
        if next.take_from_slot(slot, 1).is_err() {
            fail(INVALID_ITEM);
            continue;
        }
        let left = next.get_item_at(slot).map_or(0, Item::stack_size);
        let product = match usage {
            Usage::Refine { product, .. } => Some(product),
            Usage::Dig { product, .. } => (rand::rng().random_range(0..100) < DIG_CHANCE).then_some(product),
            Usage::Mine { product, .. } => (rand::rng().random_range(0..100) < MINE_CHANCE).then_some(product),
            Usage::Gather { places, .. } => {
                places.get(index).filter(|_| rand::rng().random_range(0..100) < GRASS_CHANCE).map(|place| place.1)
            },
            _ => None,
        };
        if let Some(product) = product {
            if quest_item(product, 1).and_then(|product| next.add_item(product)).is_none() {
                fail(CANNOT_BE_USED);
                match usage {
                    Usage::Gather { full, .. } | Usage::Mine { full, .. } => player.client.send(QuestNotice { text_key: rule.line(full) }),
                    _ => player.client.send(InventoryOperationResult::Failure(InventoryOperationError::InventoryFull)),
                }
                continue;
            }
        }
        let action = match product {
            Some(_) if matches!(usage, Usage::Gather { .. }) => {
                QuestTransition::Collect { index: index as u8, needed: 1, total: rule.total() }
            },
            None if matches!(usage, Usage::Plant { .. }) => QuestTransition::Collect { index: 0, needed: 1, total: 1 },
            Some(_) => {
                let needed = if let Usage::Mine { needed, .. } = usage { needed } else { 1 };
                QuestTransition::Collect { index: 0, needed, total: needed }
            },
            None => QuestTransition::Exchange,
        };
        let follow = match usage {
            Usage::Dig { failed, .. } | Usage::Gather { failed, .. } | Usage::Mine { failed, .. } if product.is_none() => Some(Follow::Notice(rule.id(), failed)),
            _ => usage.skill().map(Follow::Plant),
        };
        let plan = InventoryPlan::new(&bag, next, None);
        let write = writes.transition_inventory(
            player.player, rule.id(), action, &mut bag, plan, None, QuestTerms::default(),
        );
        let Some(write) = write else {
            fail(BUSY);
            continue;
        };
        if !done {
            pauses.insert((character, id), now + usage.pause());
        }
        // The client has had its answer when the bar began.
        session.pending.push_back(QuestWrite { follow, used: (!done).then(|| answer(left)), ..write });
    }
}

/// Somebody stepped into the trap of a quest.
pub(crate) fn spring_traps(
    mut sprung: MessageReader<Sprung>,
    mut players: Query<(&Player, &Client, &QuestJournal, &mut QuestSession, &mut PlayerInventory), Without<Recovery>>,
    mut victims: Query<&mut Health, With<Monster>>,
    rules: Res<StarterQuests>,
    mut writes: QuestWrites,
    ids: Res<ActionIdCounter>,
    time: Res<Time<Real>>,
    mut damage: MessageWriter<DamageReceiveEvent>,
    mut commands: Commands,
) {
    for event in sprung.read() {
        let Ok((player, client, journal, mut session, mut bag)) = players.get_mut(event.planter.0) else { continue };
        let open = journal.quests.values().filter(|row| row.state == QuestState::Hunting).find_map(|row| {
            let usage = of(row.id)?.usage.filter(|usage| usage.skill() == Some(event.skill.ref_id))?;
            Some((rules.by_id(row.id)?, usage))
        });
        let (Some((rule, usage)), Ok(mut health)) = (open, victims.get_mut(event.victim.0)) else { continue };
        if health.is_dead() {
            continue;
        }
        let tell = |line| client.send(QuestNotice { text_key: rule.line(line) });
        match usage {
            Usage::Eradicate { .. } => {
                let captain = event.first;
                let share = if captain { u64::from(health.max_health) * CAPTAIN_LOSS / 100 } else { health.max_health.into() };
                damage.write(DamageReceiveEvent {
                    primary: event.victim,
                    source: event.planter,
                    target: event.victim,
                    attack: SkillDefinition {
                        origin: DamageOrigin::Effect, skill: event.skill, instance: ids.next(), prepared: false,
                    },
                    hits: vec![DamageHitInstance {
                        amount: share.max(1) as u32, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
                    }],
                    threat_pct: 100,
                });
            },
            Usage::Capture { spirits, failed, full, wrong_one, .. } => {
                let roll = rand::rng().random_range(0..100);
                let caught = if roll < SPIRIT_CHANCES[0] { Some(0) }
                    else if roll < SPIRIT_CHANCES[0] + SPIRIT_CHANCES[1] { Some(1) }
                    else { None };
                let Some(caught) = caught.filter(|_| !bag.busy() && !session.busy()) else {
                    tell(failed);
                    continue;
                };
                let mut next = bag.preview();
                if quest_item(spirits[caught], 1).and_then(|spirit| next.add_item(spirit)).is_none() {
                    tell(full);
                    continue;
                }
                let plan = InventoryPlan::new(&bag, next, None);
                let (action, follow) = if caught == 0 {
                    (QuestTransition::Collect { index: 0, needed: 1, total: 1 }, None)
                } else {
                    (QuestTransition::Exchange, Some(Follow::Notice(rule.id(), wrong_one)))
                };
                let write = writes.transition_inventory(
                    player, rule.id(), action, &mut bag, plan, None, QuestTerms::default(),
                );
                if let Some(write) = write {
                    session.pending.push_back(QuestWrite { follow, ..write });
                    // Its spirit is in the trap. It leaves nothing behind, and a hit that is still on its
                    // way or a second trap finds nobody alive.
                    let rest = health.current_health;
                    health.reduce(rest);
                    commands.entity(event.victim.0).try_insert((Dead, Leaves(time.elapsed() + LYING)));
                }
            },
            _ => {},
        }
    }
}

pub(crate) fn credit_survivors(
    mut survivors: MessageReader<TrialSurvived>,
    mut players: Query<(&Player, &QuestJournal, &mut QuestSession), Without<Recovery>>,
    mut writes: QuestWrites,
) {
    for event in survivors.read() {
        let Ok((player, journal, mut session)) = players.get_mut(event.player) else { continue };
        if journal.state(event.quest) == Some(QuestState::Hunting) {
            let credit = QuestTransition::CreditKill { index: 0, needed: 1, total: 1 };
            session.pending.push_back(writes.transition(player, event.quest, credit, QuestTerms::default()));
        }
    }
}

/// The foes of a quest fight count for everybody in it, also for the dead.
pub(crate) fn credit_fights(
    mut fallen: MessageReader<FoeFell>,
    mut players: Query<(&Player, &Client, &QuestJournal, &mut QuestSession, &mut PlayerInventory)>,
    rules: Res<StarterQuests>,
    // What could not be stored yet, and whether the player knows why.
    mut owed: Local<Vec<(FoeFell, bool)>>,
    mut writes: QuestWrites,
) {
    owed.extend(fallen.read().map(|fell| (*fell, false)));
    owed.retain_mut(|(fell, told)| {
        let Ok((player, client, journal, mut session, mut bag)) = players.get_mut(fell.player) else { return false };
        let Some((rule, fight)) = rules.by_id(fell.quest).zip(of(fell.quest).and_then(|feat| feat.fight.as_ref())) else {
            return false;
        };
        let Some(row) = journal.quests.get(&fell.quest).filter(|row| row.state == QuestState::Hunting) else { return false };
        // The foes fall in one order, so an earlier fight cannot count twice.
        let step = if fight.each { fell.number } else { 0 };
        let last = fell.number + 1 == fight.foes;
        if !fight.each && !last || rule.count(row, 0) > step.into() {
            return false;
        }
        if session.busy() || bag.busy() {
            return true;
        }
        let needed = rule.total();
        let Some((from, to)) = fight.turns else {
            let credit = QuestTransition::CreditKill { index: 0, needed, total: needed };
            session.pending.push_back(writes.transition(player, fell.quest, credit, QuestTerms::default()));
            return false;
        };
        let mut next = bag.preview();
        let slot = next.items().find(|(_, item)| item.reference.ref_id() == from).map(|(slot, _)| slot);
        let taken = slot.is_none_or(|slot| next.take_from_slot(slot, 1).is_ok());
        if !taken || quest_item(to, 1).and_then(|item| next.add_item(item)).is_none() {
            if !std::mem::replace(told, true) {
                client.send(InventoryOperationResult::Failure(InventoryOperationError::InventoryFull));
            }
            return true;
        }
        let plan = InventoryPlan::new(&bag, next, None);
        let action = QuestTransition::Collect { index: 0, needed, total: needed };
        let write = writes.transition_inventory(player, fell.quest, action, &mut bag, plan, None, QuestTerms::default());
        let stored = write.is_some();
        session.pending.extend(write);
        !stored
    });
}

/// Monsters leave the supplies for whoever killed them.
pub(crate) fn drop_supplies(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(&GameEntity, &Position, &Monster)>,
    players: Query<(&GameEntity, &QuestJournal, &PlayerInventory), Without<Recovery>>,
    rules: Res<StarterQuests>,
    mut drops: MessageWriter<SpawnDrop>,
) {
    for death in deaths.read() {
        let Some(killer) = death.killer else { continue };
        let (Ok((body, place, monster)), Ok((actor, journal, bag))) = (monsters.get(death.died.0), players.get(killer.0))
        else {
            continue;
        };
        if *actor != killer.1 || *body != death.died.1 {
            continue;
        }
        for feat in FEATS.iter().filter(|feat| journal.state(feat.quest) == Some(QuestState::Hunting)) {
            let Some(supply) = feat.supply.as_ref().filter(|supply| supply.monsters.contains(&body.ref_id)) else { continue };
            if supply.giants && monster.rarity.kind() != EntityRarityType::Giant {
                continue;
            }
            if rules.by_id(feat.quest).is_none() || held(bag, supply.item) >= supply.keep.into() {
                continue;
            }
            if let Some(item) = quest_item(supply.item, 1) {
                drops.write(SpawnDrop {
                    shared_party: None,
                    item,
                    origin: *place,
                    fallback_y: place.position().y,
                    owner: Some(killer),
                    quest_id: Some(feat.quest),
                    trader: None,
                });
            }
        }
    }
}

/// How a supply is picked up. None if this item is not one or the player has enough of it.
pub(super) fn pick_up(quest: u32, item: u32, bag: &Inventory) -> Option<(QuestTransition, Option<Follow>)> {
    let supply = of(quest)?.supply.as_ref().filter(|supply| supply.item == item)?;
    let count = held(bag, item) + 1;
    let keep = u32::from(supply.keep);
    (count <= keep)
        .then(|| (QuestTransition::Exchange, (count == keep).then_some(Follow::Notice(quest, supply.enough))))
}

/// A tombstone ghost that a bell woke, or a monster that lost its spirit. It goes at this time.
#[derive(Component)]
pub(crate) struct Leaves(Duration);

/// For a monster that is caught. It leaves nothing behind.
pub(super) fn taken_away(now: Duration) -> impl Bundle {
    (Dead, Leaves(now))
}

pub(crate) fn send_away(
    time: Res<Time<Real>>,
    new: Query<(Entity, &SpawnedBy), Added<Monster>>,
    leaving: Query<(Entity, &Leaves)>,
    mut commands: Commands,
) {
    for (entity, _) in new.iter().filter(|(_, by)| matches!(by, SpawnedBy::Quest(_))) {
        commands.entity(entity).try_insert(Leaves(time.elapsed() + AWAKE));
    }
    for (entity, _) in leaving.iter().filter(|(_, leaves)| time.elapsed() >= leaves.0) {
        commands.entity(entity).try_despawn();
    }
}

impl QuestJournal {
    /// ShinMoo waits for the letter of 307, and then for the end of the escape in 308. "Start again
    /// from the 'To the Flame Sprite' quest."
    pub(crate) fn meets_shinmoo(&self) -> bool {
        self.state(307) == Some(QuestState::Ready) || self.done(307) && !self.done(308)
    }
}

impl StarterQuests {
    /// Without the Test Arena nobody can begin the quests for the berserk level, and the later
    /// ones that need them stay locked. Whoever has one can still give it up, which takes the
    /// items back, or finish it if it does not lead into the arena.
    pub(crate) fn close_test_arena(&mut self) {
        for quest in self.0.iter_mut().filter(|quest| (346..=373).contains(&quest.id())) {
            quest.closed = true;
        }
    }

    /// The same for the quests that lead to a fight or a scene in a map of its own.
    pub(crate) fn close_quest_fights(&mut self) {
        for quest in self.0.iter_mut().filter(|quest| of(quest.id()).is_some_and(|feat| feat.fight.is_some() || feat.guides)) {
            quest.closed = true;
        }
    }

    /// The same for the quests that ask for a full collection book.
    pub(crate) fn close_collections(&mut self) {
        let collects = |quest: &StarterQuest| matches!(quest.more.and_then(|more| more.deed), Some(more::Deed::Collection(_)));
        for quest in self.0.iter_mut().filter(|quest| collects(quest)) {
            quest.closed = true;
        }
    }

    /// The same for the quests of the Egypt temple.
    pub(crate) fn close_temple(&mut self) {
        for quest in self.0.iter_mut().filter(|quest| more::of_temple(quest.id())) {
            quest.closed = true;
        }
    }
}
