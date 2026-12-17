//! Section of a triangulated solid, in project metres. Both renderers use
//! these exact caps. Source geometry and camera translations remain separate.
use crate::quellen::P;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

type Key = [i64; 3];
type XY = [f64; 2];
type Triangle = [P; 3];
type Planes = [Option<f64>; 3];
const EPS: f64 = 1e-6;
const OPEN: &str = "Körper offen oder nicht eindeutig geschlossen · keine Fläche";
const INVALID: &str = "Schnittkontur nicht eindeutig · keine Fläche";
pub fn valid(planes: Planes) -> bool {
    planes
        .into_iter()
        .flatten()
        .all(|v| v.is_finite() && v.abs() < 1e9)
}
#[derive(Serialize, Default)]
pub struct Section {
    pub axis: usize,
    pub level: f64,
    pub warning: Option<&'static str>,
    pub net: Option<f64>,
    pub gross: f64,
    pub openings: f64,
    pub rings: Vec<Ring>,
    pub triangles: Vec<Triangle>,
}
#[derive(Serialize)]
pub struct Ring {
    pub hole: bool,
    pub points: Vec<P>,
    pub lengths: Vec<f64>,
    pub perimeter: f64,
    pub area: f64,
}
impl Ring {
    pub fn edges(&self) -> impl Iterator<Item = (P, P)> + '_ {
        self.points
            .iter()
            .copied()
            .zip(self.points.iter().copied().cycle().skip(1))
    }
}
fn key(p: P) -> Key {
    p.map(|v| (v / EPS).round() as i64)
}
fn point(k: Key) -> P {
    k.map(|v| v as f64 * EPS)
}
fn ordered(a: Key, b: Key) -> (Key, Key) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}
fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}
fn between(a: Key, b: Key, p: Key) -> bool {
    let (a, b, p) = (point(a), point(b), point(p));
    let len = dist(a, b);
    let dot = (0..3).map(|i| (p[i] - a[i]) * (b[i] - a[i])).sum::<f64>();
    let t = dot / (len * len);
    t > 0. && t < 1. && dist(p, std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))) <= 1.5 * EPS
}
// Prism caps and IFC tessellations may subdivide one side of a shared edge.
// Pair equal edges first, then split outstanding edges only at actual vertices.
fn closed(faces: &[Triangle]) -> bool {
    let mut counts = BTreeMap::new();
    for f in faces {
        let [a, b, c] = f.map(key);
        if a == b || b == c || c == a || between(a, b, c) || between(a, c, b) || between(b, c, a) {
            continue;
        }
        for e in [ordered(a, b), ordered(b, c), ordered(a, c)] {
            let n = counts.entry(e).or_insert(0u8);
            *n += 1;
            if *n > 2 {
                return false;
            }
        }
    }
    if counts.is_empty() {
        return false;
    }
    let mut pending = BTreeSet::new();
    let mut nodes = BTreeMap::<Key, BTreeSet<Key>>::new();
    for ((a, b), n) in counts {
        if n == 1 {
            pending.insert((a, b));
            nodes.entry(a).or_default().insert(b);
            nodes.entry(b).or_default().insert(a);
        }
    }
    while let Some(&(a, b)) = pending.first() {
        let Some(&c) = nodes[&a]
            .iter()
            .find(|&&c| c != b && (between(a, b, c) || between(a, c, b)))
        else {
            return false;
        };
        for end in [b, c] {
            pending.remove(&ordered(a, end));
            nodes.get_mut(&a).unwrap().remove(&end);
            nodes.get_mut(&end).unwrap().remove(&a);
        }
        let edge = ordered(b, c);
        if pending.remove(&edge) {
            nodes.get_mut(&b).unwrap().remove(&c);
            nodes.get_mut(&c).unwrap().remove(&b);
        } else {
            pending.insert(edge);
            nodes.entry(b).or_default().insert(c);
            nodes.entry(c).or_default().insert(b);
        }
    }
    true
}

fn contours(faces: &[Triangle], axis: usize, h: f64) -> Option<Vec<Vec<XY>>> {
    let mut lines = BTreeSet::new();
    for f in faces {
        let mut ends = vec![];
        for j in 0..3 {
            let (mut a, mut b) = (f[j], f[(j + 1) % 3]);
            if a[axis] > b[axis] {
                std::mem::swap(&mut a, &mut b)
            }
            // Half-open interval: evaluate through the retained half-space.
            if a[axis] < h && b[axis] >= h {
                let t = (h - a[axis]) / (b[axis] - a[axis]);
                ends.push(key(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)));
            }
        }
        if let [a, b] = ends.as_slice() {
            let edge = ordered(*a, *b);
            if a != b && !lines.insert(edge) {
                lines.remove(&edge);
            }
        }
    }
    let mut graph = BTreeMap::<Key, Vec<Key>>::new();
    for (a, b) in lines {
        graph.entry(a).or_default().push(b);
        graph.entry(b).or_default().push(a);
    }
    if graph.values().any(|v| v.len() != 2) {
        return None;
    }
    let mut rings = vec![];
    while let Some(&start) = graph.keys().next() {
        let (mut prev, mut at) = (start, start);
        let mut ring = vec![];
        loop {
            let p = point(at);
            ring.push([p[(axis + 1) % 3], p[(axis + 2) % 3]]);
            let next = graph.remove(&at)?;
            (prev, at) = (at, if next[0] == prev { next[1] } else { next[0] });
            if at == start {
                break;
            }
        }
        if ring.len() < 3 {
            return None;
        }
        rings.push(ring)
    }
    Some(rings)
}
fn twice(a: XY, b: XY, c: XY) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn fill(s: &mut Section, raw: Vec<Vec<XY>>, planes: Planes) -> Option<()> {
    if raw.is_empty() {
        return Some(());
    }
    let (u, v) = ((s.axis + 1) % 3, (s.axis + 2) % 3);
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in raw.iter().flatten() {
        for j in 0..2 {
            lo[j] = lo[j].min(p[j] - 0.01);
            hi[j] = hi[j].max(p[j] + 0.01);
        }
    }
    let [x, y] = lo;
    let a = hi[0].min(planes[u].unwrap_or(hi[0]));
    let b = hi[1].min(planes[v].unwrap_or(hi[1]));
    if x >= a || y >= b {
        return Some(());
    }
    let rect = vec![[x, y], [a, y], [a, b], [x, b]];
    let shapes = raw.overlay_as::<i64>(&rect, OverlayRule::Intersect, FillRule::EvenOdd);
    let world = |p: XY| {
        let mut q = [s.level; 3];
        q[u] = p[0];
        q[v] = p[1];
        q
    };
    let mut covered = 0.;
    for shape in shapes {
        let mut vertices = vec![];
        let mut holes = vec![];
        for (i, path) in shape.into_iter().enumerate() {
            if path.len() < 3 {
                return None;
            }
            let area = path
                .windows(2)
                .map(|w| twice(path[0], w[0], w[1]))
                .sum::<f64>()
                .abs()
                * 0.5;
            if i == 0 {
                s.gross += area
            } else {
                s.openings += area;
                holes.push(vertices.len() / 2)
            }
            let points = path.iter().copied().map(world).collect::<Vec<_>>();
            let lengths = points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(&p, &q)| dist(p, q))
                .collect::<Vec<_>>();
            let perimeter = lengths.iter().sum();
            s.rings.push(Ring {
                hole: i != 0,
                points,
                lengths,
                perimeter,
                area,
            });
            vertices.extend(path.into_iter().flatten());
        }
        let indices = earcutr::earcut(&vertices, &holes, 2).ok()?;
        let xy = |i: usize| [vertices[2 * i], vertices[2 * i + 1]];
        for tri in indices.chunks_exact(3) {
            let t = [xy(tri[0]), xy(tri[1]), xy(tri[2])];
            covered += twice(t[0], t[1], t[2]).abs() * 0.5;
            s.triangles.push(t.map(world))
        }
    }
    let net = s.gross - s.openings;
    if net < 0. || !net.is_finite() || (net - covered).abs() > 1e-8 * net.max(1.) {
        return None;
    }
    if net > 0. {
        s.net = Some(net)
    }
    Some(())
}
pub fn sections(faces: &[Triangle], planes: Planes) -> Vec<Section> {
    if planes.iter().all(Option::is_none) || !valid(planes) {
        return vec![];
    }
    let mut closed_mesh = None;
    let mut result = vec![];
    for (axis, level) in planes.into_iter().enumerate() {
        let Some(h) = level else { continue };
        let blank = || Section {
            axis,
            level: h,
            ..Default::default()
        };
        let mut s = blank();
        if faces.is_empty() {
            s.warning = Some("Keine Körperflächen · nur Zeichnung")
        } else if !faces.iter().flatten().any(|p| p[axis] < h)
            || !faces.iter().flatten().any(|p| p[axis] > h)
        {
            // A plane just touching a face does not cut through the solid.
        } else if !*closed_mesh.get_or_insert_with(|| closed(faces)) {
            s.warning = Some(OPEN)
        } else if contours(faces, axis, h)
            .and_then(|r| fill(&mut s, r, planes))
            .is_none()
        {
            s = blank();
            s.warning = Some(INVALID)
        }
        result.push(s)
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ring_mit_loch_mehrfachschnitt_und_offener_huelle() {
        let rect = |x, y, w, h| {
            vec![
                [x, y, 0.],
                [x + w, y, 0.],
                [x + w, y + h, 0.],
                [x, y + h, 0.],
            ]
        };
        let (_, mut solid) = crate::ifc::prism(
            vec![rect(0., 0., 6., 4.), rect(1., 1., 2., 1.)],
            [0., 0., 3.],
            |[x, y, z]| Some([x + 300000., y - 10000., z]),
        )
        .unwrap();
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} != {b}");
        let h = sections(&solid, [None, None, Some(1.5)]);
        let s = &h[0];
        assert_eq!(s.warning, None);
        near(s.net.unwrap(), 22.);
        near(s.openings, 2.);
        near(s.gross, 24.);
        assert_eq!(s.rings.len(), 2);
        near(s.rings[1].perimeter, 6.);
        assert!(s.triangles.iter().flatten().all(|p| p[2] == 1.5));
        let m = sections(&solid, [Some(300002.), None, Some(1.5)]);
        near(m[0].net.unwrap(), 4.5);
        near(m[1].net.unwrap(), 7.);
        near(m[1].openings, 0.);
        assert!(sections(&solid, [None, None, Some(3.)])[0].net.is_none());
        // Remove a cap triangle away from the section line. The apparent
        // closed contour is insufficient evidence of a watertight solid.
        solid.pop();
        let open = sections(&solid, [None, None, Some(1.5)]);
        assert_eq!(open[0].warning, Some(OPEN));
        assert!(open[0].net.is_none() && open[0].triangles.is_empty());
    }
}
