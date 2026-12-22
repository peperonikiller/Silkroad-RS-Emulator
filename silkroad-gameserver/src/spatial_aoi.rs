//! Joymax-faithful 3x3 Complement-Diff AOI + Zero-PC Serialization Pruning (PHASE_1O).
//!
//! Verified geometry from SR_GameServer.exe:
//! - Outdoor CRgnTerrain: 1920.0 x 1920.0 world units subdivided into 6x6 blocks (320.0 x 320.0 each).
//! - RegionX = region_id & 0xFF, RegionZ = (region_id >> 8) & 0x7F.
//! - Dungeon CRgnObject: (region_id & 0x8000) != 0.
//! - Visibility window: 3x3 = 9 blocks (960.0 x 960.0), strictly isolated by `layer_id`.
//! - Zero-PC Pruning (0x0063BD99 / 0x0063BE7B): if 0 players observe the 3x3 window, skip serialization.

use std::collections::{HashMap, HashSet};

pub const REGION_SIZE: f32 = 1920.0;
pub const BLOCKS_PER_AXIS: i32 = 6;
pub const BLOCK_SIZE: f32 = 320.0;

#[inline]
pub fn is_dungeon_region(region_id: u16) -> bool {
    (region_id & 0x8000) != 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockKey {
    pub layer_id: u16,
    pub region_id: u16,
    pub bx: u8,
    pub bz: u8,
}

impl BlockKey {
    pub fn from_position(layer_id: u16, region_id: u16, x: f32, z: f32) -> Self {
        if is_dungeon_region(region_id) {
            return Self {
                layer_id,
                region_id,
                bx: 0,
                bz: 0,
            };
        }
        let bx = ((x / BLOCK_SIZE).floor() as i32).clamp(0, BLOCKS_PER_AXIS - 1) as u8;
        let bz = ((z / BLOCK_SIZE).floor() as i32).clamp(0, BLOCKS_PER_AXIS - 1) as u8;
        Self {
            layer_id,
            region_id,
            bx,
            bz,
        }
    }

    /// Compute the exact 3x3 neighborhood (seamlessly wrapping across 1920.0 outdoor region edges).
    pub fn neighborhood_3x3(&self) -> Vec<BlockKey> {
        if is_dungeon_region(self.region_id) {
            return vec![*self];
        }
        let rx = (self.region_id & 0xFF) as i32;
        let rz = ((self.region_id >> 8) & 0x7F) as i32;
        let mut out = Vec::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let mut nbx = self.bx as i32 + dx;
                let mut nbz = self.bz as i32 + dz;
                let mut nrx = rx;
                let mut nrz = rz;

                if nbx < 0 {
                    nbx += BLOCKS_PER_AXIS;
                    nrx -= 1;
                } else if nbx >= BLOCKS_PER_AXIS {
                    nbx -= BLOCKS_PER_AXIS;
                    nrx += 1;
                }
                if nbz < 0 {
                    nbz += BLOCKS_PER_AXIS;
                    nrz -= 1;
                } else if nbz >= BLOCKS_PER_AXIS {
                    nbz -= BLOCKS_PER_AXIS;
                    nrz += 1;
                }

                if (0..=255).contains(&nrx) && (0..=127).contains(&nrz) {
                    let n_region = ((nrz as u16) << 8) | (nrx as u16);
                    out.push(BlockKey {
                        layer_id: self.layer_id,
                        region_id: n_region,
                        bx: nbx as u8,
                        bz: nbz as u8,
                    });
                }
            }
        }
        out
    }
}

/// Compute exact Joymax Complement-Diff sets: (exiting = old \ new, entering = new \ old).
pub fn complement_diff(old_block: BlockKey, new_block: BlockKey) -> (Vec<BlockKey>, Vec<BlockKey>) {
    let old_set: HashSet<BlockKey> = old_block.neighborhood_3x3().into_iter().collect();
    let new_set: HashSet<BlockKey> = new_block.neighborhood_3x3().into_iter().collect();
    let exiting = old_set.difference(&new_set).copied().collect();
    let entering = new_set.difference(&old_set).copied().collect();
    (exiting, entering)
}

#[derive(Debug, Default)]
struct SpatialBlock {
    /// Player session_ids residing in this block.
    players: HashSet<u64>,
    /// All entity unique_ids (PCs + Mobs + NPCs + Drops) residing in this block.
    entities: HashSet<u32>,
}

#[derive(Debug, Default)]
pub struct SpatialGrid {
    blocks: HashMap<BlockKey, SpatialBlock>,
    entity_block: HashMap<u32, BlockKey>,
}

impl SpatialGrid {
    pub fn insert_entity(&mut self, unique_id: u32, player_session: Option<u64>, key: BlockKey) {
        let blk = self.blocks.entry(key).or_default();
        blk.entities.insert(unique_id);
        if let Some(sid) = player_session {
            blk.players.insert(sid);
        }
        self.entity_block.insert(unique_id, key);
    }

    pub fn remove_entity(&mut self, unique_id: u32, player_session: Option<u64>) -> Option<BlockKey> {
        let key = self.entity_block.remove(&unique_id)?;
        if let Some(blk) = self.blocks.get_mut(&key) {
            blk.entities.remove(&unique_id);
            if let Some(sid) = player_session {
                blk.players.remove(&sid);
            }
            if blk.entities.is_empty() && blk.players.is_empty() {
                self.blocks.remove(&key);
            }
        }
        Some(key)
    }

    /// Move entity between blocks and return (exiting_blocks, entering_blocks) if block changed.
    pub fn move_entity(
        &mut self,
        unique_id: u32,
        player_session: Option<u64>,
        new_key: BlockKey,
    ) -> Option<(Vec<BlockKey>, Vec<BlockKey>)> {
        let old_key = self.entity_block.get(&unique_id).copied();
        if old_key == Some(new_key) {
            return None;
        }
        if let Some(prev) = old_key {
            let _ = self.remove_entity(unique_id, player_session);
            self.insert_entity(unique_id, player_session, new_key);
            Some(complement_diff(prev, new_key))
        } else {
            self.insert_entity(unique_id, player_session, new_key);
            Some((Vec::new(), new_key.neighborhood_3x3()))
        }
    }

    /// Joymax Zero-PC Pruning check (0x0063BD99 / 0x0063BE7B):
    /// Returns true ONLY if at least one player session is inside the 3x3 AOI of `key`.
    pub fn has_observing_pc(&self, key: BlockKey) -> bool {
        for nb in key.neighborhood_3x3() {
            if let Some(blk) = self.blocks.get(&nb) {
                if !blk.players.is_empty() {
                    return true;
                }
            }
        }
        false
    }

    /// Gather all observing player session_ids within the 3x3 AOI of `key` (zero alloc if empty).
    pub fn collect_observing_sessions(&self, key: BlockKey) -> Vec<u64> {
        let mut out = Vec::new();
        for nb in key.neighborhood_3x3() {
            if let Some(blk) = self.blocks.get(&nb) {
                out.extend(blk.players.iter().copied());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orthogonal_and_diagonal_complement_diff_matches_joymax_3x3() {
        let b0 = BlockKey { layer_id: 0, region_id: 25000, bx: 2, bz: 2 };
        let b_ortho = BlockKey { layer_id: 0, region_id: 25000, bx: 3, bz: 2 };
        let (exit_o, enter_o) = complement_diff(b0, b_ortho);
        assert_eq!(exit_o.len(), 3);
        assert_eq!(enter_o.len(), 3);

        let b_diag = BlockKey { layer_id: 0, region_id: 25000, bx: 3, bz: 3 };
        let (exit_d, enter_d) = complement_diff(b0, b_diag);
        assert_eq!(exit_d.len(), 5);
        assert_eq!(enter_d.len(), 5);
    }

    #[test]
    fn cross_region_border_wraps_seamlessly() {
        // Jangan edge block bx=5 should include neighbor region_id+1 block bx=0
        let edge = BlockKey { layer_id: 0, region_id: (97 << 8) | 168, bx: 5, bz: 3 };
        let nbs = edge.neighborhood_3x3();
        assert_eq!(nbs.len(), 9);
        assert!(nbs.contains(&BlockKey { layer_id: 0, region_id: (97 << 8) | 169, bx: 0, bz: 3 }));
    }

    #[test]
    fn zero_pc_pruning_and_layer_isolation() {
        let mut grid = SpatialGrid::default();
        let mob_key = BlockKey::from_position(0, 25000, 500.0, 500.0);
        grid.insert_entity(1001, None, mob_key);
        // No player in layer 0 -> Zero-PC pruning skips serialization
        assert!(!grid.has_observing_pc(mob_key));

        // Player in layer 1 at same coordinates MUST NOT see layer 0 mob
        let pc_layer1 = BlockKey::from_position(1, 25000, 500.0, 500.0);
        grid.insert_entity(2001, Some(99), pc_layer1);
        assert!(!grid.has_observing_pc(mob_key));

        // Player in layer 0 within 3x3 -> now visible
        let pc_layer0 = BlockKey::from_position(0, 25000, 700.0, 500.0);
        grid.insert_entity(2002, Some(100), pc_layer0);
        assert!(grid.has_observing_pc(mob_key));
        assert_eq!(grid.collect_observing_sessions(mob_key), vec![100]);
    }
}
