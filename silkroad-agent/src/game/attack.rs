use crate::comp::GameEntity;
use crate::comp::inventory::PlayerInventory;
use crate::world::WorldData;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::{AttackSkill, AttackSkillError, EquipmentSlot};

pub struct Attack;

impl Attack {
    pub(crate) fn find_attack_for_player(
        inventory: &PlayerInventory,
    ) -> Result<&'static RefSkillData, AttackSkillError> {
        let weapon = inventory.get_equipment_item(EquipmentSlot::Weapon);
        AttackSkill::get_attack_skill(WorldData::skills(), weapon)
    }

    pub(crate) fn find_attack_for_monster(monster: GameEntity) -> Option<&'static RefSkillData> {
        WorldData::characters().find_id(monster.ref_id).and_then(|def| {
            def.skills
                .iter()
                .filter(|id| **id != 0)
                .filter_map(|id| WorldData::skills().find_id(*id))
                .find(|skill| {
                    skill.directed_damage().is_some()
                        || skill
                            .params
                            .iter()
                            .any(|p| matches!(p, silkroad_data::skilldata::SkillParam::Attack { .. }))
                })
        })
    }
}
