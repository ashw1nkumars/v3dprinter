//! Shared helpers for the integration tests: a tiny seeded RNG and a random CSG tree builder.

use v3d_core::{vec3, Profile, Sdf, Vec3};

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
    pub fn point(&mut self, half: f64) -> Vec3 {
        vec3(
            self.range(-half, half),
            self.range(-half, half),
            self.range(-half, half),
        )
    }
}

fn primitive(rng: &mut Rng) -> Sdf {
    let s = match rng.below(8) {
        0 => Sdf::sphere(rng.range(0.6, 2.5)),
        1 => Sdf::cuboid(
            rng.range(0.8, 4.0),
            rng.range(0.8, 4.0),
            rng.range(0.8, 4.0),
            rng.range(0.0, 0.6),
        ),
        2 => Sdf::cylinder(rng.range(0.5, 2.0), rng.range(1.0, 4.0)),
        3 => Sdf::cone(
            rng.range(0.5, 2.0),
            rng.range(0.0, 2.0),
            rng.range(1.0, 4.0),
        ),
        4 => Sdf::torus(rng.range(1.5, 3.0), rng.range(0.4, 1.0)),
        5 => Sdf::capsule(rng.range(0.4, 1.2), rng.range(2.0, 5.0)),
        6 => Sdf::extrude(
            Profile::rounded_rect(rng.range(1.0, 4.0), rng.range(1.0, 4.0), 0.4),
            rng.range(1.0, 3.0),
        ),
        _ => Sdf::revolve(
            Profile::polygon(vec![
                [0.5, -1.0],
                [rng.range(1.0, 2.5), -1.0],
                [1.0, rng.range(0.5, 2.0)],
            ])
            .unwrap(),
        ),
    };
    s.translate(rng.point(1.5))
}

/// Random CSG tree of the given depth using every node kind.
pub fn random_tree(rng: &mut Rng, depth: u32) -> Sdf {
    if depth == 0 {
        return primitive(rng);
    }
    let a = random_tree(rng, depth - 1);
    match rng.below(14) {
        0 | 1 => a.union(&random_tree(rng, depth - 1)),
        2 => a.smooth_union(&random_tree(rng, depth - 1), rng.range(0.2, 1.5)),
        3 | 4 => a.difference(&random_tree(rng, depth - 1)),
        5 => a.smooth_difference(&random_tree(rng, depth - 1), rng.range(0.2, 1.0)),
        6 => a.intersection(&random_tree(rng, depth - 1)),
        7 => a.shell(rng.range(0.2, 0.8)),
        8 => a.offset(rng.range(-0.3, 0.5)),
        9 => a.rotate_deg(
            rng.range(-90.0, 90.0),
            rng.range(-90.0, 90.0),
            rng.range(-180.0, 180.0),
        ),
        10 => a.scale(rng.range(0.6, 1.6)),
        11 => a.mirror(rng.below(3)),
        12 => a.linear_array(
            1 + rng.below(3),
            vec3(rng.range(-3.0, 3.0), rng.range(-3.0, 3.0), 0.0),
        ),
        _ => a.polar_array(2 + rng.below(4)),
    }
}
