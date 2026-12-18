//! IFC4 STEP subset. Coordinates stay in metres until projection.
use crate::quellen::*;
use std::collections::BTreeMap;
type Table<'a> = BTreeMap<&'a str, (&'a str, Vec<&'a str>)>;
fn split(s: &str, sep: char) -> Vec<&str> {
    let (mut q, mut depth, mut start) = (false, 0, 0);
    let mut v = vec![];
    for (i, c) in s.char_indices() {
        match c {
            '\'' => q = !q,
            _ if q => {}
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if c == sep && depth == 0 => {
                v.push(s[start..i].trim());
                start = i + 1
            }
            _ => {}
        }
    }
    v.push(s[start..].trim());
    v
}
fn refs(s: &str) -> Vec<&str> {
    split(s.trim_start_matches('(').trim_end_matches(')'), ',')
}
fn num(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}
fn point(t: &Table, k: &str) -> Option<P> {
    let v = refs(t.get(k)?.1.first()?);
    Some([
        num(v.first()?)?,
        num(v.get(1)?)?,
        if v.len() > 2 { num(v[2])? } else { 0. },
    ])
}
fn add(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] + b[i])
}
fn cross([a, b, c]: P, [x, y, z]: P) -> P {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}
fn unit(v: P) -> Option<P> {
    let l = v[0].hypot(v[1]).hypot(v[2]);
    (l > 0.).then(|| v.map(|x| x / l))
}
fn transform(t: &Table, k: &str, p: P, n: u8) -> Option<P> {
    if k == "$" {
        return Some(p);
    }
    if n > 41 {
        return None;
    }
    let (kind, v) = t.get(k)?;
    if *kind == "IFCLOCALPLACEMENT" {
        return transform(t, v.first()?, transform(t, v.get(1)?, p, n + 1)?, n + 1);
    }
    let axis = |i: usize, default: P| match v.get(i) {
        None | Some(&"$") => Some(default),
        Some(a) => unit(point(t, a)?),
    };
    let (z, x) = match *kind {
        "IFCAXIS2PLACEMENT3D" => (axis(1, [0., 0., 1.])?, axis(2, [1., 0., 0.])?),
        "IFCAXIS2PLACEMENT2D" => ([0., 0., 1.], axis(1, [1., 0., 0.])?),
        _ => return None,
    };
    let y = unit(cross(z, x))?;
    let x = cross(y, z);
    Some(add(
        point(t, v.first()?)?,
        std::array::from_fn(|i| x[i] * p[0] + y[i] * p[1] + z[i] * p[2]),
    ))
}
type Mesh = (Vec<(P, P)>, Vec<[P; 3]>);
fn ring(t: &Table, id: &str) -> Option<Vec<P>> {
    let (kind, r) = t.get(id)?;
    let mut pts = match *kind {
        "IFCPOLYLINE" => refs(r.first()?)
            .into_iter()
            .map(|k| point(t, k))
            .collect::<Option<Vec<_>>>()?,
        "IFCINDEXEDPOLYCURVE" if r.get(1) == Some(&"$") => coordinates(t, r.first()?)?,
        _ => return None,
    };
    if pts.first() == pts.last() {
        pts.pop();
    }
    (pts.len() >= 3).then_some(pts)
}
fn groups(s: &str) -> Option<Vec<&str>> {
    Some(split(s.strip_prefix('(')?.strip_suffix(')')?, ','))
}
fn coordinates(t: &Table, id: &str) -> Option<Vec<P>> {
    groups(t.get(id)?.1.first()?)?
        .into_iter()
        .map(|row| {
            let f = refs(row);
            Some([
                num(f.first()?)?,
                num(f.get(1)?)?,
                if f.len() == 3 { num(f[2])? } else { 0. },
            ])
        })
        .collect()
}
// Even-odd trapezoid decomposition handles concave loops and inner rings.
pub(crate) fn prism(rings: Vec<Vec<P>>, delta: P, at: impl Fn(P) -> Option<P>) -> Option<Mesh> {
    let mut y = vec![];
    let mut sides = vec![];
    let mut faces = vec![];
    let mut edges = vec![];
    for pts in rings {
        for (i, &p) in pts.iter().enumerate() {
            let q = pts[(i + 1) % pts.len()];
            if p == q {
                continue;
            }
            y.push(p[1]);
            sides.push((p, q));
            let (a, b, c, d) = (at(p)?, at(q)?, at(add(q, delta))?, at(add(p, delta))?);
            edges.extend([(a, b), (a, d), (d, c)]);
            faces.extend([[a, b, c], [a, c, d]]);
        }
    }
    y.sort_by(f64::total_cmp);
    y.dedup();
    for band in y.windows(2) {
        let (lo, hi) = (band[0], band[1]);
        let mid = (lo + hi) * 0.5;
        let mut hits = vec![];
        for &(p, q) in &sides {
            if (p[1] > mid) == (q[1] > mid) {
                continue;
            }
            let x = |h| p[0] + (h - p[1]) * (q[0] - p[0]) / (q[1] - p[1]);
            hits.push((x(mid), [x(lo), lo, 0.], [x(hi), hi, 0.]));
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        if hits.len() % 2 != 0 {
            return None;
        }
        for pair in hits.chunks_exact(2) {
            for z in [[0.; 3], delta] {
                let [a, b, c, d] =
                    [pair[0].1, pair[1].1, pair[1].2, pair[0].2].map(|p| at(add(p, z)));
                let (a, b, c, d) = (a?, b?, c?, d?);
                if a != b && b != c && a != c {
                    faces.push([a, b, c])
                }
                if a != c && c != d && a != d {
                    faces.push([a, c, d])
                }
            }
        }
    }
    Some((edges, faces))
}
// A representation map is expressed in source units. Apply its origin, then
// the occurrence operator. Placement and SI conversion belong to the product.
fn mapped<'a>(
    t: &Table<'a>,
    id: &str,
    place: &str,
    s: f64,
    used: &mut std::collections::BTreeSet<&'a str>,
    depth: usize,
    budget: &mut usize,
    sizes: &mut Vec<usize>,
) -> Option<Mesh> {
    if depth > 24 {
        return None;
    }
    *budget = budget.checked_sub(1)?;
    let (kind, v) = t.get(id)?;
    if *kind != "IFCMAPPEDITEM" {
        let mesh = body(t, id, place, s)?;
        if !mesh.1.is_empty() {
            sizes.push(mesh.1.len());
        }
        return Some(mesh);
    }
    let ("IFCREPRESENTATIONMAP", map) = t.get(v.first()?)? else {
        return None;
    };
    let (op, args) = t.get(v.get(1)?)?;
    let planar = matches!(
        *op,
        "IFCCARTESIANTRANSFORMATIONOPERATOR2D" | "IFCCARTESIANTRANSFORMATIONOPERATOR2DNONUNIFORM"
    );
    if !planar
        && !matches!(
            *op,
            "IFCCARTESIANTRANSFORMATIONOPERATOR3D"
                | "IFCCARTESIANTRANSFORMATIONOPERATOR3DNONUNIFORM"
        )
    {
        return None;
    }
    let axis = |i: usize, default: P| {
        if args.get(i) == Some(&"$") {
            Some(default)
        } else {
            unit(point(t, args.get(i)?)?)
        }
    };
    let z = if planar {
        [0., 0., 1.]
    } else {
        axis(4, [0., 0., 1.])?
    };
    let raw = axis(
        0,
        if z[0].abs() > 0.999999 {
            [0., 1., 0.]
        } else {
            [1., 0., 0.]
        },
    )?;
    let mut y = unit(cross(z, raw))?;
    let x = cross(y, z);
    let y_ref = axis(1, y)?;
    let orientation = y[0] * y_ref[0] + y[1] * y_ref[1] + y[2] * y_ref[2];
    if orientation.abs() < 1e-10 {
        return None;
    }
    if orientation < 0. {
        y = y.map(|a| -a)
    }
    let shift = point(t, args.get(2)?)?;
    let factor = |i: usize, default: f64| match args.get(i) {
        Some(&"$") => Some(default),
        Some(val) => num(val).filter(|n| *n > 0.),
        None => None,
    };
    let sx = factor(3, 1.)?;
    let sy = if op.ends_with("NONUNIFORM") {
        factor(if planar { 4 } else { 5 }, sx)?
    } else {
        sx
    };
    let sz = if planar {
        1.
    } else if op.ends_with("NONUNIFORM") {
        factor(6, sx)?
    } else {
        sx
    };
    let apply = |p: P| {
        let a = transform(t, map[0], p, 0)?;
        let local = std::array::from_fn(|i| {
            shift[i] + x[i] * a[0] * sx + y[i] * a[1] * sy + z[i] * a[2] * sz
        });
        let result = transform(t, place, local, 0)?.map(|v| v * s);
        result.iter().all(|v| v.is_finite()).then_some(result)
    };
    let rep = *map.get(1)?;
    let ("IFCSHAPEREPRESENTATION", r) = t.get(rep)? else {
        return None;
    };
    let mut mesh = Mesh::default();
    for child in refs(r.get(3)?) {
        let (edges, faces) = mapped(t, child, "$", 1., used, depth + 1, budget, sizes)?;
        for (a, b) in edges {
            mesh.0.push((apply(a)?, apply(b)?))
        }
        for [a, b, c] in faces {
            mesh.1.push([apply(a)?, apply(b)?, apply(c)?])
        }
    }
    used.insert(rep);
    Some(mesh)
}
fn body(t: &Table, id: &str, place: &str, s: f64) -> Option<Mesh> {
    let (kind, v) = t.get(id)?;
    let world = |p| Some(transform(t, place, p, 0)?.map(|x| x * s));
    if *kind == "IFCPOLYLINE" {
        let pts = refs(v.first()?)
            .into_iter()
            .map(|k| world(point(t, k)?))
            .collect::<Option<Vec<_>>>()?;
        return (pts.len() > 1).then(|| (pts.windows(2).map(|p| (p[0], p[1])).collect(), vec![]));
    }
    if *kind == "IFCTRIANGULATEDFACESET" && v.get(4) == Some(&"$") {
        let vertices = coordinates(t, v.first()?)?
            .into_iter()
            .map(world)
            .collect::<Option<Vec<_>>>()?;
        let mut mesh = Mesh::default();
        let mut seen = std::collections::BTreeSet::new();
        for row in groups(v.get(3)?)? {
            let ix = refs(row)
                .into_iter()
                .map(|i| i.parse::<usize>().ok()?.checked_sub(1))
                .collect::<Option<Vec<_>>>()?;
            let [a, b, c] = *<&[usize; 3]>::try_from(ix.as_slice()).ok()?;
            mesh.1
                .push([*vertices.get(a)?, *vertices.get(b)?, *vertices.get(c)?]);
            for (i, j) in [(a, b), (b, c), (c, a)] {
                if seen.insert((i.min(j), i.max(j))) {
                    mesh.0.push((vertices[i], vertices[j]))
                }
            }
        }
        return Some(mesh);
    }
    let rect = |a, b, x, y| {
        vec![
            [a, b, 0.],
            [a + x, b, 0.],
            [a + x, b + y, 0.],
            [a, b + y, 0.],
        ]
    };
    if *kind == "IFCBLOCK" {
        return prism(
            vec![rect(0., 0., num(v.get(1)?)?, num(v.get(2)?)?)],
            [0., 0., num(v.get(3)?)?],
            |p| world(transform(t, v[0], p, 0)?),
        );
    }
    if *kind != "IFCEXTRUDEDAREASOLID" {
        return None;
    }
    let (profile, r) = t.get(v.first()?)?;
    let mut loops = vec![];
    match *profile {
        "IFCCIRCLEPROFILEDEF" | "IFCCIRCLEHOLLOWPROFILEDEF" => {
            let radius = num(r.get(3)?)?;
            let circle = |radius: f64| -> Option<Vec<P>> {
                if radius <= 0. {
                    return None;
                }
                (0..64)
                    .map(|i| {
                        let a = i as f64 * std::f64::consts::TAU / 64.;
                        transform(t, r[2], [radius * a.cos(), radius * a.sin(), 0.], 0)
                    })
                    .collect()
            };
            loops.push(circle(radius)?);
            if *profile == "IFCCIRCLEHOLLOWPROFILEDEF" {
                loops.push(circle(radius - num(r.get(4)?)?)?)
            }
        }
        "IFCRECTANGLEPROFILEDEF" => {
            let x = num(r.get(3)?)?;
            let y = num(r.get(4)?)?;
            loops.push(
                rect(-x / 2., -y / 2., x, y)
                    .into_iter()
                    .map(|p| transform(t, r[2], p, 0))
                    .collect::<Option<_>>()?,
            )
        }
        "IFCARBITRARYCLOSEDPROFILEDEF" | "IFCARBITRARYPROFILEDEFWITHVOIDS" => {
            loops.push(ring(t, r.get(2)?)?);
            if *profile == "IFCARBITRARYPROFILEDEFWITHVOIDS" {
                for inner in refs(r.get(3)?) {
                    loops.push(ring(t, inner)?)
                }
            }
        }
        _ => return None,
    }
    let depth = num(v.get(3)?)?;
    let delta = unit(point(t, v[2])?)?.map(|x| x * depth);
    prism(loops, delta, |p| world(transform(t, v[1], p, 0)?))
}

pub(crate) fn wall(o: &mut Objekt, cuts: &[Vec<P>]) -> Option<()> {
    let edges = &o.kanten;
    if edges.len() < 12 || edges.len() > 13 {
        return None;
    }
    let origin = edges[0].0;
    let sub = |p: P, q: P| std::array::from_fn::<_, 3, _>(|i| p[i] - q[i]);
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let axis = |p: P| {
        let v = sub(p, origin);
        Some((unit(v)?, dot(v, v).sqrt()))
    };
    let (x, w) = axis(edges[0].1)?;
    let (z, h) = axis(edges[1].1)?;
    // The fourth profile vertex lies across the wall from the first.
    let (y, d) = axis(edges[9].0)?;
    if dot(x, z).abs() + dot(y, z).abs() + dot(x, y).abs() > 1e-6 {
        return None;
    }
    let rect = |a, b, c, e| vec![[a, b, 0.], [c, b, 0.], [c, e, 0.], [a, e, 0.]];
    let mut rings = vec![rect(0., 0., w, h)];
    let mut holes: Vec<[f64; 4]> = vec![];
    for pts in cuts {
        if pts.len() != 12 {
            return None;
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let local = |p: P| [x, z, y].map(|v| dot(v, sub(p, origin)));
        for &p in pts {
            let v = local(p);
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        if lo[2] > 1e-6
            || hi[2] < d - 1e-6
            || lo[0] < -1e-6
            || lo[1] < -1e-6
            || hi[0] > w + 1e-6
            || hi[1] > h + 1e-6
        {
            return None;
        }
        for &p in pts {
            let v = local(p);
            for i in 0..3 {
                if (v[i] - lo[i]).abs().min((v[i] - hi[i]).abs()) > 1e-6 {
                    return None;
                }
            }
        }
        if holes
            .iter()
            .any(|r| lo[0] < r[2] && hi[0] > r[0] && lo[1] < r[3] && hi[1] > r[1])
        {
            return None;
        }
        holes.push([lo[0], lo[1], hi[0], hi[1]]);
        rings.push(rect(
            lo[0].max(0.),
            lo[1].max(0.),
            hi[0].min(w),
            hi[1].min(h),
        ));
    }
    o.parts.clear();
    (o.kanten, o.flaechen) = prism(rings, [0., 0., d], |p| {
        Some(std::array::from_fn(|i| {
            origin[i] + p[0] * x[i] + p[1] * z[i] + p[2] * y[i]
        }))
    })?;
    Some(())
}
// Resolve complete products so that a boolean result never overlays its uncut host.
fn resolve_meshes(d: &mut Datei, s: &str, ids: BTreeMap<String, String>) -> R<()> {
    use ifc_lite_processing::{process, ProcessingRequest};
    let model = std::panic::catch_unwind(|| {
        process(s.as_bytes(), &ProcessingRequest::full_pass(), &mut ())
    })
    .map_err(|_| "Fehler beim Auflösen der IFC-Geometrie")?;
    let mut incomplete = false;
    if let Some(diag) = &model.stats.geometry_diagnostics {
        if diag.total_csg_failures > 0
            || diag.silent_no_ops > 0
            || diag.total_unsupported_items > 0
            || diag.total_budget_refusals > 0
        {
            incomplete = true;
            d.warn.push(format!("IFC-Netze prüfen · {} boolesche Fehler, {} unveränderte Schnitte, {} unbekannte Teile, {} Größenlimits",diag.total_csg_failures,diag.silent_no_ops,diag.total_unsupported_items,diag.total_budget_refusals));
        }
    }
    let world = model.frame.world_mapper();
    let mut sets = BTreeMap::new();
    for m in model.meshes {
        let Some(key) = ids.get(&format!("#{}", m.express_id)) else {
            continue;
        };
        if m.global_id.as_ref().is_some_and(|k| k != key) || m.indices.len() % 3 != 0 {
            return Err(format!("{key} · Netzbezug ungültig"));
        }
        let faces = sets.entry(key).or_insert_with(Vec::new);
        for tri in m.indices.chunks_exact(3) {
            let mut face = [[0.; 3]; 3];
            for (p, &index) in face.iter_mut().zip(tri) {
                if index as usize >= m.positions.len() / 3 {
                    return Err("Netzindex ungültig".into());
                }
                *p = world(std::array::from_fn(|i| {
                    m.origin[i] + f64::from(m.positions[index as usize * 3 + i])
                }));
                if !p.iter().all(|v| v.is_finite()) {
                    return Err("Ungültige Weltkoordinate".into());
                }
            }
            faces.push(face);
        }
    }
    for key in ids.values() {
        let Some(o) = d.obj.get_mut(key) else {
            continue;
        };
        o.parts.clear();
        o.blocked |= incomplete;
        o.flaechen = sets.remove(key).unwrap_or_default();
        let mut edges = BTreeMap::new();
        for &[a, b, c] in &o.flaechen {
            let Some(normal) = unit(cross(
                std::array::from_fn(|i| b[i] - a[i]),
                std::array::from_fn(|i| c[i] - a[i]),
            )) else {
                continue;
            };
            for (mut p, mut q) in [(a, b), (b, c), (c, a)] {
                if p > q {
                    std::mem::swap(&mut p, &mut q)
                }
                let k = [p, q].map(|v| v.map(|x| (x * 1e6).round() as i64));
                let (_, n, count, sharp) =
                    edges.entry(k).or_insert(((p, q), normal, 0usize, false));
                *count += 1;
                *sharp |= n.iter().zip(normal).map(|(x, y)| x * y).sum::<f64>().abs() < 0.9999999;
            }
        }
        o.kanten = edges
            .into_values()
            .filter_map(|(e, _, count, sharp)| (count != 2 || sharp).then_some(e))
            .collect();
        if o.flaechen.is_empty() {
            d.warn.push(format!(
                "{key} · Kein auswertbares IFC-Netz für Körper oder Ausschnitt"
            ))
        }
    }
    Ok(())
}

pub fn lesen(d: &mut Datei, s: &str) -> R<()> {
    if !s.contains("IFC4") || !s.contains("ISO-10303-21") || !s.contains("END-ISO-10303-21;") {
        return Err("IFC4 STEP erwartet".into());
    }
    let mut t = Table::new();
    for line in split(s, ';') {
        let mut line = line.trim();
        while line.starts_with("/*") {
            line = line
                .split_once("*/")
                .ok_or("Kommentar unvollständig")?
                .1
                .trim()
        }
        if let Some((id, r)) = line.split_once('=') {
            if !id.starts_with('#') {
                continue;
            }
            let (k, args) = r.trim().split_once('(').ok_or("Ungültige STEP-Zeile")?;
            if t.insert(
                id.trim(),
                (
                    k.trim(),
                    split(args.strip_suffix(')').ok_or("STEP unvollständig")?, ','),
                ),
            )
            .is_some()
            {
                return Err("Doppelte STEP-Nummer".into());
            }
        }
    }
    if t.values().filter(|(k, _)| *k == "IFCPROJECT").count() != 1 {
        return Err("Eindeutiges Projekt fehlt".into());
    }
    let mut scale = None;
    let mut floors = BTreeMap::new();
    let mut props: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
    let mut voids: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut sills = BTreeMap::new();
    let mut complex = BTreeMap::new();
    let mut represented = std::collections::BTreeSet::new();
    for &(kind, ref a) in t.values() {
        match kind {
            "IFCRELVOIDSELEMENT" if a.len() > 5 => {
                voids.entry(a[4]).or_default().push(a[5]);
            }
            "IFCPROJECT" => {
                d.info.projekt = a[0].trim_matches('\'').into();
                if let Some(("IFCUNITASSIGNMENT", units)) = a.get(8).and_then(|id| t.get(id)) {
                    for u in refs(units[0]) {
                        if let Some(("IFCSIUNIT", v)) = t.get(u) {
                            if v.get(1) == Some(&".LENGTHUNIT.") && v.get(3) == Some(&".METRE.") {
                                if scale.is_some() {
                                    return Err("Mehrdeutige Längeneinheit".into());
                                }
                                scale = Some(match v[2] {
                                    "$" => 1.,
                                    ".MILLI." => 0.001,
                                    _ => return Err("Längeneinheit nicht unterstützt".into()),
                                })
                            }
                        }
                    }
                }
            }
            "IFCRELDEFINESBYPROPERTIES" if a.len() > 5 => {
                if let Some(("IFCPROPERTYSET", ps)) = t.get(a[5]) {
                    for prop in refs(ps.get(4).unwrap_or(&"$")) {
                        if let Some(("IFCPROPERTYSINGLEVALUE", fields)) = t.get(prop) {
                            if fields.len() >= 3 {
                                for obj in refs(a[4]) {
                                    props.entry(obj).or_default().insert(
                                        fields[0].trim_matches('\'').into(),
                                        fields[2].into(),
                                    );
                                }
                            }
                            if fields.first() == Some(&"'SillHeight'")
                                && fields.get(3) == Some(&"$")
                            {
                                if let Some(value) = fields[2]
                                    .strip_prefix("IFCLENGTHMEASURE(")
                                    .and_then(|v| v.strip_suffix(')'))
                                    .and_then(num)
                                {
                                    for obj in refs(a[4]) {
                                        sills
                                            .entry(obj)
                                            .and_modify(|v| *v = None)
                                            .or_insert(Some(value));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "IFCRELCONTAINEDINSPATIALSTRUCTURE" if a.len() > 5 => {
                if let Some(("IFCBUILDINGSTOREY", v)) = t.get(a[5]) {
                    for id in refs(a[4]) {
                        floors.insert(id, v.get(2).unwrap_or(&"$").trim_matches('\''));
                    }
                }
            }
            _ => {}
        }
    }
    for (kind, a) in t.values() {
        if a.len() <= 5 {
            continue;
        }
        if *kind == "IFCRELAGGREGATES" {
            if let Some(("IFCBUILDINGSTOREY", storey)) = t.get(a[4]) {
                for child in refs(a[5]) {
                    floors.insert(
                        child,
                        storey.get(2).unwrap_or(&"$").trim_matches(char::from(39)),
                    );
                }
            }
        }
        if *kind == "IFCRELVOIDSELEMENT" {
            if let Some(&level) = floors.get(a[4]) {
                floors.insert(a[5], level);
            }
        }
    }
    let scale = scale.ok_or("Projekt ohne unterstützte SI-Längeneinheit")?;
    d.info.einheit = if scale == 1. { "m" } else { "mm" }.into();
    for (&id, &(kind, ref a)) in &t {
        if matches!(kind, "IFCLOCALPLACEMENT" | "IFCCARTESIANPOINT") {
            let pt = if kind == "IFCLOCALPLACEMENT" {
                transform(&t, id, [0.; 3], 0)
            } else {
                point(&t, id)
            };
            if let Some(pt) = pt {
                d.punkte.insert(id.into(), pt.map(|x| x * scale));
            }
        }
        if kind == "IFCPROJECT" {
            if let Some(rev) = props.get(id).and_then(|p| p.get("Revision")) {
                d.info.revision_id = rev.clone();
            }
        }
        if kind == "IFCMAPCONVERSION" && a.len() >= 8 {
            let map = || {
                Some([
                    num(a[2])?,
                    num(a[3])?,
                    num(a[4])?,
                    num(a[5]).unwrap_or(1.),
                    num(a[6]).unwrap_or(0.),
                    num(a[7]).unwrap_or(1.),
                ])
            };
            d.info.karte = map();
        }
        if kind == "IFCGEOMETRICREPRESENTATIONCONTEXT" && a.len() > 4 {
            d.info.nord = a.get(5).and_then(|k| point(&t, k)).map(|p| [p[0], p[1]]);
            d.info.ursprung = transform(&t, a[4], [0.; 3], 0)
                .ok_or("Weltursprung fehlt")?
                .map(|x| x * scale);
        }
        if !a
            .get(6)
            .is_some_and(|k| matches!(t.get(k), Some(("IFCPRODUCTDEFINITIONSHAPE", _))))
            && !matches!(
                kind,
                "IFCWALL"
                    | "IFCWALLSTANDARDCASE"
                    | "IFCWINDOW"
                    | "IFCOPENINGELEMENT"
                    | "IFCBUILDINGSTOREY"
            )
        {
            continue;
        }
        let key = a[0].trim_matches('\'');
        if key.len() != 22
            || !matches!(key.as_bytes()[0], b'0'..=b'3')
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'))
            || d.obj.contains_key(key)
        {
            return Err(format!("GlobalId fehlt oder ist mehrdeutig bei {id}"));
        }
        let mut o = Objekt {
            eigenschaften: props.remove(id).unwrap_or_default(),
            name: a.get(2).unwrap_or(&"$").trim_matches('\'').into(),
            art: kind.into(),
            ebene: floors.get(id).unwrap_or(&"offen").to_string(),
            ..Default::default()
        };
        if matches!(kind, "IFCWINDOW" | "IFCDOOR") {
            o.bruestung = sills.get(id).copied().flatten().map(|x| x * scale);
            o.hoehe = a.get(8).and_then(|x| num(x)).map(|x| x * scale);
            o.breite = a.get(9).and_then(|x| num(x)).map(|x| x * scale)
        }
        if let Some(("IFCPRODUCTDEFINITIONSHAPE", v)) = a.get(6).and_then(|id| t.get(id)) {
            let reps = refs(v.get(2).unwrap_or(&"$"));
            for rep in reps {
                if let Some(("IFCSHAPEREPRESENTATION", r)) = t.get(rep) {
                    represented.insert(rep);
                    if r.get(1) == Some(&"'Axis'") && kind.starts_with("IFCWALL") {
                        continue;
                    }
                    for b in refs(r.get(3).unwrap_or(&"$")) {
                        let mut budget = 16384;
                        let mut sizes = vec![];
                        match mapped(
                            &t,
                            b,
                            a[5],
                            scale,
                            &mut represented,
                            0,
                            &mut budget,
                            &mut sizes,
                        ) {
                            Some((edges, faces)) => {
                                let mut end = o.flaechen.len();
                                for size in sizes {
                                    end += size;
                                    o.parts.push(end);
                                }
                                o.kanten.extend(edges);
                                o.flaechen.extend(faces)
                            }
                            None if t.get(b).is_some_and(|v| {
                                matches!(
                                    v.0,
                                    "IFCFACETEDBREP"
                                        | "IFCFACETEDBREPWITHVOIDS"
                                        | "IFCADVANCEDBREP"
                                        | "IFCADVANCEDBREPWITHVOIDS"
                                        | "IFCBOOLEANRESULT"
                                        | "IFCBOOLEANCLIPPINGRESULT"
                                        | "IFCCSGSOLID"
                                        | "IFCMAPPEDITEM"
                                        | "IFCEXTRUDEDAREASOLID"
                                        | "IFCREVOLVEDAREASOLID"
                                        | "IFCPOLYGONALFACESET"
                                        | "IFCSHELLBASEDSURFACEMODEL"
                                        | "IFCFACEBASEDSURFACEMODEL"
                                        | "IFCSWEPTDISKSOLID"
                                )
                            }) =>
                            {
                                complex.insert(id.to_string(), key.to_string());
                            }
                            None => {
                                o.blocked = true;
                                d.warn.push(format!(
                                    "{key} · {b} {} ausgelassen",
                                    t.get(b).map_or("unbekannt", |v| v.0)
                                ))
                            }
                        }
                    }
                }
            }
        }
        if o.kanten.is_empty()
            && !complex.contains_key(id.to_string().as_str())
            && kind != "IFCBUILDINGSTOREY"
        {
            d.warn.push(format!("{key} ohne darstellbare Geometrie"))
        }
        d.obj.insert(key.into(), o);
    }
    for (host, cuts) in voids {
        let key = |id: &str| t.get(id).map(|a| a.1[0].trim_matches('\'').to_string());
        let Some(k) = key(host) else { continue };
        let rings = cuts
            .iter()
            .map(|c| {
                d.obj
                    .get(&key(c)?)
                    .map(|o| o.kanten.iter().map(|e| e.0).collect())
            })
            .collect::<Option<Vec<Vec<P>>>>();
        if rings.and_then(|r| wall(d.obj.get_mut(&k)?, &r)).is_none() {
            complex.insert(host.to_string(), k);
        }
    }
    if !complex.is_empty() {
        resolve_meshes(d, s, complex)?;
    }
    for (id, (k, v)) in &t {
        if *k == "IFCSHAPEREPRESENTATION" && !represented.contains(id) {
            d.warn.push(format!(
                "{id} · Darstellung außerhalb des Profils {:?}",
                v.get(3)
            ))
        }
    }
    if d.obj.is_empty() {
        return Err("Keine unterstützten IFC-Objekte".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boolean_opening_in_project_metres() {
        let mut d = Datei::default();
        lesen(&mut d, include_str!("../web/test/compare.ifc")).unwrap();
        let host = &d.obj["0000000000000000000002"];
        assert!(host.flaechen.len() > 12, "{:?}", d.warn);
        // Signed volume of the wall minus the rectangular opening.
        let volume: f64 = host
            .flaechen
            .iter()
            .map(|&[a, b, c]| a.iter().zip(cross(b, c)).map(|(x, y)| x * y).sum::<f64>() / 6.)
            .sum();
        assert!(
            // Allow 0.01 percent relative error for triangulated CSG intersections.
            (volume.abs() - 2.88).abs() < 2.88 * 1e-4,
            "{volume} {:?}",
            d.warn
        );
    }
    #[test]
    fn fensterausschnitt() {
        let block = |x, y, z, w, d, h| {
            prism(
                vec![vec![
                    [x, y, z],
                    [x + w, y, z],
                    [x + w, y + d, z],
                    [x, y + d, z],
                ]],
                [0., 0., h],
                |[a, b, c]| Some([a, b, c]),
            )
            .unwrap()
        };
        let (kanten, flaechen) = block(0., 0., 0., 5., 0.3, 3.);
        let mut obj = Objekt {
            kanten,
            flaechen,
            ..Default::default()
        };
        let cut = block(1., -0.01, 0.8, 1.5, 0.32, 2.);
        wall(&mut obj, &[cut.0.iter().map(|p| p.0).collect()]).unwrap();
        let mut area = 0.;
        for [a, b, c] in obj.flaechen {
            if [a, b, c].iter().all(|p| p[1].abs() < 1e-8) {
                area += ((b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])).abs() / 2.
            }
        }
        assert!((area - 12.).abs() < 1e-7, "{area}");
    }
}
