//! PLAN-Format 2. Die Quelle bleibt auch bei lokalen Varianten unverändert.
use super::*;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
use serde_json::{json, Value as V};
use std::collections::BTreeSet;
pub(crate) mod form;
type XY = [f64; 2];
fn ensure(ok: bool, msg: &str) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(msg.into())
    }
}
fn num(x: &V) -> R<f64> {
    x.as_f64()
        .filter(|n| n.is_finite() && n.abs() < 1e7)
        .ok_or_else(|| "Maß fehlt oder liegt außerhalb des Bereichs".into())
}
fn idx(x: &V) -> R<usize> {
    x.as_u64()
        .and_then(|i| i.try_into().ok())
        .ok_or_else(|| "Index fehlt".into())
}
fn xy(p: &V) -> R<XY> {
    Ok([num(&p["x"])?, num(&p["y"])?])
}
fn list<'a>(v: &'a V, k: &str) -> R<&'a [V]> {
    match v.get(k) {
        None => Ok(&[]),
        Some(V::Array(a)) => Ok(a),
        _ => Err(format!("{k} ist keine Liste")),
    }
}
fn plus(a: XY, b: XY, t: f64) -> XY {
    [a[0] + b[0] * t, a[1] + b[1] * t]
}
fn diff(a: XY, b: XY) -> XY {
    plus(a, b, -1.)
}
fn det(a: XY, b: XY) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dot(a: XY, b: XY) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: XY) -> f64 {
    a[0].hypot(a[1])
}
fn unit(a: XY) -> R<XY> {
    let l = len(a);
    ensure(l > 1e-6, "Richtung oder Kante ohne Länge")?;
    Ok(a.map(|x| x / l))
}
fn ring(v: &V) -> R<Vec<XY>> {
    let p = list(v, "kontur")?.iter().map(xy).collect::<R<Vec<_>>>()?;
    validate(&p)?;
    Ok(p)
}
fn validate(p: &[XY]) -> R<f64> {
    let n = p.len();
    ensure((3..=1024).contains(&n), "Kontur braucht 3 bis 1024 Punkte")?;
    let mut area = 0.;
    let edge = |i: usize| {
        let a = p[i];
        let b = p[(i + 1) % n];
        ([a[0], a[1], 0.], [b[0], b[1], 0.])
    };
    for i in 0..n {
        let a = p[i];
        let b = p[(i + 1) % n];
        unit(diff(b, a)).map_err(|e| format!("/kontur/{i}/x|{e}"))?;
        area += det(diff(a, p[0]), diff(b, p[0]));
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if platten::crosses(edge(i), edge(j)) {
                return Err(format!(
                    "/kontur/{j}/x|Kanten {} und {} überschneiden sich",
                    i + 1,
                    j + 1
                ));
            }
        }
    }
    ensure(area.abs() > 1e-8, "Kontur ohne Fläche")?;
    Ok(area.signum())
}
fn offset(p: &[XY], ds: &[f64]) -> R<Vec<XY>> {
    let sign = validate(p)?;
    let mut lines = vec![];
    for (i, &a) in p.iter().enumerate() {
        let t = unit(diff(p[(i + 1) % p.len()], a))?;
        lines.push((t, [-t[1] * sign * ds[i], t[0] * sign * ds[i]]))
    }
    let mut out = vec![];
    for (i, &a) in p.iter().enumerate() {
        let (u, d) = lines[(i + p.len() - 1) % p.len()];
        let (v, e) = lines[i];
        let k = det(u, v);
        if k.abs() < 1e-10 {
            ensure(dot(u, v) > 0., "Kontur läuft zurück")?;
            if d != e {
                out.push(plus(a, d, 1.))
            }
            out.push(plus(a, e, 1.))
        } else {
            out.push(plus(plus(a, d, 1.), u, det(diff(e, d), v) / k))
        }
    }
    ensure(validate(&out)? == sign, "Randversatz kehrt die Kontur um")?;
    Ok(out)
}
fn deck(o: &mut Objekt, v: &V, base: f64) -> R<()> {
    let p = ring(v)?;
    let layers = list(&v["typ"], "schichten")?;
    let n = layers.len();
    ensure((1..=16).contains(&n), "Schichtanzahl ungültig")?;
    let z = base + num(&v["unterkante"])?;
    let mut slopes = vec![None; n];
    let mut borders = vec![vec![0.; p.len()]; n];
    let mut used = BTreeSet::new();
    for (j, g) in list(v, "gefaelle")?.iter().enumerate() {
        let i = idx(&g["schicht"])?;
        let k = num(&g["neigung"])?;
        ensure(
            i < n && slopes[i].is_none() && (0.0..=0.05).contains(&k),
            &format!("/gefaelle/{j}/schicht|Gefälle oder Schicht ungültig"),
        )?;
        slopes[i] = Some((
            xy(&g["tiefpunkt"])?,
            unit(xy(&g["richtung"])?).map_err(|e| format!("/gefaelle/{j}/richtung/x|{e}"))?,
            k,
        ));
    }
    for (index, r) in list(v, "raender")?.iter().enumerate() {
        let i = idx(&r["schicht"])?;
        let j = idx(&r["kante"])?;
        let a = &r["art"];
        ensure(
            i < n && j < p.len() && used.insert((i, j)),
            &format!("/raender/{index}/kante|Randzuordnung ungültig"),
        )?;
        let (kind, m) = match a["art"].as_str().unwrap_or_default() {
            "buendig" => (1., 0.),
            "ruecksprung" => (1., num(&a["abstand"])?),
            "randstreifen" => (1., num(&a["dicke"])?),
            "ueberstand" => (-1., num(&a["mass"])?),
            _ => return Err("Randart unbekannt".into()),
        };
        ensure((0.0..=0.5).contains(&m), "Randmaß ungültig")?;
        borders[i][j] = kind * m;
    }
    let mut holes = vec![vec![]; n];
    let mut ids = BTreeSet::new();
    for (index, hole) in list(v, "oeffnungen")?.iter().enumerate() {
        let q = ring(hole).map_err(|e| {
            if e.starts_with("/kontur/") {
                format!("/oeffnungen/{index}{e}")
            } else {
                format!("/oeffnungen/{index}/kontur/0/x|{e}")
            }
        })?;
        ensure(ids.insert(idx(&hole["id"])?), "Doppelte Öffnung")?;
        ensure(
            !p.overlay_as::<i64>(&q, OverlayRule::Intersect, FillRule::EvenOdd)
                .is_empty(),
            &format!("/oeffnungen/{index}/kontur/0/x|Öffnung außerhalb der Decke"),
        )?;
        let indices = if hole["schichten"].is_null() {
            (0..n).collect()
        } else {
            list(hole, "schichten")?
                .iter()
                .map(idx)
                .collect::<R<Vec<_>>>()?
        };
        let mut seen = BTreeSet::new();
        ensure(!indices.is_empty(), "Öffnung ohne Schicht")?;
        for i in indices {
            ensure(i < n && seen.insert(i), "Schichtwahl der Öffnung ungültig")?;
            holes[i].push(q.clone())
        }
    }
    let mut nominal = vec![];
    let mut last = 0;
    let mut structure = false;
    for (i, s) in layers.iter().enumerate() {
        let role = s["rolle"].as_str().ok_or("Schichtrolle fehlt")?;
        let (rank, min, max) = match role {
            "unterdecke" => (0, 0.005, 0.4),
            "tragschicht" => (1, 0.01, 0.5),
            "trittschall" => (2, 0.005, 0.2),
            "estrich" => (3, 0.025, 0.15),
            "belag" => (4, 0.002, 0.05),
            _ => return Err("Schichtrolle unbekannt".into()),
        };
        ensure(
            rank >= last,
            &format!("/typ/schichten/{i}/rolle|Schichten nicht von unten nach oben geordnet"),
        )?;
        last = rank;
        structure |= rank == 1;
        let material = s["stoff"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("Baustoff fehlt")?;
        let t = num(&s["dicke"])?;
        nominal.push(t);
        let thick =
            |j: usize, x: XY| nominal[j] + slopes[j].map_or(0., |(a, u, k)| k * dot(diff(x, a), u));
        let outer = offset(&p, &borders[i])?;
        ensure(
            t >= min
                && t <= max
                && outer
                    .iter()
                    .all(|&x| (min - 1e-8..=max + 1e-8).contains(&thick(i, x))),
            &format!("/typ/schichten/{i}/dicke|Dicke oder Gefälle außerhalb des Schichtbereichs"),
        )?;
        let mut shapes = vec![vec![outer]];
        for h in &holes[i] {
            shapes = shapes.overlay_as::<i64>(h, OverlayRule::Difference, FillRule::EvenOdd);
        }
        ensure(!shapes.is_empty(), "Schicht vollständig ausgespart")?;
        let (mut area, mut volume) = (0., 0.);
        for shape in shapes {
            let rings = shape
                .into_iter()
                .map(|r| r.into_iter().map(|[x, y]| [x, y, 0.]).collect())
                .collect();
            let (e, f) = crate::ifc::prism(rings, [0., 0., 1.], |[x, y, h]| {
                Some([
                    x,
                    -y,
                    z + (0..i).map(|j| thick(j, [x, y])).sum::<f64>() + h * thick(i, [x, y]),
                ])
            })
            .ok_or("Schicht konnte nicht trianguliert werden")?;
            for face in &f {
                let [a, b, c] = face.map(|[x, y, _]| [x, -y]);
                let ar = det(diff(b, a), diff(c, a)).abs() / 4.;
                area += ar;
                volume += ar * (thick(i, a) + thick(i, b) + thick(i, c)) / 3.;
            }
            o.kanten.extend(e);
            o.flaechen.extend(f);
            o.parts.push(o.flaechen.len());
        }
        o.eigenschaften.insert(
            format!("Schicht {} · {role}", i + 1),
            format!("{material} · nominal {t:.4} m · Grundfläche {area:.4} m² · {volume:.5} m³"),
        );
    }
    ensure(structure, "Tragschicht fehlt")?;
    o.eigenschaften
        .insert("Unterkante".into(), format!("{z:.4} m im Projekt"));
    Ok(())
}

// Bezug ist entweder Projekt-Null oder ein dauerhaft identifiziertes Geschoss.
fn roof_context(header: &V, z: &[Option<f64>], id: &str) -> R<V> {
    let mut roofs = list(&header["book"]["volumes"], "bodies")?
        .iter()
        .filter(|b| b["id"] == id);
    let roof = roofs.next().ok_or("Bezugsdach fehlt")?;
    ensure(
        roofs.next().is_none() && roof["kind"] == "roof",
        "Dachkennung ist nicht eindeutig",
    )?;
    let datum = match roof.get("level") {
        Some(V::Null) => 0.,
        Some(V::String(key)) => {
            let mut hits = vec![];
            for row in list(header, "other")? {
                if row["kind"] != "BUILDINGSTOREY" {
                    continue;
                }
                let Some(i) = row["slot"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("storey/"))
                    .and_then(|n| n.parse::<usize>().ok())
                else {
                    continue;
                };
                let token = row["token"].as_str().ok_or("Geschosskennung fehlt")?;
                if token.strip_prefix("storey/").unwrap_or(token) == key {
                    hits.push(i)
                }
            }
            ensure(
                hits.len() == 1,
                "Geschossbezug des Dachs fehlt oder ist mehrdeutig",
            )?;
            z.get(hits[0])
                .copied()
                .flatten()
                .ok_or("Geschosshöhe des Dachs fehlt")?
        }
        _ => return Err("Höhenbezug des Dachs fehlt".into()),
    };
    Ok(json!({"datum":datum,"body":roof}))
}
struct Roof {
    ring: Vec<XY>,
    n: XY,
    centre: f64,
    slope: f64,
    peak: f64,
    side: f64,
}
impl Roof {
    fn new(spec: &V, v: &V, base: f64, middle: XY, lean: f64) -> R<Self> {
        let ctx = &spec["roof"];
        if let Some(e) = ctx["error"].as_str() {
            return Err(e.into());
        }
        let b = &ctx["body"];
        let head = &v["head"];
        ensure(
            b["id"].is_string() && head["roof"] == b["id"] && v["end_height"].is_null(),
            "Dachbindung und Endhöhe widersprechen sich",
        )?;
        ensure(
            b["cuts"].as_array().is_some_and(Vec::is_empty),
            "Dach mit Durchbruch oder fehlenden Ausschnittdaten nicht auswertbar",
        )?;
        let ring = list(b, "ring")?.iter().map(xy).collect::<R<Vec<_>>>()?;
        validate(&ring)?;
        let pitch = num(&b["pitch"])?;
        let angle = num(&b["angle"])?;
        let ridge = num(&b["ridge"])?;
        let depth = num(&b["depth"])?;
        let gap = num(&head["gap"])?;
        ensure(
            (1.0..=80.).contains(&pitch)
                && (0.0..=180.).contains(&angle)
                && (0.0..=0.95).contains(&ridge)
                && (0.02..=3.).contains(&depth),
            "Dachparameter außerhalb der PLAN-Grenzen",
        )?;
        ensure(
            (0.0..=2.).contains(&gap),
            "Dachabstand muss zwischen 0 und 2 m liegen",
        )?;
        let (sin, cos) = angle.to_radians().sin_cos();
        let n = [-sin, cos];
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &p in &ring {
            lo = lo.min(dot(p, n));
            hi = hi.max(dot(p, n))
        }
        let centre = lo + (hi - lo) * ridge;
        let slope = pitch.to_radians().tan();
        ensure(
            slope * lean.abs() < 0.95,
            "Wand und Dach zu nahe an paralleler Lage",
        )?;
        let peak =
            num(&ctx["datum"])? + num(&b["z"])? - base - depth / pitch.to_radians().cos() - gap
                + slope * (centre - lo).max(hi - centre);
        Ok(Self {
            ring,
            n,
            centre,
            slope,
            peak,
            side: (dot(n, middle) - centre).signum(),
        })
    }
    fn height(&self, p: XY, delta: XY) -> f64 {
        let k = self.slope * self.side;
        (self.peak - k * (dot(p, self.n) - self.centre)) / (1. + k * dot(delta, self.n))
    }
    fn check(&self, p: XY, s: f64) -> R<()> {
        ensure(
            (dot(self.n, p) - self.centre) * self.side >= -1e-7,
            &format!("First kreuzt Wand bei {s:.3} m. Wand in PLAN teilen."),
        )?;
        let mut inside = false;
        for (&a, &b) in self.ring.iter().zip(self.ring.iter().cycle().skip(1)) {
            if det(diff(b, a), diff(p, a)).abs() < 1e-7 && dot(diff(p, a), diff(p, b)) <= 1e-7 {
                return Ok(());
            }
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])
            {
                inside = !inside
            }
        }
        ensure(
            inside,
            &format!("Wandkopf bei {s:.3} m außerhalb des Dachs"),
        )
    }
}
fn wall(o: &mut Objekt, spec: &V, v: &V, base: f64) -> R<()> {
    let w = v.get("axis").unwrap_or(&spec["wall"]);
    let a = xy(&w["a"])?;
    let ab = diff(xy(&w["b"])?, a);
    let c = len(ab);
    let t = unit(ab)?;
    let n = [-t[1], t[0]];
    ensure((0.04..=1000.).contains(&c), "Sehnenlänge ungültig")?;
    let f = num(&v["bow"])?;
    let lean = num(&v["lean"])?;
    ensure(
        f.abs() <= 200. && f.abs() <= 0.49 * c && lean.abs() <= 0.65,
        "Bogen oder Neigung außerhalb des Bereichs",
    )?;
    let k = 8. * f / (c * c + 4. * f * f);
    let l = if k == 0. {
        c
    } else {
        4. * (2. * f / c).atan() / k
    };
    ensure(
        v["head"].is_null() || v["head"]["roof"] == spec["source"]["head"]["roof"],
        "Fremde Dachbindung",
    )?;
    let h = num(&w["height"])?;
    let d = num(&w["thick"])?;
    let end = |key: &str, x| {
        if v[key].is_null() {
            Ok(x)
        } else {
            num(&v[key])
        }
    };
    let hh = end("end_height", h)?;
    let dd = end("end_depth", d)?;
    ensure(
        [h, hh].iter().all(|x| (0.05..=100.).contains(x))
            && [d, dd].iter().all(|x| (0.025..=3.).contains(x)),
        "Wandhöhe oder Dicke ungültig",
    )?;

    let at = |s: f64, q: usize, z: f64| {
        let angle = (s - l / 2.) * k;
        let (x, y) = if k == 0. {
            (s, 0.)
        } else {
            (
                c / 2. + angle.sin() / k,
                f - 2. * (angle / 2.).sin().powi(2) / k,
            )
        };
        let r = (q as f64 - 0.5) * (d + (dd - d) * s / l) + lean * z;
        let p = plus(plus(a, t, x + r * angle.sin()), n, y + r * angle.cos());
        [p[0], -p[1], base + z]
    };
    let plan = |s, q, z| {
        let [x, y, _] = at(s, q, z);
        [x, -y]
    };
    let middle = plus(
        plan(l / 2., 0, 0.),
        diff(plan(l / 2., 1, 0.), plan(l / 2., 0, 0.)),
        0.5,
    );
    let roof = if v["head"].is_null() {
        None
    } else {
        Some(Roof::new(spec, v, base, middle, lean)?)
    };
    let height = |s: f64, q: usize| {
        roof.as_ref().map_or_else(
            || h + (hh - h) * s / l,
            |r| {
                let p = plan(s, q, 0.);
                r.height(p, diff(plan(s, q, 1.), p))
            },
        )
    };
    if let Some(r) = &roof {
        let steps = (l / 0.025).ceil() as usize;
        ensure(
            steps * r.ring.len() <= 3_000_000,
            "Dachkontur für Anschluss zu komplex",
        )?;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for i in 0..=steps {
            let s = l * i as f64 / steps as f64;
            let mut pts = [[0.; 2]; 2];
            for q in 0..2 {
                let z = height(s, q);
                ensure(
                    (0.05..=100.).contains(&z),
                    "Dach ergibt unzulässige Wandhöhe",
                )?;
                min = min.min(z);
                max = max.max(z);
                pts[q] = plan(s, q, z);
                r.check(pts[q], s)?;
            }
            r.check(plus(pts[0], diff(pts[1], pts[0]), 0.5), s)?;
        }
        let id = v["head"]["roof"].as_str().unwrap_or_default();
        let gap = num(&v["head"]["gap"])?;
        o.eigenschaften.insert(
            "Dachanschluss".into(),
            format!("{id} · Abstand {gap:.4} m · Höhe {min:.4} bis {max:.4} m über FFB"),
        );
    }
    let mut gaps = vec![];
    let mut seen = BTreeSet::new();
    let holes = if v.get("cuts").is_some() {
        list(v, "cuts")?
    } else {
        list(spec, "holes")?
    };
    ensure(holes.len() <= 512, "Zu viele Wandöffnungen")?;
    for (index, g) in holes.iter().enumerate() {
        let id = idx(&g["id"])?.to_string();
        ensure(seen.insert(id.clone()), "Doppelte Öffnung")?;
        let x = xy(&g["a"])?;
        let y = xy(&g["b"])?;
        let center = dot(diff(plus(x, diff(y, x), 0.5), a), t) * l / c;
        let r = len(diff(x, y)) / 2.;
        let low = num(&g["sill"])?;
        let high = low + num(&g["height"])?;
        let sp = g.get("splay").unwrap_or(&v["openings"][&id]);
        let (u, b) = if sp.is_null() {
            (0., 0.)
        } else {
            (num(&sp["start"])?, num(&sp["end"])?)
        };
        let left = [center - r - u, center - r];
        let right = [center + r + b, center + r];
        ensure(
            low >= 0.
                && high >= low + 0.001
                && u.abs() <= 2.
                && b.abs() <= 2.
                && (0..2).all(|j| {
                    left[j] >= 0.001 && left[j] + 0.01 <= right[j] && right[j] <= l - 0.001 && {
                        let count = ((right[j] - left[j]) / 0.025).ceil() as usize;
                        (0..=count).all(|m| {
                            high + 0.001
                                <= height(
                                    left[j] + (right[j] - left[j]) * m as f64 / count as f64,
                                    j,
                                )
                        })
                    }
                }),
            &format!("/cuts/{index}/height|Öffnung oder Laibung außerhalb des Wandprofils"),
        )?;
        gaps.push((left, right, low, high, index));
    }
    ensure(
        v.get("cuts").is_some()
            || v.get("openings").is_none_or(|x| {
                x.as_object()
                    .is_some_and(|m| m.keys().all(|id| seen.contains(id)))
            }),
        "Laibung ohne zugehörige Öffnung",
    )?;
    gaps.sort_by(|x, y| x.0[0].total_cmp(&y.0[0]));
    let mut quad = |[a, b, c, d]: [P; 4]| {
        o.flaechen.extend([[a, b, c], [a, c, d]]);
        o.kanten.extend([(a, b), (b, c), (c, d), (d, a)])
    };
    let mut strips = vec![];
    let mut last = [0.; 2];
    for (left, right, low, high, index) in gaps {
        ensure(
            (0..2).all(|q| left[q] >= last[q] + 0.001),
            &format!("/cuts/{index}/a/x|Überlappende Laibungen"),
        )?;
        strips.push((last, left, 0., None));
        if low > 0. {
            strips.push((left, right, 0., Some(low)))
        }
        strips.push((left, right, high, None));
        for s in [left, right] {
            quad([
                at(s[0], 0, low),
                at(s[1], 1, low),
                at(s[1], 1, high),
                at(s[0], 0, high),
            ])
        }
        last = right;
    }
    strips.push((last, [l; 2], 0., None));
    for s in [0., l] {
        quad([
            at(s, 0, 0.),
            at(s, 1, 0.),
            at(s, 1, height(s, 1)),
            at(s, 0, height(s, 0)),
        ])
    }
    for (start, end, bot, top) in strips {
        let steps = (((end[0] - start[0]).max(end[1] - start[1]) * k.abs().sqrt() / 0.05).ceil()
            as usize)
            .max(1);
        ensure(steps <= 8192, "Bogen zu komplex")?;
        let edge = |i: usize, q: usize| {
            let s = start[q] + (end[q] - start[q]) * i as f64 / steps as f64;
            [at(s, q, bot), at(s, q, top.unwrap_or_else(|| height(s, q)))]
        };
        for i in 0..steps {
            let [a, b] = edge(i, 0);
            let [c, d] = edge(i + 1, 0);
            let [e, f] = edge(i, 1);
            let [g, h] = edge(i + 1, 1);
            for r in [[a, b, d, c], [e, f, h, g], [a, c, g, e], [b, d, h, f]] {
                quad(r)
            }
        }
    }
    o.hoehe = roof.is_none().then_some(h);
    let hh = height(l, 0);
    o.eigenschaften.insert(
        "BIM-10".into(),
        format!(
            "Achse {l:.4} m · Pfeilhöhe {f:.4} m · Neigung {lean:.4} · Ende {dd:.4} × {hh:.4} m"
        ),
    );
    Ok(())
}

pub(crate) fn build(spec: &V, v: &V) -> R<Objekt> {
    let source = &spec["source"];
    ensure(
        v.is_object() && ["id", "ebene", "key"].iter().all(|&k| v[k] == source[k]),
        "Kennung oder Geschoss darf sich nicht ändern",
    )?;
    let mut o = Objekt {
        name: spec["token"].as_str().ok_or("Kennung fehlt")?.into(),
        ebene: spec["level"].as_str().unwrap_or("offen").into(),
        bim: Some(spec.clone()),
        daten: format!(
            "{:x}",
            Sha256::digest(json!([v, spec["wall"], spec["holes"]]).to_string())
        ),
        ..Default::default()
    };
    let base = num(&spec["base"]).map_err(|_| "Geschosshöhe fehlt")?;
    if spec["wall"].is_null() {
        o.art = "Mehrschichtige Decke".into();
        deck(&mut o, v, base)?;
        if spec["local"] == true {
            o.eigenschaften
                .insert("Bezug".into(), "Lokale Fachreferenz ohne CAD-Token".into());
        }
    } else {
        ensure(
            v["key"] == spec["token"],
            "Profil gehört zu einer anderen Wandkennung",
        )?;
        o.art = "Wand".into();
        wall(&mut o, spec, v, base)?;
    }
    if source != v {
        o.eigenschaften.insert(
            "Variante".into(),
            "Lokal korrigiert · keine PLAN-Änderung".into(),
        );
    }
    Ok(o)
}
pub(crate) fn original(spec: &V) -> Objekt {
    build(spec, &spec["source"]).unwrap_or_else(|e| Objekt {
        name: spec["token"].as_str().unwrap_or_default().into(),
        art: if spec["wall"].is_null() {
            "Mehrschichtige Decke"
        } else {
            "Wand"
        }
        .into(),
        ebene: spec["level"].as_str().unwrap_or("offen").into(),
        blocked: true,
        bim: Some(spec.clone()),
        daten: spec["source"].to_string(),
        eigenschaften: BTreeMap::from([(
            "Körper gesperrt".into(),
            e.rsplit('|').next().unwrap_or(&e).into(),
        )]),
        ..Default::default()
    })
}
pub(super) fn read(
    d: &mut Datei,
    header: &V,
    levels: &[String],
    z: &[Option<f64>],
    items: &BTreeMap<String, (u32, usize, V)>,
) -> R<()> {
    let book = &header["book"];
    let mut specs = vec![];
    let decks = &book["decken"]["liste"];
    if !decks.is_null() {
        for (key, v) in decks.as_object().ok_or("Deckenliste unlesbar")? {
            let id = idx(&v["id"])?;
            let floor = idx(&v["ebene"])?;
            ensure(
                id > 0 && key == &id.to_string(),
                "Decken-ID widersprüchlich",
            )?;
            let slot = format!("decke/{id}");
            let row = list(header, "other")?.iter().find(|r| r["slot"] == slot);
            let token = if let Some(row) = row {
                ensure(
                    row["kind"] == "SLAB",
                    "Deckenkennung verweist auf falsche Klasse",
                )?;
                row["token"].as_str().ok_or("Token fehlt")?.to_owned()
            } else {
                format!("lokal:{}/{slot}", d.info.projekt)
            };
            ensure(!d.obj.contains_key(&token), "Deckenkennung kollidiert")?;
            specs.push(json!({"source":v,"base":z.get(floor),"level":levels.get(floor),"token":token,"local":row.is_none()}));
        }
    }
    let forms = &book["volumes"]["forms"];
    ensure(forms.is_null() || forms.is_object(), "Wandprofile unlesbar")?;
    let mut walls = BTreeMap::<String, Vec<_>>::new();
    let mut openings = BTreeMap::<(usize, u32), Vec<_>>::new();
    for (token, (id, floor, item)) in items {
        match item["kind"].as_str() {
            Some("wall") => walls
                .entry(id.to_string())
                .or_default()
                .push((token, *floor, item)),
            Some("door" | "window") => {
                let host = u32::try_from(idx(&item["host"])?).map_err(|_| "Wandbezug ungültig")?;
                openings.entry((*floor, host)).or_default().push(item);
            }
            _ => {}
        }
    }
    if let Some(map) = forms.as_object() {
        for key in map.keys().filter(|k| !walls.contains_key(*k)) {
            d.warn.push(format!("Wandprofil {key} · Wand fehlt"))
        }
    }
    for (id, matches) in walls {
        let profile = forms.get(&id);
        if matches.len() != 1 && profile.is_some() {
            d.warn
                .push(format!("Wandprofil {id} · Zuordnung mehrdeutig"));
            for (token, _, _) in matches {
                if let Some(o) = d.obj.get_mut(token) {
                    o.flaechen.clear();
                    o.kanten.clear();
                    o.blocked = true
                }
            }
            continue;
        }
        for (token, floor, w) in matches {
            let holes = openings
                .get(&(floor, items[token].0))
                .map_or(&[][..], Vec::as_slice);
            let mut spec = json!({"wall":w,"holes":holes,"base":z.get(floor),"level":levels.get(floor),"token":token});
            if let Some(v) = profile {
                spec["source"] = v.clone();
                if let Some(key) = v["head"]["roof"].as_str() {
                    spec["roof"] =
                        roof_context(header, z, key).unwrap_or_else(|e| json!({"error":e}));
                }
                specs.push(spec);
            } else if let Some(o) = d.obj.get_mut(token) {
                // No BIM-10 entry means PLAN uses the straight, upright axis.
                // Keep its source mesh and expose the same local editing tools.
                spec["source"] = json!({"key":token,"bow":0,"lean":0});
                o.bim = Some(spec);
            }
        }
    }
    for s in specs {
        let o = original(&s);
        if o.blocked {
            d.warn.push(format!(
                "{} · {}",
                o.name, o.eigenschaften["Körper gesperrt"]
            ))
        }
        d.obj.insert(o.name.clone(), o);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wandprofil_mit_laibung() {
        let spec = json!({"wall":{"a":{"x":0,"y":0},"b":{"x":4,"y":0},"thick":0.2,"height":3.0},"token":"item/3","base":1.0,"level":"EG",
 "holes":[{"id":4,"a":{"x":1,"y":0},"b":{"x":2,"y":0},"height":1.0,"sill":0.8}],
 "source":{"key":"item/3","bow":0.2,"lean":0.1,"end_depth":0.3,"end_height":3.4,"openings":{"4":{"start":0.1,"end":0.1}}}});
        let mut v = spec["source"].clone();
        let o = build(&spec, &v).unwrap();
        let cut = crate::schnitt::cuts([None, None, Some(2.)], None).unwrap();
        let s = &crate::schnitt::calculate(&o.flaechen, &[], cut, false)[0];
        assert_eq!(s.warning, None);
        assert_eq!(s.rings.len(), 2);
        v["bow"] = json!(0.);
        assert_ne!(o, build(&spec, &v).unwrap());
        v["key"] = json!("item/5");
        assert!(build(&spec, &v).is_err());
    }

    #[test]
    fn dachbindung_geschoss_abstand_und_first() {
        let header = json!({"other":[{"slot":"storey/0","kind":"BUILDINGSTOREY","token":"storey/7"}],
 "book":{"volumes":{"bodies":[{"id":"dach","kind":"roof","level":"7","z":3.0,"depth":0.2,"angle":0,"pitch":45,"ridge":0.5,"cuts":[],
 "ring":[{"x":0,"y":0},{"x":8,"y":0},{"x":8,"y":8},{"x":0,"y":8}]}]}}});
        let roof = roof_context(&header, &[Some(2.)], "dach").unwrap();
        assert!(roof_context(&header, &[None], "dach").is_err());
        let spec = json!({"wall":{"a":{"x":1,"y":1},"b":{"x":5,"y":1},"height":3,"thick":0.2},"base":2,"token":"item/1","roof":roof,
 "source":{"key":"item/1","lean":0.1,"bow":0,"head":{"roof":"dach","gap":0.1}}});
        let o = build(&spec, &spec["source"]).unwrap();
        let max = o
            .kanten
            .iter()
            .map(|(p, _)| p[2])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((max - (2. + (3. + 1.1 - 0.2 * 2f64.sqrt() - 0.1) / 0.9)).abs() < 1e-8);
        let result = form::Form::new(
            &spec,
            spec["source"].clone(),
            &BTreeMap::from([("/head/gap".into(), "0,2".into())]),
            "",
        );
        assert!(
            result.error.is_empty() && !result.lines.is_empty(),
            "{}",
            result.error
        );
        let second = build(&spec, &result.value).unwrap();
        assert_ne!(o, second);
        let err = form::Form::new(
            &spec,
            result.value,
            &BTreeMap::from([("/axis/b/y".into(), "6".into())]),
            "",
        );
        assert!(err.error.contains("First"), "{}", err.error);
    }
}
