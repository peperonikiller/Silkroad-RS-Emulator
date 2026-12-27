use super::*;

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_ground_skills_have_a_plan() {
    let (mut traps, mut fields) = (0, 0);
    for skill in crate::world::packed_test_skills().iter().filter(|skill| skill.id.starts_with("SKILL_EU_") || skill.id.starts_with("SKILL_CH_")) {
        let named = (skill.id.contains("_FIREA_TRAP_"), skill.id.contains("_POISONA_FIELD_"));
        match Plan::of(skill) {
            Some(Plan::Trap { step, blast, lasts_ms, leash, level }) => {
                assert!(named.0, "{}", skill.id);
                assert_eq!((step.radius, step.limit, blast.radius, blast.limit, blast.loss), (50., 1, 70., 5, 35), "{}", skill.id);
                assert_eq!((lasts_ms, leash, level), (120_000, 300., 1), "{}", skill.id);
                traps += 1;
            },
            Some(Plan::Field { around, lasts_ms, every_ms }) => {
                assert!(named.1, "{}", skill.id);
                assert!((100. ..=120.).contains(&around.radius) && around.limit == 5, "{}", skill.id);
                assert_eq!((lasts_ms, every_ms), (30_000, 3_000), "{}", skill.id);
                fields += 1;
            },
            None => assert_eq!(named, (false, false), "{}", skill.id),
        }
        assert!(!lies(skill) || crate::game::status::is_buff_or_imbue_skill(skill) && !skill.requires_target, "{}", skill.id);
    }
    assert!(traps == 32 && fields == 10, "{traps} {fields}");
}

/// The traps of the quests for the berserk level name their victims, and only one steps in.
#[test]
#[ignore = "requires local Media.pk2"]
fn packed_quest_traps_name_their_victims() {
    let skills = crate::world::packed_test_skills();
    for (id, victims) in [(30608, &[3809, 0, 0][..]), (30609, &[23479, 23480, 0]), (30610, &[23482, 23483, 0])] {
        let skill = skills.iter().find(|skill| skill.ref_id == id).unwrap();
        assert_eq!(prey(skill), Some(victims), "{}", skill.id);
        let Some(Plan::Trap { step, lasts_ms, leash, .. }) = Plan::of(skill) else { panic!("{}", skill.id) };
        assert_eq!((step.radius, step.limit, step.kinds & MONSTERS, lasts_ms, leash), (20., 1, MONSTERS, 60_000, 300.));
    }
    assert!(skills.iter().filter(|skill| skill.id.contains("_FIREA_TRAP_")).all(|skill| prey(skill).is_none()));
}
