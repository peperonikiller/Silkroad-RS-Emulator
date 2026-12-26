#![cfg(feature = "v657")]

use bytes::BytesMut;
use silkroad_definitions::type_id::{ObjectType, TypeId};
use silkroad_protocol::spawn::{register_ref_id, EntityTypeSpawnData};
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, Serialize};

// Standalone test process so the synthetic reference table stays isolated.
#[test]
fn job_monsters_keep_the_next_group_entry_aligned() {
    register_ref_id(
        [(3324, 2), (3329, 2), (5001, 3), (1933, 1), (5002, 7)]
            .into_iter()
            .map(|(id, kind)| (id, ObjectType::from_type_id(&TypeId(1, 2, 1, kind)).unwrap()))
            .collect(),
    );
    let ctx = SerdeContext::default();
    let mut group = BytesMut::new();
    let mut expected = Vec::new();
    for (uid, id, extra) in [
        (1u32, 3324u32, true),
        (2, 3324, true),
        (3, 3329, true),
        (4, 1933, false),
        (5, 5001, true),
        (6, 5002, false),
    ] {
        // Stationary, alive monster, no effects or interactions.
        let mut row = [0u8; 53];
        row[..4].copy_from_slice(&id.to_le_bytes());
        row[4..8].copy_from_slice(&uid.to_le_bytes());
        row[8..10].copy_from_slice(&0x60a7_u16.to_le_bytes());
        row[29] = 1;
        expected.extend_from_slice(&row);
        if extra {
            expected.push(uid as u8);
        }
        let mut input = &expected[expected.len() - 53 - usize::from(extra)..];
        let EntityTypeSpawnData::Monster {
            position,
            movement,
            entity_state,
            interaction_options,
            rarity,
            ..
        } = EntityTypeSpawnData::read_from(&mut input, &ctx).unwrap()
        else {
            panic!("wrong object type")
        };
        assert!(input.is_empty());
        let monster = EntityTypeSpawnData::monster(
            id,
            uid,
            position,
            movement,
            entity_state,
            interaction_options,
            rarity,
            0,
        );
        assert_eq!(monster.byte_size(), 53 + usize::from(extra));
        monster.write_to(&mut group, &ctx).unwrap();
    }
    assert_eq!(&group[..], &expected);
    let mut input = &group[..];
    for id in [3324, 3324, 3329, 1933, 5001, 5002] {
        assert!(matches!(EntityTypeSpawnData::read_from(&mut input, &ctx).unwrap(),
            EntityTypeSpawnData::Monster { ref_id, .. } if ref_id == id));
    }
    assert!(input.is_empty());
}
