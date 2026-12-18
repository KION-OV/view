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
    pub normal: P,
    pub parts: usize,
    pub shells: usize,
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
mod netz;
pub type Free = Option<[f64; 4]>;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plane {
    pub n: P,
    pub h: f64,
}
pub type Cuts = [Option<Plane>; 4];
pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}
fn norm(a: P) -> f64 {
    dot(a, a).sqrt()
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn mix(a: P, b: P, t: f64) -> P {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
pub fn cuts(planes: Planes, free: Free) -> Option<Cuts> {
    if !valid(planes) {
        return None;
    }
    let mut out = [None; 4];
    for (i, h) in planes.into_iter().enumerate() {
        if let Some(h) = h {
            let mut n = [0.; 3];
            n[i] = 1.;
            out[i] = Some(Plane { n, h });
        }
    }
    if let Some([x, y, z, h]) = free {
        let raw = [x, y, z];
        let len = norm(raw);
        if raw.iter().any(|x| x.abs() >= 1e9)
            || !len.is_finite()
            || len < 1e-9
            || !h.is_finite()
            || h.abs() >= 1e9
        {
            return None;
        }
        out[3] = Some(Plane {
            n: raw.map(|v| v / len),
            h,
        });
    }
    Some(out)
}
impl Plane {
    pub fn side(self, p: P) -> f64 {
        dot(self.n, p) - self.h
    }
    fn frame(self) -> (P, P) {
        let axis = if self.n[2].abs() > 0.9 {
            [0., 1., 0.]
        } else {
            [0., 0., 1.]
        };
        let u = cross(axis, self.n);
        let u = u.map(|x| x / norm(u));
        (u, cross(self.n, u))
    }
}
fn rect_clip(poly: Vec<XY>, signed: impl Fn(XY) -> f64) -> Vec<XY> {
    let mut out = vec![];
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let (x, y) = (signed(a), signed(b));
        if x <= 0. {
            out.push(a)
        }
        if (x <= 0.) != (y <= 0.) {
            out.push(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * x / (x - y)))
        }
    }
    out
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
fn fill(s: &mut Section, shapes: Vec<Vec<Vec<XY>>>, world: impl Fn(XY) -> P + Copy) -> Option<()> {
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
// The faces of one solid use even/odd shell nesting. Distinct IFC Items
// and PLAN layers are material bodies, so their section polygons are united.
pub fn calculate(faces: &[Triangle], parts: &[usize], planes: Cuts, blocked: bool) -> Vec<Section> {
    if planes.iter().all(Option::is_none) {
        return vec![];
    }
    let mut chunks = vec![];
    let mut shells = 0;
    let check = (|| {
        if blocked {
            return Err("Unvollständige Quellgeometrie · Fläche gesperrt");
        }
        if faces.is_empty() {
            return Err("Keine Körperflächen · nur Zeichnung");
        }
        let mut start = 0;
        for end in parts.iter().copied().chain(std::iter::once(faces.len())) {
            if start == faces.len() && end == start {
                continue;
            }
            let part = faces
                .get(start..end)
                .filter(|v| !v.is_empty())
                .ok_or(INVALID)?;
            shells += netz::check(part)?;
            chunks.push(part);
            start = end;
        }
        Ok(())
    })();
    let mut result = vec![];
    for (axis, plane) in planes.iter().enumerate() {
        let Some(p) = *plane else { continue };
        let blank = || Section {
            axis,
            level: p.h,
            normal: p.n,
            parts: chunks.len(),
            shells,
            ..Default::default()
        };
        let mut s = blank();
        if let Err(e) = check {
            s.warning = Some(e)
        } else {
            let (u, v) = p.frame();
            let anchor = faces[0][0];
            let base = sub(anchor, p.n.map(|x| x * p.side(anchor)));
            let world = |q: XY| std::array::from_fn(|i| base[i] + q[0] * u[i] + q[1] * v[i]);
            let calc = (|| {
                let mut all: Vec<Vec<Vec<XY>>> = vec![];
                for f in &chunks {
                    let local = f
                        .iter()
                        .map(|t| {
                            t.map(|x| {
                                let a = sub(x, base);
                                let z = p.side(x);
                                [dot(a, u), dot(a, v), if z.abs() < 1e-9 { 0. } else { z }]
                            })
                        })
                        .collect::<Vec<_>>();
                    if !local.iter().flatten().any(|q| q[2] < 0.)
                        || !local.iter().flatten().any(|q| q[2] > 0.)
                    {
                        continue;
                    }
                    let raw = contours(&local, 2, 0.)?;
                    if raw.is_empty() {
                        continue;
                    }
                    let mut lo = [f64::INFINITY; 2];
                    let mut hi = [f64::NEG_INFINITY; 2];
                    for q in raw.iter().flatten() {
                        for j in 0..2 {
                            lo[j] = lo[j].min(q[j] - 0.01);
                            hi[j] = hi[j].max(q[j] + 0.01)
                        }
                    }
                    let [x, y] = lo;
                    let [a, b] = hi;
                    let mut rect = vec![[x, y], [a, y], [a, b], [x, b]];
                    for (j, other) in planes.iter().enumerate() {
                        if j != axis {
                            if let Some(c) = other {
                                rect = rect_clip(rect, |q| c.side(world(q)))
                            }
                        }
                    }
                    if rect.len() < 3 {
                        continue;
                    }
                    let shape =
                        raw.overlay_as::<i64>(&rect, OverlayRule::Intersect, FillRule::EvenOdd);
                    if !shape.is_empty() {
                        all = if all.is_empty() {
                            shape
                        } else {
                            all.overlay_as::<i64>(&shape, OverlayRule::Union, FillRule::EvenOdd)
                        }
                    }
                }
                fill(&mut s, all, world)
            })();
            if calc.is_none() {
                s = blank();
                s.warning = Some(INVALID)
            }
        }
        result.push(s);
    }
    result
}
#[cfg(test)]
fn sections(faces: &[Triangle], planes: Planes) -> Vec<Section> {
    calculate(faces, &[], cuts(planes, None).unwrap(), false)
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

    #[test]
    fn schraeg_verschachtelt_und_gesperrt() {
        let cube = |x: f64, y: f64, z: f64, d: f64| {
            crate::ifc::prism(
                vec![vec![
                    [x, y, 0.],
                    [x + d, y, 0.],
                    [x + d, y + d, 0.],
                    [x, y + d, 0.],
                ]],
                [0., 0., d],
                |[a, b, h]| Some([a, b, z + h]),
            )
            .unwrap()
            .1
        };
        let outer = cube(0., 0., 0., 2.);
        let t = 2f64.sqrt();
        let planes = cuts([None; 3], Some([1., 1., 0., t])).unwrap();
        let s = &calculate(&outer, &[], planes, false)[0];
        assert_eq!(s.warning, None);
        assert!((s.net.unwrap() - 4. * t).abs() < 5e-6);
        assert!(s.rings[0]
            .points
            .iter()
            .all(|p| (p[0] + p[1] - 2.).abs() < 1e-8));
        assert!(cuts([None; 3], Some([0.; 4])).is_none());
        let xy = cuts([None, None, Some(1.)], None).unwrap();
        let pair = |b: Vec<Triangle>| [outer.clone(), b].concat();
        let nested = pair(cube(0.5, 0.5, 0.5, 1.));
        assert_eq!(calculate(&nested, &[], xy, false)[0].net, Some(3.));
        assert_eq!(calculate(&nested, &[12, 24], xy, false)[0].net, Some(4.));
        let crossing = pair(cube(1., 1., 0.5, 2.));
        assert_eq!(calculate(&crossing, &[12, 24], xy, false)[0].net, Some(7.));
        for (mesh, why) in [
            (crossing, "Selbst"),
            (pair(cube(2., 2., 2., 1.)), "Eckpunkt"),
            (pair(cube(2., 2., 0., 2.)), "Kante"),
        ] {
            let s = &calculate(&mesh, &[], xy, false)[0];
            assert!(
                s.net.is_none()
                    && s.triangles.is_empty()
                    && s.warning.is_some_and(|w| w.contains(why)),
                "{:?}",
                s.warning
            );
        }
    }
}
