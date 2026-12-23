use silkroad_definitions::Region;

pub trait GridRegion {
    /// The region itself and its direct neighbours. Regions on the edge of the
    /// grid have fewer than nine.
    fn with_grid_neighbours(self) -> impl Iterator<Item = Region> + Clone;
}

impl GridRegion for Region {
    fn with_grid_neighbours(self) -> impl Iterator<Item = Region> + Clone {
        let (x, y) = (self.x(), self.y());
        [-1i8, 0, 1]
            .into_iter()
            .flat_map(|dy| [-1i8, 0, 1].map(|dx| (dx, dy)))
            .filter_map(move |(dx, dy)| Some(Region::from_xy(x.checked_add_signed(dx)?, y.checked_add_signed(dy)?)))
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
        assert_eq!(around(255, 255), HashSet::from([(255, 255), (254, 255), (255, 254), (254, 254)]));
        assert_eq!(around(0, 90).len(), 6);
        assert_eq!(around(134, 255).len(), 6);
    }
}
