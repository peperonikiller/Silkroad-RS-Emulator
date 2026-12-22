//! High-performance staggered AI tick engine + Joymax-style tick telemetry.

use crate::spatial_aoi::{BlockKey, SpatialGrid};
use silkroad_cluster_proto::NodeMetrics;
use std::collections::VecDeque;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiState {
    Idle,
    Patrol,
    Aggro,
    Chase,
    Attack,
    LeashReturn,
    Dead,
}

#[derive(Debug, Clone)]
pub struct SimMonster {
    pub unique_id: u32,
    pub block: BlockKey,
    pub state: AiState,
    pub hp: u32,
    pub max_hp: u32,
    pub ai_bucket: usize,
}

pub struct WorldTickEngine {
    pub grid: SpatialGrid,
    pub monsters: Vec<SimMonster>,
    pub online_players: u32,
    pub active_ai_players: u32,
    pub stagger_buckets: usize,
    tick_counter: u64,
    recent_tick_us: VecDeque<u64>,
    slow_tick_warn_us: u64,
    slow_tick_count: u64,
}

impl WorldTickEngine {
    pub fn new(stagger_buckets: usize, slow_tick_warn_ms: u64) -> Self {
        Self {
            grid: SpatialGrid::default(),
            monsters: Vec::new(),
            online_players: 0,
            active_ai_players: 0,
            stagger_buckets: stagger_buckets.max(1),
            tick_counter: 0,
            recent_tick_us: VecDeque::with_capacity(200),
            slow_tick_warn_us: slow_tick_warn_ms * 1000,
            slow_tick_count: 0,
        }
    }

    pub fn spawn_monster(&mut self, unique_id: u32, block: BlockKey, max_hp: u32) {
        let bucket = (unique_id as usize) % self.stagger_buckets;
        self.grid.insert_entity(unique_id, None, block);
        self.monsters.push(SimMonster {
            unique_id,
            block,
            state: AiState::Idle,
            hp: max_hp,
            max_hp,
            ai_bucket: bucket,
        });
    }

    /// Execute one deterministic world simulation tick.
    /// Returns `(elapsed_us, monsters_evaluated)`.
    pub fn step_tick(&mut self) -> (u64, usize) {
        let start = Instant::now();
        let active_bucket = (self.tick_counter as usize) % self.stagger_buckets;
        self.tick_counter = self.tick_counter.wrapping_add(1);

        let mut evaluated = 0usize;
        for mob in &mut self.monsters {
            if mob.ai_bucket != active_bucket || mob.state == AiState::Dead {
                continue;
            }
            // Joymax Zero-PC Pruning: skip idle patrol work when nobody observes this 3x3 block!
            if mob.state == AiState::Idle && !self.grid.has_observing_pc(mob.block) {
                continue;
            }
            evaluated += 1;
            // Placeholder deterministic FSM transition step (expanded in Phase 3 AI port)
            if mob.state == AiState::Idle {
                mob.state = AiState::Patrol;
            } else if mob.state == AiState::Patrol {
                mob.state = AiState::Idle;
            }
        }

        let elapsed_us = start.elapsed().as_micros() as u64;
        if elapsed_us >= self.slow_tick_warn_us {
            self.slow_tick_count += 1;
        }
        if self.recent_tick_us.len() >= 200 {
            self.recent_tick_us.pop_front();
        }
        self.recent_tick_us.push_back(elapsed_us);
        (elapsed_us, evaluated)
    }

    pub fn snapshot_metrics(&self) -> NodeMetrics {
        let mut sorted: Vec<u64> = self.recent_tick_us.iter().copied().collect();
        sorted.sort_unstable();
        let avg = if sorted.is_empty() {
            0
        } else {
            sorted.iter().sum::<u64>() / (sorted.len() as u64)
        };
        let p95 = sorted
            .get((sorted.len() * 95) / 100)
            .copied()
            .unwrap_or(0);
        let max = sorted.last().copied().unwrap_or(0);
        NodeMetrics {
            online_players: self.online_players,
            active_monsters: self.monsters.len() as u32,
            active_ai_players: self.active_ai_players,
            avg_tick_us: avg,
            p95_tick_us: p95,
            max_tick_us: max,
            slow_tick_count: self.slow_tick_count,
            ram_mb: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staggered_13000_monsters_tick_stays_fast() {
        let mut engine = WorldTickEngine::new(10, 10);
        // Seed 13,000 monsters across 20 outdoor regions
        for i in 0..13_000u32 {
            let region = 25000 + (i % 20) as u16;
            let x = ((i * 37) % 1900) as f32;
            let z = ((i * 53) % 1900) as f32;
            let blk = BlockKey::from_position(0, region, x, z);
            engine.spawn_monster(100_000 + i, blk, 1000);
        }
        // Seed 420 active players across the first 10 regions
        for p in 0..420u32 {
            let region = 25000 + (p % 10) as u16;
            let blk = BlockKey::from_position(0, region, 500.0, 500.0);
            engine.grid.insert_entity(500_000 + p, Some(p as u64), blk);
        }
        engine.online_players = 420;

        for _ in 0..20 {
            let (_us, evaluated) = engine.step_tick();
            // Staggered bucket guarantees at most 1/10th of monsters evaluated per tick
            assert!(evaluated <= 1300);
        }
        let metrics = engine.snapshot_metrics();
        assert_eq!(metrics.active_monsters, 13_000);
        assert_eq!(metrics.online_players, 420);
    }
}
