//! Exact-ID cell union without Python, coordinate snapping, or geometry dependencies.
//!
//! Input must be a conforming planar mesh: distinct point IDs are never welded and
//! unrelated cells must not geometrically overlap. Each cell is checked for a
//! simple, nondegenerate ring; exact shared edges are checked for manifoldness.
//! Global overlap detection between cells without shared edges is not performed.
//! Output rings are closed, canonicalized, and retain the supplied point IDs.
//! Shells are counterclockwise, holes clockwise. Corner contacts stay separate.
//! Minimum area removes complete polygons, including their holes, in square metres.
//!
//! Every orientation, collinearity and segment-contact decision uses the same
//! adaptive-precision predicates (`crate::predicates`) as `mesh::validate_ring`, so the
//! two validators agree on narrow and nearly collinear cells at projected (State Plane,
//! UTM) coordinate magnitudes, where a raw `f64` cross product can round a strict turn
//! to zero. Areas are shoelace sums at a ring-local origin with error-free products and
//! Neumaier compensated summation, so the area-conservation check does not drift on long,
//! high-aspect-ratio boundary rings.

use crate::predicates::{Contact, Orientation, Segment, orient2d, segment_contact};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq)]
pub enum GeometryError {
    Length {
        field: &'static str,
        expected: usize,
        actual: usize,
    },
    InvalidLinearUnit,
    InvalidMinimumArea,
    NonFinitePoint(usize),
    PointOutOfRange {
        cell: usize,
        point: usize,
    },
    InvalidRing {
        cell: usize,
        reason: &'static str,
    },
    NonManifoldEdge {
        mesh_id: u32,
        a: usize,
        b: usize,
    },
    SameSideEdge {
        mesh_id: u32,
        a: usize,
        b: usize,
    },
    BoundaryTopology,
    OrphanHole {
        mesh_id: u32,
        label: u8,
    },
    AreaMismatch {
        mesh_id: u32,
        label: u8,
    },
}
impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid fluvial geometry input: {self:?}")
    }
}
impl std::error::Error for GeometryError {}

#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    pub shell: Vec<usize>,
    pub holes: Vec<Vec<usize>>,
    pub area_m2: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct RegionGeometry {
    pub mesh_id: u32,
    pub label: u8,
    pub polygons: Vec<Polygon>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GeometryDiagnostics {
    pub cells: usize,
    pub boundary_edges: usize,
    pub rings: usize,
    pub removed_polygons: usize,
    pub removed_area_m2: f64,
    /// Validation plus shared-edge indexing and boundary extraction.
    pub boundary_seconds: f64,
    /// Tracing, hole assignment, canonicalization, and area filtering.
    pub polygonization_seconds: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
    pub regions: Vec<RegionGeometry>,
    pub diagnostics: GeometryDiagnostics,
}

#[derive(Clone, Copy)]
struct Edge {
    cell: usize,
    a: usize,
    b: usize,
    next: usize,
}

/// Neumaier's compensated sum (Kahan-Babuska): the rounding error of every addition is
/// carried in `compensation`, so the result does not drift with the number of terms.
#[derive(Debug, Clone, Copy, Default)]
struct CompensatedSum {
    sum: f64,
    compensation: f64,
}
impl CompensatedSum {
    fn add(&mut self, x: f64) {
        let t = self.sum + x;
        self.compensation += if self.sum.abs() >= x.abs() {
            (self.sum - t) + x
        } else {
            (x - t) + self.sum
        };
        self.sum = t;
    }
    fn value(self) -> f64 {
        self.sum + self.compensation
    }
}
/// `a * b` as an unevaluated sum `p + e` (Dekker's TwoProduct with Veltkamp splitting),
/// exact unless the product or a split overflows or underflows. Plain multiplications and
/// additions only, so the result is the same on every target and needs no FMA unit.
fn two_product(a: f64, b: f64) -> (f64, f64) {
    const SPLIT: f64 = 134_217_729.0; // 2^27 + 1
    fn split(v: f64) -> (f64, f64) {
        let c = SPLIT * v;
        let hi = c - (c - v);
        (hi, v - hi)
    }
    let p = a * b;
    let ((ah, al), (bh, bl)) = (split(a), split(b));
    let e = ((ah * bh - p) + ah * bl + al * bh) + al * bl;
    // A split can overflow for |v| near f64::MAX; drop the correction term there.
    (p, if e.is_finite() { e } else { 0.0 })
}
/// Knuth's error-free transformation `a - b = s + e`, exact unless `s` overflows.
fn two_diff(a: f64, b: f64) -> (f64, f64) {
    let s = a - b;
    let bb = s - a;
    let e = (a - (s - bb)) - (b + bb);
    (s, if e.is_finite() { e } else { 0.0 })
}
/// Shoelace area, positive for counterclockwise rings. Each vertex is translated to a
/// ring-local origin with error-free `two_diff` (so origin-straddling rings do not lose
/// low bits when `p - origin` rounds), multiplied via `two_product`, and summed with
/// Neumaier compensation.
fn signed_area(ring: &[usize], points: &[[f64; 2]]) -> f64 {
    let origin = points[ring[0]];
    let mut sum = CompensatedSum::default();
    for e in ring.windows(2) {
        let (p, q) = (points[e[0]], points[e[1]]);
        let (px, px_err) = two_diff(p[0], origin[0]);
        let (py, py_err) = two_diff(p[1], origin[1]);
        let (qx, qx_err) = two_diff(q[0], origin[0]);
        let (qy, qy_err) = two_diff(q[1], origin[1]);
        let (a, a_err) = two_product(px, qy);
        let (b, b_err) = two_product(py, qx);
        let (diff, diff_err) = two_diff(a, b);
        sum.add(diff);
        sum.add(diff_err);
        sum.add(a_err);
        sum.add(-b_err);
        sum.add(px * qy_err);
        sum.add(px_err * qy);
        sum.add(-(py * qx_err));
        sum.add(-(py_err * qx));
        sum.add(px_err * qy_err);
        sum.add(-(py_err * qx_err));
    }
    sum.value() * 0.5
}
/// Exact winding of a simple closed ring: the turn at its lexicographically lowest vertex,
/// a convex-hull vertex whose neighbours are never collinear with it in a ring that has no
/// zero-length edges and no backtracking adjacent edges. Uses IEEE `<`/`==` (matching
/// `mesh::validate_ring`) so `-0.0` and `+0.0` compare equal rather than ordering `-0.0 < +0.0`.
fn ring_orientation(ring: &[usize], points: &[[f64; 2]]) -> Orientation {
    let n = ring.len() - 1;
    let mut lowest = 0;
    for i in 1..n {
        let (a, b) = (points[ring[i]], points[ring[lowest]]);
        if a[0] < b[0] || (a[0] == b[0] && a[1] < b[1]) {
            lowest = i;
        }
    }
    orient2d(
        points[ring[(lowest + n - 1) % n]],
        points[ring[lowest]],
        points[ring[lowest + 1]],
    )
}
// The closed segment a-b contains p (exact).
fn on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    orient2d(a, b, p) == Orientation::Collinear
        && p[0] >= a[0].min(b[0])
        && p[0] <= a[0].max(b[0])
        && p[1] >= a[1].min(b[1])
        && p[1] <= a[1].max(b[1])
}
// The closed segments a-b and c-d share at least one point (exact; as mesh validation).
fn intersects(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    segment_contact(Segment::new(a, b), Segment::new(c, d)).is_some()
}
// 1 = strictly inside, 0 = boundary, -1 = outside. No epsilon or snapping: every
// decision is an exact orientation or coordinate comparison.
fn point_in_ring(p: [f64; 2], ring: &[usize], points: &[[f64; 2]]) -> i8 {
    let mut inside = false;
    for edge in ring.windows(2) {
        let (a, b) = (points[edge[0]], points[edge[1]]);
        if on_segment(p, a, b) {
            return 0;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) {
            // The edge crosses the horizontal line through p strictly to the right of p
            // exactly when p lies left of the upward-directed edge.
            let side = orient2d(a, b, p);
            let crosses = if b[1] > a[1] {
                side == Orientation::CounterClockwise
            } else {
                side == Orientation::Clockwise
            };
            if crosses {
                inside = !inside;
            }
        }
    }
    if inside { 1 } else { -1 }
}
fn canonicalize(ring: &mut Vec<usize>) {
    ring.pop();
    let first = ring.iter().enumerate().min_by_key(|(_, p)| *p).unwrap().0;
    ring.rotate_left(first);
    ring.push(ring[0]);
}
// Split a pinched walk at repeated vertices; this preserves each directed edge.
fn split_walk(walk: Vec<usize>) -> Result<Vec<Vec<usize>>, GeometryError> {
    let mut pending = vec![walk];
    let mut result = Vec::new();
    while let Some(walk) = pending.pop() {
        let mut seen = HashMap::new();
        let mut split = None;
        for (j, &p) in walk[..walk.len() - 1].iter().enumerate() {
            if let Some(&i) = seen.get(&p) {
                split = Some((i, j));
                break;
            }
            seen.insert(p, j);
        }
        if let Some((i, j)) = split {
            let a = walk[i..=j].to_vec();
            let mut b = walk[..=i].to_vec();
            b.extend_from_slice(&walk[j + 1..]);
            if a.len() < 4 || b.len() < 4 {
                return Err(GeometryError::BoundaryTopology);
            }
            pending.push(a);
            pending.push(b);
        } else {
            result.push(walk);
        }
    }
    Ok(result)
}

fn validate_points(points: &[[f64; 2]]) -> Result<(), GeometryError> {
    for (i, p) in points.iter().enumerate() {
        if !p[0].is_finite() || !p[1].is_finite() {
            return Err(GeometryError::NonFinitePoint(i));
        }
    }
    Ok(())
}

// One shared implementation for diagnostics and strict polygon construction.
// Global coordinate finiteness must be checked before calling this helper.
fn checked_ring(
    points: &[[f64; 2]],
    source: &[usize],
    cell: usize,
) -> Result<(Vec<usize>, f64), GeometryError> {
    let mut ring = source.to_vec();
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    if ring.len() < 3 {
        return Err(GeometryError::InvalidRing {
            cell,
            reason: "fewer than three points",
        });
    }
    let mut seen = HashSet::new();
    for &p in &ring {
        if p >= points.len() {
            return Err(GeometryError::PointOutOfRange { cell, point: p });
        }
        if !seen.insert(p) {
            return Err(GeometryError::InvalidRing {
                cell,
                reason: "repeated point ID",
            });
        }
    }
    ring.push(ring[0]);
    for e in ring.windows(2) {
        if points[e[0]] == points[e[1]] {
            return Err(GeometryError::InvalidRing {
                cell,
                reason: "zero-length edge",
            });
        }
    }
    let len = ring.len() - 1;
    for i in 0..len {
        // Adjacent edges may not double back along the same segment: a collinear overlap
        // of positive length, exactly as mesh validation rejects a backtracking edge.
        let (a, b, c) = (
            points[ring[i]],
            points[ring[(i + 1) % len]],
            points[ring[(i + 2) % len]],
        );
        if segment_contact(Segment::new(a, b), Segment::new(b, c)) == Some(Contact::Collinear) {
            return Err(GeometryError::InvalidRing {
                cell,
                reason: "overlapping adjacent edges",
            });
        }
        for j in i + 1..len {
            if j == i + 1 || (i == 0 && j == len - 1) {
                continue;
            }
            if intersects(
                points[ring[i]],
                points[ring[i + 1]],
                points[ring[j]],
                points[ring[j + 1]],
            ) {
                return Err(GeometryError::InvalidRing {
                    cell,
                    reason: "self-intersection",
                });
            }
        }
    }
    // A simple ring has zero area exactly when all its vertices are collinear; decide that
    // with the exact predicate, as mesh validation does, not from a rounded area.
    let collinear = ring[2..len]
        .iter()
        .all(|&p| orient2d(points[ring[0]], points[ring[1]], points[p]) == Orientation::Collinear);
    let area = signed_area(&ring, points);
    if collinear || !area.is_finite() || area == 0.0 {
        return Err(GeometryError::InvalidRing {
            cell,
            reason: "nonfinite or zero area",
        });
    }
    if ring_orientation(&ring, points) == Orientation::Clockwise {
        ring.reverse();
    }
    Ok((ring, area.abs()))
}

/// Identify malformed cell rings in deterministic input-index order.
///
/// Empty reports mean every supplied ring is individually valid; this does not
/// establish global mesh manifoldness or detect overlap between different cells.
/// No geometry is repaired. Invalid rings are reported as `(cell_index, reason)`.
/// Nonfinite global coordinates and out-of-range point references are structural
/// errors and abort validation rather than becoming quarantine candidates.
pub fn validate_cells(
    points: &[[f64; 2]],
    cell_rings: &[Vec<usize>],
) -> Result<Vec<(usize, String)>, GeometryError> {
    validate_points(points)?;
    let mut invalid = Vec::new();
    for (cell, ring) in cell_rings.iter().enumerate() {
        match checked_ring(points, ring, cell) {
            Ok(_) => {}
            Err(GeometryError::InvalidRing { reason, .. }) => {
                invalid.push((cell, reason.to_string()))
            }
            Err(error) => return Err(error),
        }
    }
    Ok(invalid)
}

/// Polygonize all supplied labels independently within each mesh.
///
/// Rings may be open or closed, clockwise or counterclockwise. Input array order
/// affects neither output ring order nor winding. Unit factor is metres per
/// coordinate unit (1 for metres; 0.3048 for international feet).
pub fn polygonize(
    points: &[[f64; 2]],
    cell_rings: &[Vec<usize>],
    mesh_ids: &[u32],
    labels: &[u8],
    linear_unit_to_m: f64,
    min_area_m2: f64,
) -> Result<Geometry, GeometryError> {
    let start = Instant::now();
    let n = cell_rings.len();
    for (field, actual) in [("mesh_ids", mesh_ids.len()), ("labels", labels.len())] {
        if actual != n {
            return Err(GeometryError::Length {
                field,
                expected: n,
                actual,
            });
        }
    }
    let factor = linear_unit_to_m * linear_unit_to_m;
    if !linear_unit_to_m.is_finite()
        || linear_unit_to_m <= 0.0
        || !factor.is_finite()
        || factor == 0.0
    {
        return Err(GeometryError::InvalidLinearUnit);
    }
    if !min_area_m2.is_finite() || min_area_m2 < 0.0 {
        return Err(GeometryError::InvalidMinimumArea);
    }
    validate_points(points)?;
    let mut edges = Vec::<Edge>::new();
    let mut edge_map: HashMap<(u32, usize, usize), Vec<usize>> = HashMap::new();
    let mut expected_area = BTreeMap::<(u32, u8), CompensatedSum>::new();
    for (cell, source) in cell_rings.iter().enumerate() {
        let (ring, area) = checked_ring(points, source, cell)?;
        let scaled = area * factor;
        if !scaled.is_finite() || scaled == 0.0 {
            return Err(GeometryError::InvalidRing {
                cell,
                reason: "nonfinite or zero area",
            });
        }
        let len = ring.len() - 1;
        expected_area
            .entry((mesh_ids[cell], labels[cell]))
            .or_default()
            .add(area);
        let offset = edges.len();
        for i in 0..len {
            let (a, b) = (ring[i], ring[i + 1]);
            let key = (mesh_ids[cell], a.min(b), a.max(b));
            let row = edge_map.entry(key).or_default();
            row.push(edges.len());
            if row.len() > 2 {
                return Err(GeometryError::NonManifoldEdge {
                    mesh_id: key.0,
                    a: key.1,
                    b: key.2,
                });
            }
            edges.push(Edge {
                cell,
                a,
                b,
                next: offset + (i + 1) % len,
            });
        }
    }
    let mut twins = vec![None; edges.len()];
    for (&(mesh_id, a, b), row) in &edge_map {
        if row.len() == 2 {
            let (i, j) = (row[0], row[1]);
            if edges[i].a != edges[j].b || edges[i].b != edges[j].a {
                return Err(GeometryError::SameSideEdge { mesh_id, a, b });
            }
            twins[i] = Some(j);
            twins[j] = Some(i);
        }
    }
    let boundary: Vec<bool> = edges
        .iter()
        .enumerate()
        .map(|(i, e)| twins[i].is_none_or(|j| labels[edges[j].cell] != labels[e.cell]))
        .collect();
    let mut diagnostics = GeometryDiagnostics {
        cells: n,
        boundary_edges: boundary.iter().filter(|&&v| v).count(),
        ..Default::default()
    };
    diagnostics.boundary_seconds = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let mut seen = vec![false; edges.len()];
    let mut region_rings = BTreeMap::<(u32, u8), Vec<Vec<usize>>>::new();
    for initial in 0..edges.len() {
        if !boundary[initial] || seen[initial] {
            continue;
        }
        let cell = edges[initial].cell;
        let key = (mesh_ids[cell], labels[cell]);
        let mut walk = vec![edges[initial].a];
        let mut current = initial;
        loop {
            if seen[current] {
                return Err(GeometryError::BoundaryTopology);
            }
            seen[current] = true;
            walk.push(edges[current].b);
            let mut next = edges[current].next;
            let mut steps = 0;
            while !boundary[next] {
                next = edges[twins[next].ok_or(GeometryError::BoundaryTopology)?].next;
                steps += 1;
                if steps > edges.len() {
                    return Err(GeometryError::BoundaryTopology);
                }
            }
            if next == initial {
                break;
            }
            current = next;
        }
        if walk.first() != walk.last() {
            return Err(GeometryError::BoundaryTopology);
        }
        for mut ring in split_walk(walk)? {
            let scaled = signed_area(&ring, points) * factor;
            if ring.len() < 4
                || ring_orientation(&ring, points) == Orientation::Collinear
                || !scaled.is_finite()
                || scaled == 0.0
            {
                return Err(GeometryError::BoundaryTopology);
            }
            canonicalize(&mut ring);
            region_rings.entry(key).or_default().push(ring);
            diagnostics.rings += 1;
        }
    }
    let mut regions = Vec::new();
    let mut removed_area = CompensatedSum::default();
    for ((mesh_id, label), mut rings) in region_rings {
        // Fix arithmetic order as well as final ring order: successive floating
        // hole-area subtractions must not depend on source cell enumeration.
        rings.sort();
        let mut polygons = Vec::<Polygon>::new();
        // Shell area less hole areas per polygon, and over the whole region, compensated.
        let mut polygon_areas = Vec::<CompensatedSum>::new();
        let mut actual = CompensatedSum::default();
        let mut holes = Vec::new();
        for ring in rings {
            let mag = signed_area(&ring, points).abs() * factor;
            match ring_orientation(&ring, points) {
                Orientation::CounterClockwise => {
                    polygons.push(Polygon {
                        shell: ring,
                        holes: Vec::new(),
                        area_m2: mag,
                    });
                    let mut sum = CompensatedSum::default();
                    sum.add(mag);
                    polygon_areas.push(sum);
                    actual.add(mag);
                }
                Orientation::Clockwise => {
                    holes.push((ring, mag));
                    actual.add(-mag);
                }
                Orientation::Collinear => return Err(GeometryError::BoundaryTopology),
            }
        }
        for (hole, area) in holes {
            let mut containers = Vec::new();
            for (i, polygon) in polygons.iter().enumerate() {
                let relation = hole[..hole.len() - 1]
                    .iter()
                    .map(|&p| point_in_ring(points[p], &polygon.shell, points))
                    .find(|&r| r != 0);
                if relation == Some(1) {
                    containers.push(i);
                }
            }
            let owner = containers
                .into_iter()
                .min_by(|&a, &b| {
                    // Use shell area, before subtraction of other holes.
                    signed_area(&polygons[a].shell, points)
                        .abs()
                        .total_cmp(&signed_area(&polygons[b].shell, points).abs())
                })
                .ok_or(GeometryError::OrphanHole { mesh_id, label })?;
            polygon_areas[owner].add(-area);
            polygons[owner].holes.push(hole);
        }
        for (polygon, area) in polygons.iter_mut().zip(&polygon_areas) {
            polygon.area_m2 = area.value();
        }
        let actual = actual.value();
        let expected = expected_area[&(mesh_id, label)].value() * factor;
        if !actual.is_finite()
            || !expected.is_finite()
            || (actual - expected).abs() > expected.abs().max(1.0) * 1e-9
            || polygons
                .iter()
                .any(|p| !p.area_m2.is_finite() || p.area_m2 <= 0.0)
        {
            return Err(GeometryError::AreaMismatch { mesh_id, label });
        }
        for polygon in &mut polygons {
            polygon.holes.sort();
        }
        polygons.sort_by(|a, b| a.shell.cmp(&b.shell));
        polygons.retain(|p| {
            if p.area_m2 < min_area_m2 {
                diagnostics.removed_polygons += 1;
                removed_area.add(p.area_m2);
                false
            } else {
                true
            }
        });
        regions.push(RegionGeometry {
            mesh_id,
            label,
            polygons,
        });
    }
    diagnostics.removed_area_m2 = removed_area.value();
    diagnostics.polygonization_seconds = start.elapsed().as_secs_f64();
    Ok(Geometry {
        regions,
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // US State Plane (feet) magnitudes. C lies strictly right of the directed line A -> B
    // (the exact determinant is negative), but the raw f64 cross product rounds both of
    // its products to the same double and returns exactly zero: a false collinearity.
    const A: [f64; 2] = [3_000_001.147_926_286, 10_000_001.087_451_553];
    const B: [f64; 2] = [3_000_017.410_893_513_4, 10_000_013.666_932_44];
    const C: [f64; 2] = [3_000_011.662_087_667_7, 10_000_009.220_204_346];

    /// The cross product and area this module used before adopting `crate::predicates`.
    fn raw_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    }
    fn raw_on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
        raw_cross(a, b, p) == 0.0
            && p[0] >= a[0].min(b[0])
            && p[0] <= a[0].max(b[0])
            && p[1] >= a[1].min(b[1])
            && p[1] <= a[1].max(b[1])
    }
    fn uncompensated_signed_area(ring: &[usize], points: &[[f64; 2]]) -> f64 {
        let origin = points[ring[0]];
        ring.windows(2)
            .map(|e| raw_cross(origin, points[e[0]], points[e[1]]))
            .sum::<f64>()
            * 0.5
    }

    /// Every double of magnitude at least 2^21 is a multiple of 2^-31, so these
    /// coordinates map exactly onto an integer lattice where i128 arithmetic is exact.
    fn lattice(v: f64) -> i128 {
        let scaled = v * 2f64.powi(31);
        assert!(v.abs() >= 2f64.powi(21) && scaled.fract() == 0.0, "{v}");
        scaled as i128
    }
    fn exact_orientation(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Orientation {
        let [a, b, c] = [a, b, c].map(|p| [lattice(p[0]), lattice(p[1])]);
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        match det.signum() {
            1 => Orientation::CounterClockwise,
            -1 => Orientation::Clockwise,
            _ => Orientation::Collinear,
        }
    }
    /// Exact signed shoelace area, rounded once to f64.
    fn exact_signed_area(ring: &[usize], points: &[[f64; 2]]) -> f64 {
        let o = [lattice(points[ring[0]][0]), lattice(points[ring[0]][1])];
        let twice: i128 = ring
            .windows(2)
            .map(|e| {
                let p = [
                    lattice(points[e[0]][0]) - o[0],
                    lattice(points[e[0]][1]) - o[1],
                ];
                let q = [
                    lattice(points[e[1]][0]) - o[0],
                    lattice(points[e[1]][1]) - o[1],
                ];
                p[0] * q[1] - p[1] * q[0]
            })
            .sum();
        twice as f64 / 2f64.powi(63)
    }

    #[test]
    fn exact_predicate_sees_the_turn_raw_cross_rounds_to_zero() {
        assert_eq!(raw_cross(A, B, C), 0.0, "fixture must defeat raw f64");
        assert_eq!(exact_orientation(A, B, C), Orientation::Clockwise);
        for (p, q, r) in [(A, B, C), (B, C, A), (C, A, B), (B, A, C), (A, C, B)] {
            assert_eq!(orient2d(p, q, r), exact_orientation(p, q, r));
        }
        // C is inside the bounding box of A-B, so the raw test called it a point of A-B.
        assert!(raw_on_segment(C, A, B));
        assert!(!on_segment(C, A, B));
        // A true interior point on a State Plane segment: B is the exact midpoint of A -> B2
        // (B2 - A = 2 * (B - A) is exact on the f64 lattice, whereas (A + B)/2 rounds by 0.5 ULP).
        let b2 = [A[0] + 2.0 * (B[0] - A[0]), A[1] + 2.0 * (B[1] - A[1])];
        assert_eq!(exact_orientation(A, b2, B), Orientation::Collinear);
        assert!(on_segment(B, A, b2));
        // Segment contact through C: the raw test reported a touch, the exact one none
        // unless the segment actually reaches A-B.
        let far = [C[0] + 2.0 * (B[1] - A[1]), C[1] - 2.0 * (B[0] - A[0])];
        assert!(!intersects(A, B, C, far));
        assert!(intersects(A, b2, B, far));
    }

    #[test]
    fn thin_state_plane_triangle_is_valid_and_wound_exactly() {
        let points = vec![A, B, C];
        // The raw shoelace sum is zero, so this cell used to be rejected as zero-area.
        assert_eq!(uncompensated_signed_area(&[0, 1, 2, 0], &points), 0.0);
        let exact = exact_signed_area(&[0, 1, 2, 0], &points);
        assert!(exact < 0.0);
        let area = signed_area(&[0, 1, 2, 0], &points);
        assert!(
            (area - exact).abs() <= exact.abs() * 1e-15,
            "{area} vs {exact}"
        );
        assert_eq!(
            ring_orientation(&[0, 1, 2, 0], &points),
            Orientation::Clockwise
        );

        assert!(
            validate_cells(&points, &[vec![0, 1, 2]])
                .unwrap()
                .is_empty()
        );
        let g = polygonize(&points, &[vec![0, 1, 2]], &[0], &[1], 1.0, 0.0).unwrap();
        let polygon = &g.regions[0].polygons[0];
        // Clockwise input becomes a counterclockwise shell.
        assert_eq!(polygon.shell, vec![0, 2, 1, 0]);
        assert!((polygon.area_m2 + exact).abs() <= exact.abs() * 1e-15);
    }

    #[test]
    fn near_touch_at_state_plane_scale_is_not_a_self_intersection() {
        // A simple dart: C sits a sub-micrometre distance right of the nonadjacent edge
        // A-B. The raw predicate saw C on A-B and reported a self-intersection.
        let d = [C[0] + 2.0 * (B[1] - A[1]), C[1] - 2.0 * (B[0] - A[0])];
        let points = vec![A, B, C, d];
        assert!(raw_on_segment(points[2], points[0], points[1]));
        assert!(
            validate_cells(&points, &[vec![0, 1, 2, 3]])
                .unwrap()
                .is_empty()
        );
        let exact = exact_signed_area(&[0, 1, 2, 3, 0], &points);
        let area = signed_area(&[0, 1, 2, 3, 0], &points);
        assert!((area - exact).abs() <= exact.abs() * 1e-15);
        let winding = if exact > 0.0 {
            Orientation::CounterClockwise
        } else {
            Orientation::Clockwise
        };
        assert_eq!(ring_orientation(&[0, 1, 2, 3, 0], &points), winding);

        // A vertex exactly on a nonadjacent edge (B is the exact midpoint of A -> b2)
        // is still a self-intersection.
        let b2 = [A[0] + 2.0 * (B[0] - A[0]), A[1] + 2.0 * (B[1] - A[1])];
        let e = [A[0] + 2.0 * (B[1] - A[1]), A[1] - 2.0 * (B[0] - A[0])];
        let touching = vec![A, b2, d, B, e];
        assert_eq!(
            validate_cells(&touching, &[vec![0, 1, 2, 3, 4]]).unwrap(),
            vec![(0, "self-intersection".to_string())]
        );
    }

    #[test]
    fn point_in_ring_classifies_a_near_boundary_point_exactly() {
        let left = [C[0] - 2.0 * (B[1] - A[1]), C[1] + 2.0 * (B[0] - A[0])];
        let right = [C[0] + 2.0 * (B[1] - A[1]), C[1] - 2.0 * (B[0] - A[0])];
        let points = vec![A, B, left, right, C];
        // Raw f64 put C on edge A-B (boundary, 0) of both triangles.
        assert!(raw_on_segment(C, A, B));
        for ring in [vec![0, 1, 2, 0], vec![0, 2, 1, 0]] {
            assert_eq!(point_in_ring(C, &ring, &points), -1, "{ring:?}");
        }
        for ring in [vec![0, 1, 3, 0], vec![0, 3, 1, 0]] {
            assert_eq!(point_in_ring(C, &ring, &points), 1, "{ring:?}");
        }
        // B is the exact midpoint of A -> B2, so point_in_ring classifies it as boundary (0).
        let b2 = [A[0] + 2.0 * (B[0] - A[0]), A[1] + 2.0 * (B[1] - A[1])];
        let pts_b2 = vec![A, b2, right];
        assert_eq!(point_in_ring(B, &[0, 1, 2, 0], &pts_b2), 0);
    }

    #[test]
    fn compensated_sum_and_two_product_are_exact_where_plain_arithmetic_is_not() {
        let mut sum = CompensatedSum::default();
        for x in [1.0, 1e100, 1.0, -1e100] {
            sum.add(x);
        }
        assert_eq!(sum.value(), 2.0);
        assert_eq!([1.0, 1e100, 1.0, -1e100].iter().sum::<f64>(), 0.0);

        let (a, b) = (C[0] - A[0], B[1] - A[1]);
        let (p, e) = two_product(a, b);
        assert_ne!(e, 0.0, "the product must need more than 53 bits");
        let la = lattice(C[0]) - lattice(A[0]);
        let lb = lattice(B[1]) - lattice(A[1]);
        let exact = la * lb; // units of 2^-62
        let scale = 2f64.powi(62);
        assert_eq!(lattice_scaled(p, scale) + lattice_scaled(e, scale), exact);
    }
    fn lattice_scaled(v: f64, scale: f64) -> i128 {
        let s = v * scale;
        assert_eq!(s.fract(), 0.0);
        s as i128
    }

    /// A 100 km corridor 0.3 ft wide that meanders 60 km across a State Plane origin:
    /// 100,000 narrow cells, one 200,002-vertex boundary ring. Fan terms of the shoelace
    /// sum reach 1e9 and more while the area is 3e4, so the uncompensated sum drifts past
    /// the 1e-9 area-conservation tolerance; the compensated sum does not.
    #[test]
    fn long_meandering_corridor_conserves_area_at_state_plane_origin() {
        const N: usize = 100_000;
        const PERIOD: usize = N / 20; // ten meanders
        let (x0, y0, amplitude, width) = (3_000_000.0, 10_000_000.0, 60_000.0, 0.3);
        // Triangle wave from IEEE-exact operations only, so the fixture is the same on
        // every platform (no libm).
        let lower: Vec<[f64; 2]> = (0..=N)
            .map(|i| {
                let k = i % (2 * PERIOD);
                let k = if k < PERIOD { k } else { 2 * PERIOD - k };
                [x0 + i as f64, y0 + amplitude * k as f64 / PERIOD as f64]
            })
            .collect();
        let mut points = lower.clone();
        points.extend(lower.iter().map(|p| [p[0], p[1] + width]));
        let cells: Vec<Vec<usize>> = (0..N)
            .map(|i| vec![i, i + 1, N + 2 + i, N + 1 + i])
            .collect();
        let mut shell: Vec<usize> = (0..=N).collect();
        shell.extend((N + 1..=2 * N + 1).rev());
        shell.push(0);

        let exact = exact_signed_area(&shell, &points);
        assert!(exact > 0.0);
        let old = uncompensated_signed_area(&shell, &points);
        let old_error = (old - exact).abs() / exact;
        assert!(
            old_error > 1e-9,
            "fixture must defeat the old sum: {old_error:e}"
        );
        let new_error = (signed_area(&shell, &points) - exact).abs() / exact;
        assert!(new_error <= 1e-14, "{new_error:e}");

        let g = polygonize(&points, &cells, &vec![7; N], &vec![1; N], 1.0, 0.0).unwrap();
        assert_eq!(g.regions.len(), 1);
        let polygons = &g.regions[0].polygons;
        assert_eq!(polygons.len(), 1);
        assert_eq!(polygons[0].shell, shell);
        assert!(polygons[0].holes.is_empty());
        assert!((polygons[0].area_m2 - exact).abs() / exact <= 1e-14);
    }

    #[test]
    fn negative_zero_collinear_vertex_does_not_flip_ring_orientation() {
        // Clockwise 1.0 m^2 cell with a collinear [-0.0, 1.0] vertex between [+0.0, 0.0] and [+0.0, 2.0].
        // Using f64::total_cmp would pick [-0.0, 1.0] as lowest and misclassify winding as Collinear.
        let points = vec![[0.0, 0.0], [-0.0, 1.0], [0.0, 2.0], [0.5, 2.0], [0.5, 0.0]];
        let ring = vec![0, 1, 2, 3, 4];
        assert!(
            validate_cells(&points, std::slice::from_ref(&ring))
                .unwrap()
                .is_empty()
        );
        let g = polygonize(&points, &[ring], &[0], &[1], 1.0, 0.0).unwrap();
        assert_eq!(g.regions.len(), 1);
        assert_eq!(g.regions[0].polygons.len(), 1);
        assert!((g.regions[0].polygons[0].area_m2 - 1.0).abs() <= 1e-15);
    }

    #[test]
    fn origin_straddling_thin_triangles_conserve_sign_and_rotation_invariance() {
        let u = 2f64.powi(-49);
        // 1. Strictly CCW triangle straddling the origin where plain p - origin rounds and flips sign.
        let pts_ccw = vec![
            [-10.0, -10.0],
            [10.0 + u, 10.0 + 3.0 * u],
            [10.0 - 2.0 * u, 10.0 + u],
        ];
        assert!(
            validate_cells(&pts_ccw, &[vec![0, 1, 2]])
                .unwrap()
                .is_empty()
        );
        assert!(signed_area(&[0, 1, 2, 0], &pts_ccw) > 0.0);
        let g = polygonize(&pts_ccw, &[vec![0, 1, 2]], &[0], &[1], 1.0, 0.0).unwrap();
        assert_eq!(g.regions[0].polygons.len(), 1);
        assert!(g.regions[0].polygons[0].area_m2 > 0.0);

        // 2. Cyclic rotations of an origin-straddling sliver must all validate and polygonize.
        let pts_sliver = vec![[-10.0, -10.0], [10.0, 10.0], [10.0 + u, 10.0]];
        for rot in [vec![0, 1, 2], vec![1, 2, 0], vec![2, 0, 1]] {
            assert!(
                validate_cells(&pts_sliver, std::slice::from_ref(&rot))
                    .unwrap()
                    .is_empty(),
                "rotation {rot:?} rejected"
            );
            let g_rot = polygonize(&pts_sliver, &[rot], &[0], &[1], 1.0, 0.0).unwrap();
            assert_eq!(g_rot.regions[0].polygons.len(), 1);
            assert!(g_rot.regions[0].polygons[0].area_m2 > 0.0);
        }
    }

    #[test]
    fn scaled_area_underflow_is_rejected_as_invalid_ring() {
        let pts = vec![[0.0, 0.0], [1e-100, 0.0], [0.0, 1e-100]];
        let err = polygonize(&pts, &[vec![0, 1, 2]], &[0], &[1], 1e-100, 0.0).unwrap_err();
        assert_eq!(
            err,
            GeometryError::InvalidRing {
                cell: 0,
                reason: "nonfinite or zero area",
            }
        );
    }

    #[test]
    fn large_product_pair_subtracts_before_accumulating() {
        let pts = vec![[0.0, 0.0], [1e154, 0.0], [1e154, 1e154], [9e153, 1e154]];
        assert!(
            validate_cells(&pts, &[vec![0, 1, 2, 3]])
                .unwrap()
                .is_empty()
        );
        let area = signed_area(&[0, 1, 2, 3, 0], &pts);
        assert!(area.is_finite() && (area - 5.5e307).abs() / 5.5e307 < 1e-14);
    }
}
