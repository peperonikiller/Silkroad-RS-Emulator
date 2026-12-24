use silkroad_definitions::Region;

pub trait GridRegion {
    /// The region itself and its direct neighbours. Regions on the edge of the
    /// grid have fewer than nine. A dungeon stands alone.
    fn with_grid_neighbours(self) -> impl Iterator<Item = Region> + Clone;
}

impl GridRegion for Region {
    fn with_grid_neighbours(self) -> impl Iterator<Item = Region> + Clone {
        let (x, y) = (self.x(), self.y());
        [-1i8, 0, 1]
            .into_iter()
            .flat_map(|dy| [-1i8, 0, 1].map(|dx| (dx, dy)))
            .filter(move |step| !self.is_dungeon() || *step == (0, 0))
            .filter_map(move |(dx, dy)| Some(Region::from_xy(x.checked_add_signed(dx)?, y.checked_add_signed(dy)?)))
            .filter(move |region| region.is_dungeon() == self.is_dungeon())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn around(x: u8, y: u8) -> HashSet<(u8, u8)> {
        let all: Vec<_> = Region::from_xy(x, y).with_grid_neighbours().collect();
        let unique: HashSet<_> = all.iter().map(|region| (region.x(), region.y())).collect();
        assert_eq!(all.len(), unique.len());
        unique
    }

    #[test]
    fn inner_regions_have_all_nine() {
        let expected = (4..=6).flat_map(|x| (7..=9).map(move |y| (x, y))).collect();
        assert_eq!(around(5, 8), expected);
    }

    #[test]
    fn grid_edges_neither_panic_nor_wrap() {
        assert_eq!(around(0, 0), HashSet::from([(0, 0), (1, 0), (0, 1), (1, 1)]));
        assert_eq!(around(255, 127), HashSet::from([(255, 127), (254, 127), (255, 126), (254, 126)]));
        assert_eq!(around(0, 90).len(), 6);
        assert_eq!(around(134, 127).len(), 6);
    }

    #[test]
    fn dungeons_have_no_neighbours() {
        // 0x8001 and 0x8002 are different caves, and 0x7F01 is a field region.
        assert_eq!(around(1, 128), HashSet::from([(1, 128)]));
        assert_eq!(around(255, 255), HashSet::from([(255, 255)]));
    }
}
