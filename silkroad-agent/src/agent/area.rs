use cgmath::{InnerSpace, Vector2};
use silkroad_data::skilldata::SkillParam;

pub(crate) struct Area {
    shape: u8,
    radius: f32,
    pub limit: usize,
    pub multiplier: u32,
}
impl Area {
    pub fn from_params(params: &[SkillParam]) -> Option<Self> {
        params.iter().find_map(|p| match *p {
            SkillParam::AOE {
                origin: 1,
                area_type: shape @ (1..=4 | 6),
                area_size,
                unknown_type: count,
                val1,
                ..
            } if count > 1 && area_size > 0 => Some(Self {
                shape,
                radius: f32::from(area_size),
                limit: usize::from(count.min(32) - 1),
                multiplier: 100 - val1.min(100),
            }),
            _ => None,
        })
    }
    // The first target is explicit. Sort other candidates by distance to the primary.
    // Circles use world units. Narrow piercing widths are in metres.
    pub fn score(&self, src: Vector2<f32>, primary: Vector2<f32>, point: Vector2<f32>) -> Option<f32> {
        let v = point - src;
        let aim = primary - src;
        let d = (point - primary).magnitude2();
        let inside = match self.shape {
            1 | 2 => d <= self.radius * self.radius,
            6 => v.magnitude2() <= self.radius * self.radius,
            3 | 4 if aim.magnitude2() > 0.01 => {
                let forward = v.dot(aim.normalize());
                let width = self.radius * 10.;
                forward >= 0.
                    && forward <= aim.magnitude() + width
                    && v.magnitude2() - forward * forward <= width * width
            },
            _ => false,
        };
        inside.then_some(d)
    }
}
#[test]
fn splash_and_pierce_boundaries() {
    let p = Vector2::new(0., 0.);
    let t = Vector2::new(50., 0.);
    let mut a = Area {
        shape: 2,
        radius: 20.,
        limit: 2,
        multiplier: 65,
    };
    assert!(a.score(p, t, Vector2::new(70., 0.)).is_some());
    assert!(a.score(p, t, Vector2::new(71., 0.)).is_none());
    a.shape = 3;
    a.radius = 2.;
    assert!(a.score(p, t, Vector2::new(25., 10.)).is_some());
    assert!(a.score(p, t, Vector2::new(-5., 0.)).is_none());
    assert!(a.score(p, t, Vector2::new(25., 21.)).is_none());
}
