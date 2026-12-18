//! Format 2 stores plates in the header, separate from the drawing rows.
//! Slots locate geometry in this revision. Only the registry token identifies it.
use super::{Datei, Objekt, P, R};
use crate::plan::Pt;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn positive(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| *x > 0.)
}
fn finish(p: &Value) -> Option<f64> {
    p["finish"].as_f64().filter(|x| *x >= 0.)
}

pub(super) fn elevations(h: &Value, n: usize) -> Vec<Option<f64>> {
    let mut z = vec![None; n];
    // PLAN omits the entire datum for ground 0 at project zero.
    let (ground, offset) = match h.get("datum") {
        None => (0, 0.),
        Some(d) => match (d["ground"].as_u64(), d["offset"].as_f64()) {
            (Some(i), Some(x)) if i < n as u64 => (i as usize, x),
            _ => return z,
        },
    };
    z[ground] = Some(offset);
    let step = |i: usize| {
        let levels = &h["levels"];
        let plate = &levels[i + 1]["plate"];
        Some(positive(&levels[i]["clear"])? + positive(&plate["slab"])? + finish(plate)?)
    };
    for i in ground + 1..n {
        z[i] = z[i - 1].zip(step(i - 1)).map(|(a, b)| a + b)
    }
    for i in (0..ground).rev() {
        z[i] = z[i + 1].zip(step(i)).map(|(a, b)| a - b)
    }
    z
}

#[derive(Deserialize)]
struct Stair {
    lower: usize,
    start: Pt,
    end: Pt,
    width: f64,
    margin: f64,
    rises: usize,
    covered: usize,
}
impl Stair {
    fn hole(&self) -> Option<Vec<P>> {
        let dx = self.end.x - self.start.x;
        let dy = self.end.y - self.start.y;
        let len = dx.hypot(dy);
        if !(3..=48).contains(&self.rises)
            || self.covered > self.rises - 2
            || self.width <= 0.
            || self.margin < 0.
            || len <= 1e-8
            || dx.abs().min(dy.abs()) > 1e-8
        {
            return None;
        }
        let fraction = self.covered as f64 / (self.rises - 1) as f64;
        let s = (self.width * 0.5 + self.margin) / len;
        let x = self.start.x + dx * fraction + dy * s;
        let y = self.start.y + dy * fraction - dx * s;
        let u = self.end.x - dy * s;
        let v = self.end.y + dx * s;
        Some(vec![[x, -y, 0.], [u, -y, 0.], [u, -v, 0.], [x, -v, 0.]])
    }
}
fn edges(p: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}
fn area(p: &[P]) -> f64 {
    edges(p)
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum::<f64>()
        .abs()
        * 0.5
}
pub(super) fn crosses((a, b): (P, P), (c, d): (P, P)) -> bool {
    let side = |p: P, q: P, r: P| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    (0..2).all(|i| a[i].min(b[i]) <= c[i].max(d[i]) && c[i].min(d[i]) <= a[i].max(b[i]))
        && side(a, b, c) * side(a, b, d) <= 0.
        && side(c, d, a) * side(c, d, b) <= 0.
}
fn inside(p: P, ring: &[P]) -> bool {
    edges(ring)
        .filter(|(a, b)| {
            (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        })
        .count()
        % 2
        == 1
}
fn profile(plate: &Value, holes: &[Vec<P>]) -> Option<Vec<Vec<P>>> {
    let outline = plate["outline"].as_array()?;
    if !(3..=256).contains(&outline.len()) {
        return None;
    }
    let outer = outline
        .iter()
        .map(|p| Some([p["x"].as_f64()?, -p["y"].as_f64()?, 0.]))
        .collect::<Option<Vec<P>>>()?;
    if !area(&outer).is_finite() || area(&outer) <= 1e-8 {
        return None;
    }
    for (i, e) in edges(&outer).enumerate() {
        if e.0 == e.1
            || edges(&outer)
                .enumerate()
                .skip(i + 2)
                .any(|(j, f)| (i != 0 || j + 1 != outer.len()) && crosses(e, f))
        {
            return None;
        }
    }
    let mut rings = vec![outer];
    for hole in holes {
        if !inside(hole[0], &rings[0])
            || rings
                .iter()
                .any(|r| edges(r).any(|e| edges(hole).any(|f| crosses(e, f))))
            || rings[1..]
                .iter()
                .any(|r| inside(hole[0], r) || inside(r[0], hole))
        {
            return None;
        }
        rings.push(hole.clone());
    }
    Some(rings)
}

#[derive(Deserialize)]
struct Entry {
    slot: String,
    kind: String,
    token: String,
}
type Registry = BTreeMap<String, Entry>;
fn token<'a>(entries: &'a Registry, slot: &str, kind: &str) -> R<&'a str> {
    entries
        .get(slot)
        .filter(|e| e.kind == kind)
        .map(|e| e.token.as_str())
        .ok_or_else(|| format!("{slot} · eindeutige PLAN-Zuordnung für {kind} fehlt"))
}

struct Layer<'a> {
    slot: String,
    name: &'static str,
    base: f64,
    depth: f64,
    level: &'a str,
    storey: &'a str,
    rings: &'a [Vec<P>],
}
impl Layer<'_> {
    fn insert(&self, d: &mut Datei, reg: &Registry, plate: &Value) -> R<()> {
        let covering = self.slot.starts_with("floor/");
        let id = token(reg, &self.slot, if covering { "COVERING" } else { "SLAB" })?;
        let (kanten, flaechen) =
            crate::ifc::prism(self.rings.to_vec(), [0., 0., self.depth], |[x, y, z]| {
                Some([x, y, self.base + z])
            })
            .ok_or("Kontur nicht darstellbar")?;
        let net = area(&self.rings[0]) - self.rings[1..].iter().map(|r| area(r)).sum::<f64>();
        let mut props = BTreeMap::from([
            ("Geschosskennung".into(), self.storey.into()),
            ("Unterkante".into(), format!("{:.4} m", self.base)),
            (
                "Oberkante".into(),
                format!("{:.4} m", self.base + self.depth),
            ),
            ("Dicke".into(), format!("{:.4} m", self.depth)),
            ("Nettofläche".into(), format!("{net:.4} m²")),
            (
                "Treppenöffnungen".into(),
                (self.rings.len() - 1).to_string(),
            ),
        ]);
        if covering {
            for (key, label) in [("top", "Belag"), ("screed", "Estrich")] {
                props.insert(
                    label.into(),
                    plate[key]
                        .as_f64()
                        .map_or_else(|| "offen".into(), |x| format!("{x:.4} m")),
                );
            }
        }
        if self.slot == "roof-slab" {
            match token(reg, "roof", "ROOF") {
                Ok(parent) => {
                    props.insert("Dachkennung".into(), parent.into());
                }
                Err(e) => d.warn.push(e),
            }
        }
        d.obj.insert(
            id.into(),
            Objekt {
                name: format!("{} · {}", self.name, self.level),
                art: self.name.into(),
                ebene: self.level.into(),
                kanten,
                flaechen,
                hoehe: Some(self.depth),
                eigenschaften: props,
                ..Default::default()
            },
        );
        Ok(())
    }
}
pub(super) fn read(d: &mut Datei, header: &Value, levels: &[String], z: &[Option<f64>]) -> R<()> {
    let h = &header["book"]["house"];
    if h.is_null() {
        return Ok(());
    }
    let mut reg = Registry::new();
    let mut ids = BTreeSet::new();
    if let Some(other) = header.get("other") {
        for raw in other.as_array().ok_or("PLAN-Register unlesbar")? {
            let entry: Entry =
                serde_json::from_value(raw.clone()).map_err(|_| "PLAN-Eintrag unvollständig")?;
            if entry.token.trim().is_empty()
                || d.obj.contains_key(&entry.token)
                || !ids.insert(entry.token.clone())
                || reg.contains_key(&entry.slot)
            {
                return Err(format!(
                    "PLAN-Kennung fehlt oder kollidiert bei {}",
                    entry.slot
                ));
            }
            reg.insert(entry.slot.clone(), entry);
        }
    }
    let Some(floors) = h["levels"].as_array() else {
        d.warn.push("Geschossplatten im PLAN-Kopf fehlen".into());
        return Ok(());
    };
    if floors.len() != levels.len() {
        return Err("PLAN-Geschosse und Zeichnungsebenen stimmen nicht überein".into());
    }
    let mut holes = vec![vec![]; levels.len()];
    if let Some(stairs) = h.get("stairs") {
        for raw in stairs.as_array().ok_or("Treppenangaben unlesbar")? {
            let stair: Stair =
                serde_json::from_value(raw.clone()).map_err(|_| "Treppenöffnung unvollständig")?;
            if stair.lower >= levels.len() - 1 {
                return Err("Treppenbezug außerhalb der Geschosse".into());
            }
            holes[stair.lower + 1].push(stair.hole().ok_or("Treppenöffnung ungültig")?);
        }
    }
    for (i, level) in levels.iter().enumerate() {
        let storey = match token(&reg, &format!("storey/{i}"), "BUILDINGSTOREY") {
            Ok(id) => id,
            Err(e) => {
                d.warn.push(e);
                continue;
            }
        };
        let Some(ffb) = z[i] else {
            d.warn
                .push(format!("{level} · Höhenbezug offen, keine Platten"));
            continue;
        };
        for roof in [false, true] {
            if roof && i + 1 != levels.len() {
                continue;
            }
            let slot = if roof {
                "roof-slab".to_owned()
            } else {
                format!("slab/{i}")
            };
            let plate = if roof {
                &h["roof"]
            } else {
                &floors[i]["plate"]
            };
            let Some(rings) = profile(plate, if roof { &[] } else { &holes[i] }) else {
                d.warn.push(format!(
                    "{level} · {slot} · Kontur oder Öffnung fehlt oder ist ungültig"
                ));
                continue;
            };
            let mut add = |slot, name, base, depth| {
                if let Err(e) = (Layer {
                    slot,
                    name,
                    base,
                    depth,
                    level,
                    storey,
                    rings: &rings,
                })
                .insert(d, &reg, plate)
                {
                    d.warn.push(e)
                }
            };
            if roof {
                if let Some((clear, depth)) =
                    positive(&floors[i]["clear"]).zip(positive(&plate["slab"]))
                {
                    add(slot, "Dachplatte", ffb + clear, depth)
                } else {
                    d.warn.push(format!("{level} · Dachhöhe oder Dicke offen"))
                }
            } else if let Some(t) = finish(plate) {
                if t > 0. {
                    add(format!("floor/{i}"), "Bodenaufbau", ffb - t, t)
                }
                if let Some(depth) = positive(&plate["slab"]) {
                    add(slot, "Tragplatte", ffb - t - depth, depth)
                } else {
                    d.warn.push(format!("{level} · Plattendicke offen"))
                }
            } else {
                d.warn.push(format!("{level} · Bodenaufbau offen"))
            }
        }
    }
    Ok(())
}
