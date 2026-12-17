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
fn body(t: &Table, id: &str, place: &str, s: f64) -> Option<Vec<(P, P)>> {
    let (kind, v) = t.get(id)?;
    let world = |p| Some(transform(t, place, p, 0)?.map(|x| x * s));
    if *kind == "IFCPOLYLINE" {
        let pts = refs(v.first()?)
            .into_iter()
            .map(|k| world(point(t, k)?))
            .collect::<Option<Vec<_>>>()?;
        return (pts.len() > 1).then(|| pts.windows(2).map(|p| (p[0], p[1])).collect());
    }
    if *kind == "IFCBLOCK" {
        let size = [num(v.get(1)?)?, num(v.get(2)?)?, num(v.get(3)?)?];
        let at = |i: usize| {
            world(transform(
                t,
                v[0],
                std::array::from_fn(|j| if i & (1 << j) == 0 { 0. } else { size[j] }),
                0,
            )?)
        };
        let mut edges = vec![];
        for i in 0..8 {
            for mask in [1, 2, 4] {
                if i & mask == 0 {
                    edges.push((at(i)?, at(i | mask)?))
                }
            }
        }
        return Some(edges);
    }
    if *kind != "IFCEXTRUDEDAREASOLID" {
        return None;
    }
    let (profile, r) = t.get(v.first()?)?;
    let pts = match *profile {
        "IFCRECTANGLEPROFILEDEF" => {
            let x = num(r.get(3)?)? / 2.;
            let y = num(r.get(4)?)? / 2.;
            [[-x, -y, 0.], [x, -y, 0.], [x, y, 0.], [-x, y, 0.]]
                .into_iter()
                .map(|p| transform(t, r[2], p, 0))
                .collect::<Option<Vec<_>>>()?
        }
        "IFCARBITRARYCLOSEDPROFILEDEF" => {
            let (k, c) = t.get(r.get(2)?)?;
            if *k != "IFCPOLYLINE" {
                return None;
            }
            refs(c.first()?)
                .into_iter()
                .map(|k| point(t, k))
                .collect::<Option<Vec<_>>>()?
        }
        _ => return None,
    };
    if pts.len() < 3 {
        return None;
    }
    let depth = num(v.get(3)?)?;
    let delta = unit(point(t, v[2])?)?.map(|x| x * depth);
    let at = |p| world(transform(t, v[1], p, 0)?);
    let mut result = vec![];
    for (i, &p) in pts.iter().enumerate() {
        let q = pts[(i + 1) % pts.len()];
        if p != q {
            result.extend([
                (at(p)?, at(q)?),
                (at(p)?, at(add(p, delta))?),
                (at(add(p, delta))?, at(add(q, delta))?),
            ])
        }
    }
    Some(result)
}
pub fn lesen(d: &mut Datei, s: &str) -> R<()> {
    if !s.contains("IFC4") || !s.contains("ISO-10303-21") {
        return Err("IFC4 STEP erwartet".into());
    }
    let mut t = Table::new();
    for line in split(s, ';') {
        if let Some((id, r)) = line.trim().split_once('=') {
            if !id.starts_with('#') {
                continue;
            }
            let (k, args) = r.split_once('(').ok_or("Ungültige STEP-Zeile")?;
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
    let mut sills = BTreeMap::new();
    let mut represented = std::collections::BTreeSet::new();
    for &(kind, ref a) in t.values() {
        match kind {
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
        if kind == "IFCRELVOIDSELEMENT" {
            d.warn
                .push(format!("{id} · Öffnung separat, kein boolescher Abzug"))
        }
        if kind == "IFCGEOMETRICREPRESENTATIONCONTEXT" && a.len() > 4 {
            d.info.ursprung = transform(&t, a[4], [0.; 3], 0)
                .ok_or("Weltursprung fehlt")?
                .map(|x| x * scale);
        }
        if !matches!(
            kind,
            "IFCWALL"
                | "IFCWALLSTANDARDCASE"
                | "IFCWINDOW"
                | "IFCOPENINGELEMENT"
                | "IFCBUILDINGSTOREY"
        ) {
            continue;
        }
        let key = a[0].trim_matches('\'');
        if key.len() != 22 || key == "$" || d.obj.contains_key(key) {
            return Err(format!("GlobalId fehlt oder ist mehrdeutig bei {id}"));
        }
        let mut o = Objekt {
            name: a.get(2).unwrap_or(&"$").trim_matches('\'').into(),
            art: kind.into(),
            ebene: floors.get(id).unwrap_or(&"offen").to_string(),
            ..Default::default()
        };
        if kind == "IFCWINDOW" {
            o.bruestung = sills.get(id).copied().flatten().map(|x| x * scale);
            o.hoehe = a.get(8).and_then(|x| num(x)).map(|x| x * scale);
            o.breite = a.get(9).and_then(|x| num(x)).map(|x| x * scale)
        }
        if let Some(("IFCPRODUCTDEFINITIONSHAPE", v)) = a.get(6).and_then(|id| t.get(id)) {
            for rep in refs(v.get(2).unwrap_or(&"$")) {
                if let Some(("IFCSHAPEREPRESENTATION", r)) = t.get(rep) {
                    represented.insert(rep);
                    for b in refs(r.get(3).unwrap_or(&"$")) {
                        match body(&t, b, a[5], scale) {
                            Some(edges) => o.kanten.extend(edges),
                            None => d.warn.push(format!(
                                "{key} · {b} {} ausgelassen",
                                t.get(b).map_or("unbekannt", |v| v.0)
                            )),
                        }
                    }
                }
            }
        }
        if o.kanten.is_empty() && kind != "IFCBUILDINGSTOREY" {
            d.warn.push(format!("{key} ohne darstellbare Geometrie"))
        }
        d.obj.insert(key.into(), o);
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
