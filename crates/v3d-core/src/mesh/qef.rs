//! Quadratic error function minimiser for dual contouring.

use crate::math::{vec3, Vec3};

/// Position that best satisfies the plane `n_i . (x - p_i) = 0` for every Hermite sample, found
/// by an eigen-decomposition with a mass-point bias: directions the data does not constrain keep
/// the mean of the samples. The result is clamped into `[lo, hi]`.
pub fn solve(points: &[Vec3], normals: &[Vec3], lo: Vec3, hi: Vec3) -> Vec3 {
    let n = points.len() as f64;
    let c = points.iter().fold(Vec3::ZERO, |a, &p| a + p) / n;
    let mut ata = [[0.0f64; 3]; 3];
    let mut atb = [0.0f64; 3];
    for (p, nr) in points.iter().zip(normals) {
        let nv = nr.to_array();
        let d = nr.dot(*p - c);
        for i in 0..3 {
            for j in 0..3 {
                ata[i][j] += nv[i] * nv[j];
            }
            atb[i] += nv[i] * d;
        }
    }
    let (vals, vecs) = jacobi_eigen(ata);
    let max = vals.iter().cloned().fold(0.0, f64::max);
    let mut x = [0.0f64; 3];
    if max > 1e-12 {
        for k in 0..3 {
            if vals[k] < 0.01 * max {
                continue;
            }
            let proj: f64 = (0..3).map(|i| vecs[i][k] * atb[i]).sum::<f64>() / vals[k];
            for (i, xi) in x.iter_mut().enumerate() {
                *xi += vecs[i][k] * proj;
            }
        }
    }
    let r = c + vec3(x[0], x[1], x[2]);
    r.max(lo).min(hi)
}

/// Eigenvalues and eigenvectors (as columns) of a symmetric 3x3 matrix.
fn jacobi_eigen(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..16 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-15 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            let (rp, rq) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
            a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
            for row in v.iter_mut() {
                let (vkp, vkq) = (row[p], row[q]);
                row[p] = c * vkp - s * vkq;
                row[q] = s * vkp + c * vkq;
            }
        }
    }
    ([a[0][0], a[1][1], a[2][2]], v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIG: Vec3 = Vec3 {
        x: 100.0,
        y: 100.0,
        z: 100.0,
    };

    #[test]
    fn three_orthogonal_planes_give_the_corner() {
        let pts = [
            vec3(1.0, 0.3, 0.7),
            vec3(0.2, 2.0, 0.1),
            vec3(0.4, 0.5, 3.0),
        ];
        let nrm = [
            vec3(1.0, 0.0, 0.0),
            vec3(0.0, 1.0, 0.0),
            vec3(0.0, 0.0, 1.0),
        ];
        let x = solve(&pts, &nrm, -BIG, BIG);
        assert!((x - vec3(1.0, 2.0, 3.0)).length() < 1e-9);
    }

    #[test]
    fn two_planes_stay_on_the_edge_near_the_mass_point() {
        let pts = [vec3(1.0, 0.0, 5.0), vec3(0.0, 2.0, 9.0)];
        let nrm = [vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0)];
        let x = solve(&pts, &nrm, -BIG, BIG);
        assert!((x.x - 1.0).abs() < 1e-9 && (x.y - 2.0).abs() < 1e-9);
        assert!((x.z - 7.0).abs() < 1e-9);
    }

    #[test]
    fn flat_samples_keep_the_mass_point_in_plane() {
        let pts = [
            vec3(0.0, 0.0, 1.0),
            vec3(1.0, 0.0, 1.0),
            vec3(0.0, 1.0, 1.0),
        ];
        let nrm = [vec3(0.0, 0.0, 1.0); 3];
        let x = solve(&pts, &nrm, -BIG, BIG);
        assert!((x - vec3(1.0 / 3.0, 1.0 / 3.0, 1.0)).length() < 1e-9);
    }

    #[test]
    fn result_is_clamped_into_the_cell() {
        let pts = [vec3(5.0, 0.0, 0.0)];
        let nrm = [vec3(1.0, 0.0, 0.0)];
        let x = solve(&pts, &nrm, vec3(0.0, -1.0, -1.0), vec3(1.0, 1.0, 1.0));
        assert_eq!(x.x, 1.0);
    }

    #[test]
    fn jacobi_recovers_known_spectrum() {
        let (vals, _) = jacobi_eigen([[2.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 0.0, 5.0]]);
        let mut v = vals;
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(
            (v[0] - 1.0).abs() < 1e-12 && (v[1] - 3.0).abs() < 1e-12 && (v[2] - 5.0).abs() < 1e-12
        );
    }
}
