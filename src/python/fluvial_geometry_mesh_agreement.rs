//! `fluvial_geometry::validate_cells` and `mesh::validate_ring` decide ring validity with
//! the same exact predicates, so they must agree on every ring both accept as input
//! (distinct points, no zero-length edges), including narrow and nearly collinear cells
//! at projected-coordinate magnitudes where raw `f64` arithmetic decides wrongly.

use super::fluvial_geometry::validate_cells;
use crate::mesh::validate_ring;

fn agree(points: &[[f64; 2]], ring: &[usize]) -> bool {
    let fluvial = validate_cells(points, &[ring.to_vec()]).unwrap().is_empty();
    let closed = ring.iter().chain(&ring[..1]).map(|&i| points[i]);
    let mesh = validate_ring(closed).is_ok();
    assert_eq!(
        fluvial,
        mesh,
        "{:?}",
        ring.iter().map(|&i| points[i]).collect::<Vec<_>>()
    );
    fluvial
}

// State Plane fixture shared with the fluvial_geometry unit tests: the raw cross product
// of (A, B, C) is exactly zero although C is strictly right of A -> B.
const A: [f64; 2] = [3_000_001.147_926_286, 10_000_001.087_451_553];
const B: [f64; 2] = [3_000_017.410_893_513_4, 10_000_013.666_932_44];
const C: [f64; 2] = [3_000_011.662_087_667_7, 10_000_009.220_204_346];

#[test]
fn validators_agree_on_state_plane_cells_raw_f64_misjudged() {
    // B is the exact lattice midpoint of A -> b2 (whereas (A + B)/2 rounds by 0.5 ULP).
    let b2 = [A[0] + 2.0 * (B[0] - A[0]), A[1] + 2.0 * (B[1] - A[1])];
    let d = [C[0] + 2.0 * (B[1] - A[1]), C[1] - 2.0 * (B[0] - A[0])];
    let left = [C[0] - 2.0 * (B[1] - A[1]), C[1] + 2.0 * (B[0] - A[0])];
    let points = [A, B, C, d, b2, left];
    // Thin triangle (raw area zero) and near-touching dart: both valid.
    assert!(agree(&points, &[0, 1, 2]));
    assert!(agree(&points, &[2, 1, 0]));
    assert!(agree(&points, &[0, 1, 2, 3]));
    // A forward collinear vertex (B on A -> b2) is allowed.
    assert!(agree(&points, &[0, 1, 4, 3]));
    // Exactly collinear triangle, backtracking edge, and exact vertex-on-edge touch.
    assert!(!agree(&points, &[0, 1, 4]));
    assert!(!agree(&points, &[0, 4, 1, 3]));
    assert!(!agree(&points, &[0, 4, 3, 1, 5]));
}

/// Random rings near (3e6, 1e7) whose vertices are on, or within an ulp or two of, the
/// lines through other vertices: every accept and reject must match.
#[test]
fn validators_agree_on_random_near_degenerate_state_plane_rings() {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let (mut valid, mut invalid) = (0, 0);
    for _ in 0..20_000 {
        let base = [3_000_000.0 + next() * 100.0, 10_000_000.0 + next() * 100.0];
        let a = [base[0] + next() * 20.0, base[1] + next() * 20.0];
        let b = [base[0] + next() * 20.0, base[1] + next() * 20.0];
        let t = next() * 1.4 - 0.2;
        let on = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
        let c = [base[0] + next() * 20.0, base[1] + next() * 20.0];
        let points = [a, b, on, c];
        if points
            .iter()
            .enumerate()
            .any(|(i, p)| points[..i].contains(p))
        {
            continue;
        }
        for ring in [
            &[0, 1, 2][..],
            &[0, 2, 1],
            &[0, 1, 2, 3],
            &[0, 1, 3, 2],
            &[0, 2, 1, 3],
            &[2, 3, 0, 1],
        ] {
            if agree(&points, ring) {
                valid += 1;
            } else {
                invalid += 1;
            }
        }
    }
    // Both outcomes are exercised.
    assert!(valid > 1_000 && invalid > 1_000, "{valid} {invalid}");
}

#[test]
fn validators_agree_on_negative_zero_origin_straddling_and_rotations() {
    let u = 2f64.powi(-49);
    // Negative-zero collinear vertex on a valid clockwise polygon.
    let neg_zero_pts = [[0.0, 0.0], [-0.0, 1.0], [0.0, 2.0], [0.5, 2.0], [0.5, 0.0]];
    for rot in [
        [0, 1, 2, 3, 4],
        [1, 2, 3, 4, 0],
        [2, 3, 4, 0, 1],
        [4, 3, 2, 1, 0],
    ] {
        assert!(agree(&neg_zero_pts, &rot));
    }

    // Origin-straddling narrow triangles across all cyclic rotations.
    for pts in [
        [
            [-10.0, -10.0],
            [10.0 + u, 10.0 + 3.0 * u],
            [10.0 - 2.0 * u, 10.0 + u],
        ],
        [[-10.0, -10.0], [10.0, 10.0], [10.0 + u, 10.0]],
    ] {
        for rot in [
            [0, 1, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
            [1, 0, 2],
            [0, 2, 1],
        ] {
            assert!(agree(&pts, &rot));
        }
    }
}
