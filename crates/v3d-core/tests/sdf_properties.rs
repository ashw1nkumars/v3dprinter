mod common;

use common::{random_tree, Rng};
use v3d_core::{vec3, Aabb};

const TREES: u64 = 120;

#[test]
fn interval_contains_sampled_values() {
    for seed in 0..TREES {
        let mut rng = Rng::new(seed);
        let tree = random_tree(&mut rng, 1 + (seed % 4) as u32);
        for _ in 0..12 {
            let c = rng.point(7.0);
            let h = vec3(
                rng.range(0.05, 3.0),
                rng.range(0.05, 3.0),
                rng.range(0.05, 3.0),
            );
            let b = Aabb::from_center_half(c, h);
            let (lo, hi) = tree.interval(&b);
            assert!(lo <= hi + 1e-9, "seed {seed}: inverted interval");
            for _ in 0..40 {
                let p = c + vec3(
                    rng.range(-h.x, h.x),
                    rng.range(-h.y, h.y),
                    rng.range(-h.z, h.z),
                );
                let v = tree.eval(p);
                assert!(
                    v >= lo - 1e-9 && v <= hi + 1e-9,
                    "seed {seed}: value {v} outside [{lo}, {hi}] at {p:?}"
                );
            }
        }
    }
}

#[test]
fn fields_are_one_lipschitz() {
    for seed in 0..TREES {
        let mut rng = Rng::new(1000 + seed);
        let tree = random_tree(&mut rng, 1 + (seed % 4) as u32);
        for _ in 0..200 {
            let a = rng.point(8.0);
            let b = a + rng.point(0.5);
            let (fa, fb) = (tree.eval(a), tree.eval(b));
            assert!(
                (fa - fb).abs() <= (a - b).length() * (1.0 + 1e-9) + 1e-9,
                "seed {seed}: |{fa} - {fb}| exceeds the step {}",
                (a - b).length()
            );
        }
    }
}

#[test]
fn bounds_contain_the_inside() {
    for seed in 0..TREES {
        let mut rng = Rng::new(5000 + seed);
        let tree = random_tree(&mut rng, 1 + (seed % 4) as u32);
        let bounds = tree.bounds().expanded(1e-9);
        for _ in 0..400 {
            let p = rng.point(9.0);
            if tree.eval(p) < 0.0 {
                assert!(
                    bounds.contains(p),
                    "seed {seed}: inside point {p:?} outside {bounds:?}"
                );
            }
        }
    }
}
