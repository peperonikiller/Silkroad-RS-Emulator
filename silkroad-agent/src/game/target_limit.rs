//! Six living monsters can pursue each player, fighting pet or shipment.
//! Count direct goals only. Splash, status ticks and kill credit are independent.
use super::{companions::{raid::Cart, CombatPet}, jobs::caravans::Convoy};
use crate::{
    agent::{goal::GoalTracker, state::{AgentState, AgentStateQueue, Dead, Transition}},
    comp::{monster::Monster, player::Player, Health},
};
use bevy::prelude::*;
use std::collections::HashMap;

const LIMIT: usize = 6;

#[derive(Default)]
pub(crate) struct Slots(HashMap<Entity, [Option<Entity>; LIMIT]>);

impl Slots {
    // Rebuild from living goals so death, despawn, leash and target changes
    // release reservations without a second persistent source of truth.
    pub(crate) fn rebuild(&mut self, goals: impl Iterator<Item = (Entity, Entity)>) {
        self.0.clear();
        for (mob, target) in goals {
            self.take(mob, target);
        }
    }

    pub(crate) fn available(&self, mob: Entity, target: Entity) -> bool {
        self.0.get(&target).is_none_or(|row| row.contains(&None) || row.contains(&Some(mob)))
    }

    fn take(&mut self, mob: Entity, target: Entity) {
        let row = self.0.entry(target).or_default();
        if let Some(slot) = row.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(mob);
        }
    }

    pub(crate) fn change(&mut self, mob: Entity, old: Option<Entity>, new: Option<Entity>) {
        if old == new { return; }
        if let Some(row) = old.and_then(|target| self.0.get_mut(&target)) {
            if let Some(slot) = row.iter_mut().find(|slot| **slot == Some(mob)) {
                *slot = None;
            }
        }
        if let Some(target) = new {
            self.take(mob, target);
        }
    }
}

/// Scripted waves can assign attack goals directly, outside movement and
/// retaliation. Admit existing pursuers first before the AI can act on them.
pub(crate) fn admit(
    mut slots: Local<Slots>,
    limited: Query<(), Or<(With<Player>, With<CombatPet>, With<Cart>, With<Convoy>)>>,
    mut monsters: Query<(Entity, &mut Monster, &Health, &mut GoalTracker, &mut AgentStateQueue), Without<Dead>>,
) {
    slots.rebuild(monsters.iter().filter_map(|(mob, monster, hp, goal, _)| {
        let target = goal.attack_target()?;
        (!hp.is_dead() && monster.target == Some(target) && limited.contains(target)).then_some((mob, target))
    }));
    for (mob, mut monster, hp, mut goal, mut queue) in &mut monsters {
        let Some(target) = goal.attack_target() else { continue };
        if hp.is_dead() || !limited.contains(target) { continue; }
        if !slots.available(mob, target) {
            goal.reset();
            monster.target = None;
            queue.push(Transition::force(AgentState::Idle));
        } else if monster.target != Some(target) {
            slots.take(mob, target);
        }
    }
}

#[test]
fn a_script_cannot_add_a_seventh_or_displace_a_living_attacker() {
    use crate::agent::goal::AgentGoal;
    use silkroad_definitions::rarity::EntityRarityType;
    let mut app = App::new();
    app.add_systems(Update, admit);
    let player = app.world_mut().spawn(Player::for_test("target")).id();
    let mobs: Vec<_> = (0..=LIMIT).map(|i| {
        let mut goal = GoalTracker::default();
        goal.switch_goal(AgentGoal::attacking(player));
        app.world_mut().spawn((
            Monster { target: (i != 0).then_some(player), rarity: EntityRarityType::Normal.into() },
            Health::new(100), goal, AgentStateQueue::default(),
        )).id()
    }).collect();
    app.update();
    for (i, &mob) in mobs.iter().enumerate() {
        assert_eq!(app.world().get::<GoalTracker>(mob).unwrap().attack_target(), (i != 0).then_some(player));
    }
    app.world_mut().get_mut::<GoalTracker>(mobs[1]).unwrap().reset();
    app.world_mut().get_mut::<GoalTracker>(mobs[0]).unwrap().switch_goal(AgentGoal::attacking(player));
    app.update();
    assert_eq!(app.world().get::<GoalTracker>(mobs[0]).unwrap().attack_target(), Some(player));
}
