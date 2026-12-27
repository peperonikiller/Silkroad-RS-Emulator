const SCALING: f32 = 1.02;

pub enum StatType {
    STR,
    INT,
}

#[derive(Copy, Clone, Eq, PartialEq)]
pub struct Stats {
    str: u16,
    int: u16,
}

impl Stats {
    pub fn new(str: u16, int: u16) -> Self {
        Stats { str, int }
    }

    pub fn strength(&self) -> u16 {
        self.str
    }

    pub fn intelligence(&self) -> u16 {
        self.int
    }

    pub fn new_preallocated(str: u16, int: u16) -> Self {
        Stats { str, int }
    }

    pub fn max_health(&self, level: u8) -> u32 {
        let result = (SCALING.powi((level - 1) as i32)) * f32::from(self.str) * 10.;
        result as u32
    }

    pub fn max_mana(&self, level: u8) -> u32 {
        let result = (SCALING.powi((level - 1) as i32)) * f32::from(self.int) * 10.;
        result as u32
    }

    pub fn increase_strength(&mut self, amount: u16) {
        self.str += amount
    }

    pub fn increase_intelligence(&mut self, amount: u16) {
        self.int += amount
    }
}

impl Default for Stats {
    fn default() -> Self {
        Self::new(20, 20)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_hp_mana() {
        let default = Stats::default();
        assert_eq!(200, default.max_health(1));
        assert_eq!(200, default.max_mana(1));
        // One broken row in the database must not stop the server.
        assert_eq!(655_350, Stats::new(u16::MAX, 0).max_health(1));
    }
}
