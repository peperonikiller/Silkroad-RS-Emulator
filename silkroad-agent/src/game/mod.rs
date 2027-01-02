use crate::agent::AgentSet;
use crate::chat::ChatPlugin;

use crate::comp::mastery::MasteryKnowledge;
use crate::comp::skill::{Hotbar, SkillBook};
use crate::event::{DamageReceiveEvent, EntityDeath, PlayerLevelUp, SpawnMonster, UniqueKilledEvent};
use crate::ext::ActionIdCounter;
use crate::game::action::handle_action;
use crate::game::combat_stats::sync_combat_stats_on_change;
use crate::game::damage::{attack_player, handle_damage, handle_monster_death};
mod credit;
pub(crate) mod target_limit;
use crate::game::status::tick_status_and_buffs;
use crate::game::daylight::{advance_daylight, DaylightCycle};
use crate::game::drop::{create_drops, tick_drop, SpawnDrop};
use crate::game::exp::{
    distribute_experience, receive_experience, reset_health_mana_on_level, update_max_hp_mp_on_stat_change,
    ReceiveExperienceEvent,
};
use crate::game::hotbar::update_hotbar;
use crate::game::inventory::{
    expire_flower_buffs, expire_speed_drugs, handle_inventory_input, handle_item_use_input,
    handle_repair_input, tick_pending_return_scrolls,
};
use crate::game::join::{finish_speed_drug_restore, load_finished};
use crate::game::logout::{handle_logout, note_combat, tick_logout, Combats};
use crate::game::magic_pop::handle_magic_pop_play;
use crate::game::mastery::{handle_mastery_levelup, learn_skill};
use crate::game::movement::movement_monster;
use crate::game::player_activity::{update_player_activity, PlayerActivity};
use crate::game::spawn::do_spawn_mobs;
use crate::game::stats::{increase_stats_int, increase_stats_str};
use crate::game::target::{deselect_despawned, open_npc_shop, player_update_target};
use crate::game::unique::{setup_unique_timers, unique_killed, unique_minion_waves, unique_spawned, update_timers};
use crate::game::visibility::{clear_visibility, player_visibility_update, visibility_update};
use crate::persistence::AppPersistanceExt;
use crate::sync::SynchronizationStage;
use bevy::prelude::*;
use exp::LevelUpEvent;

mod action;
pub(crate) mod announcements;
pub(crate) mod companions;
pub(crate) mod cures;
pub(crate) mod jobs;
pub(crate) mod alchemy;
pub(crate) mod arena;
pub(crate) mod attendance;
pub(crate) mod avatars;
pub(crate) mod attack;
pub(crate) mod arrival;
pub(crate) mod chest;
pub(crate) mod collection;
pub(crate) mod combat_stats;
pub(crate) mod community;
mod damage;
pub(crate) mod consignment;
pub(crate) mod daylight;
pub(crate) mod block_list;
mod friends;
pub(crate) mod guild_storage;
pub(crate) mod social;
pub(crate) mod death;
pub(crate) mod drop;
pub(crate) mod exp;
pub(crate) mod events;
pub(crate) mod boosters;
pub(crate) mod hwan;
mod hotbar;
mod last_page;
pub(crate) mod devil;
mod equipment;
pub(crate) mod inventory;
pub(crate) mod reverse;
pub(crate) mod item_chest;
mod join;
pub(crate) mod contest;
pub(crate) mod avatar_options;
pub(crate) mod crafting;
pub(crate) mod instance;
pub(crate) mod item_boxes;
pub(crate) mod item_exchange;
pub(crate) mod late_areas;
pub(crate) mod fortress;
pub(crate) mod free_pvp;
pub(crate) mod withdrawal;
pub(crate) mod unavailable;
pub(crate) mod logout;
pub(crate) mod loot;
pub(crate) mod magic_pop;
pub(crate) mod macro_settings;
pub(crate) mod mastery;
pub(crate) mod mercenaries;
mod movement;
#[cfg(feature = "riding-horses")]
pub(crate) mod mounts;
pub(crate) mod party;
mod party_guide;
pub(crate) mod revival;
pub(crate) mod prompts;
pub(crate) mod egypt_temple;
pub(crate) mod exchange;
mod flowers;
mod summon_scroll;
mod ground;
mod hawk;
pub(crate) mod gathering;
pub(crate) mod treasure_boxes;
pub(crate) mod natural_recovery;
pub(crate) mod potion;
pub(crate) mod passive;
mod reflect;
#[cfg(test)]
mod pace_tests;
mod pulses;
pub(crate) mod player_activity;
mod cutscene;
pub(crate) mod quest;
pub(crate) mod quest_places;
#[cfg(test)]
mod race_gear_tests;
pub(crate) mod recovery;
mod scroll;
pub(crate) mod spawn;
pub(crate) mod sets;
pub(crate) mod spend_item;
pub(crate) mod starter_gear;
pub(crate) mod stall;
mod stats;
pub(crate) mod statues;
pub(crate) mod status;
pub(crate) mod target;
pub(crate) mod links;
pub(crate) mod hostility;
pub(crate) mod training;
pub(crate) mod titles;
pub(crate) mod toggles;
pub(crate) mod academy;
pub(crate) mod caves;
pub(crate) mod desert;
mod renaming;
mod remaking;
pub(crate) mod union;
pub(crate) mod stealth;
pub(crate) mod trace;
pub(crate) mod disguise;
mod target_support;
pub(crate) mod unique;
pub(crate) mod visibility;
pub(crate) mod weather;

pub(crate) struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(feature = "player-exchange")]
        exchange::install(app);
        #[cfg(feature = "riding-horses")]
        mounts::install(app);
        companions::install(app);
        jobs::install(app);
        app.add_systems(Update, companions::ambush::waves.run_if(jobs::robbery_enabled)
            .run_if(|settings: Res<crate::config::GameConfig>| settings.systems.companions));
        app.add_systems(PostUpdate, jobs::sack::hunting.run_if(|settings: Res<crate::config::GameConfig>|
            settings.systems.jobs && settings.systems.job_progress));
        prompts::install(app);
        block_list::install(app);
        union::install(app);
        academy::install(app);
        renaming::install(app);
        guild_storage::install(app);
        free_pvp::install(app);
        withdrawal::install(app);
        unavailable::install(app);
        crafting::install(app);
        instance::install(app);
        item_boxes::install(app);
        gathering::install(app);
        treasure_boxes::install(app);
        announcements::install(app);
        item_exchange::install(app);
        boosters::install(app);
        events::install(app);
        avatar_options::install(app);
        arena::install(app);
        fortress::install(app);
        mercenaries::install(app);
        caves::install(app);
        egypt_temple::install(app);
        stall::install(app);
        collection::install(app);
        consignment::install(app);
        party_guide::install(app);
        target_support::install(app);
        titles::install(app);
        stealth::install(app);
        hostility::install(app);
        ground::install(app);
        trace::install(app);
        disguise::install(app);
        flowers::install(app);
        summon_scroll::install(app);
        statues::install(app);
        weather::install(app);
        app.add_plugins(ChatPlugin)
            .init_resource::<party::Parties>()
            .init_resource::<revival::Offers>()
            .init_resource::<revival::Kept>()
            .init_resource::<exchange::Exchanges>()
            .init_resource::<inventory::checkout::Pending>()
            .init_resource::<pulses::Pulses>()
            .init_resource::<attendance::PendingAttendance>()
            .init_resource::<item_chest::PendingItemChest>()
            .insert_resource(PlayerActivity::default())
            .insert_resource(DaylightCycle::now())
            .insert_resource(ActionIdCounter::default())
            .add_message::<PlayerLevelUp>()
            .add_message::<UniqueKilledEvent>()
            .init_resource::<Combats>()
            .add_message::<SpawnDrop>()
            .add_message::<loot::BoundGrant>()
            .add_message::<quest::QuestPickup>()
            .add_message::<quest::Captured>()
            .add_message::<DamageReceiveEvent>()
            .add_message::<EntityDeath>()
            .add_message::<ReceiveExperienceEvent>()
            .add_message::<SpawnMonster>()
            .add_message::<LevelUpEvent>()
            .add_systems(Startup, setup_unique_timers)
            .add_systems(PostUpdate, (unique::report::record, unique::report::publish))
            .add_systems(Update,hwan::update.after(handle_damage))
            .add_systems(Update, (social::preferences, social::save_marks))
            .add_systems(
                PreUpdate,
                (
                    arrival::expire,
                    update_player_activity,
                    update_timers,
                    expire_speed_drugs,
                    expire_flower_buffs,
                    finish_speed_drug_restore,
                ),
            )
            .add_systems(
                Update,
                (
                    (inventory::checkout::finish, handle_inventory_input, alchemy::handle).chain().after(open_npc_shop),
                    (reverse::handle.before(handle_item_use_input), chest::handle_storage_open_request),
                    (handle_repair_input, inventory::handle_buyback_input).chain().after(handle_inventory_input),
                    (potion::tick, handle_item_use_input).chain(),
                    scroll::cancel_return.after(handle_item_use_input),
                    tick_pending_return_scrolls.after(scroll::cancel_return).before(handle_action),
                    (macro_settings::finish_writes, macro_settings::handle_input, macro_settings::hunt::attach, macro_settings::hunt::tick, macro_settings::hunt::supply::drive, macro_settings::hunt::retire).chain().before(handle_action),
                    increase_stats_int,
                    increase_stats_str,
                    visibility_update,
                    (hostility::tempted, movement_monster).chain().before(AgentSet::Transition),
                    tick_drop,
                    (note_combat, handle_logout, tick_logout).chain(),
                    handle_action.before(AgentSet::Transition),
                    party::invitations,
                    party::appoint.after(party::invitations).before(party::matching),
                    party::matching.after(party::invitations),
                    party::matching_joins.after(party::matching),
                    (attendance::finish, attendance::input).chain(),
                    (
                        item_chest::finish,
                        item_chest::handle_list_request,
                        item_chest::handle_claim_request,
                        item_chest::handle_history_request,
                        item_chest::handle_close_request,
                    )
                        .chain(),
                ),
            )
            .add_systems(
                Update,
                (
                    player_update_target,
                    open_npc_shop.after(player_update_target),
                    deselect_despawned,
                    attack_player.after(handle_damage),
                    handle_mastery_levelup,
                    learn_skill,
                    do_spawn_mobs,
                    handle_magic_pop_play,
                ),
            )
            .add_systems(
                Update,
                (
                    (toggles::run,links::run,pulses::auras,pulses::tick,tick_status_and_buffs).chain().before(AgentSet::Execute),
                    (hawk::strike,reflect::reflect,damage::advance_pushbacks,handle_damage).chain().after(AgentSet::Execute),
                    (unique::initialize_summoners,unique_minion_waves,unique::cleanup_escorts).chain().after(handle_damage),
                    (
                        quest::watch_gift_hours.run_if(|settings: Res<crate::config::GameConfig>| settings.systems.weekend_gifts),
                        quest::apply_writes,
                        (quest::watch_scenes, quest::open_dialogue).chain(),
                        quest::select_dialogue,
                        quest::abandon,
                        quest::pickup,
                        quest::credit_kills,
                        (quest::credit_deeds, quest::credit_temple_kills).chain(),
                        (quest::credit_survivors, quest::credit_fights, quest::drop_supplies, quest::spring_traps, gathering::cancel, gathering::watch, quest::use_item, quest::follow_up, quest::send_away).chain(),
                        (quest::subdue, quest::follow_captor, quest::run_out).chain(),
                    )
                        .chain()
                        .after(handle_damage)
                        .after(open_npc_shop)
                        .after(receive_experience)
                        .before(reset_health_mana_on_level),
                    (
                        recovery::finish_return_point,
                        recovery::appoint_return_point,
                        recovery::begin_recovery,
                        recovery::rise_in_place,
                        recovery::begin_gate_travel,
                        recovery::finish_reset,
                        recovery::expire_recovery,
                    )
                        .chain()
                        .after(handle_damage)
                        .after(player_update_target)
                        .after(reset_health_mana_on_level)
                        .before(visibility_update),
                    natural_recovery::tick.after(handle_damage),
                    handle_monster_death.after(handle_damage),
                    unique::record_unique_kills.after(handle_damage),
                    distribute_experience.after(handle_damage),
                    (loot::generate_loot, loot::deliver).chain().after(handle_damage),
                    receive_experience.after(distribute_experience),
                    death::lose_experience.after(receive_experience),
                    reset_health_mana_on_level.after(receive_experience),
                    update_max_hp_mp_on_stat_change
                        .after(increase_stats_str)
                        .after(increase_stats_int),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    friends::update.after(load_finished),
                    social::relay.after(player_visibility_update).after(load_finished),
                    player_visibility_update.before(SynchronizationStage::Distribution),
                    (status::sync_run_speed, instance::keep_pace).chain().after(load_finished).before(player_visibility_update),
                    (devil::expire,passive::refresh,passive::sync_limits,sync_combat_stats_on_change).chain().before(SynchronizationStage::Distribution),
                    load_finished.before(SynchronizationStage::Distribution),
                    arrival::protect.after(load_finished).before(player_visibility_update),
                    quest::refresh_hunt_guidance
                        .after(player_visibility_update)
                        .after(load_finished),
                    unique_spawned,
                    unique_killed,
                    advance_daylight.before(load_finished),
                    create_drops,
                    update_hotbar,
                    party::refresh,
                ),
            )
            .track_change_component::<MasteryKnowledge>()

            .track_component::<SkillBook>()
            .track_component::<Hotbar>()
            .add_systems(Update, credit::reset.after(party::matching_joins).before(tick_status_and_buffs))
            .add_systems(Last, (clear_visibility, (party::departures, revival::keep).before(crate::net::despawn_disconnected),
                credit::reset.after(party::departures).before(crate::net::despawn_disconnected)));
    }
}
