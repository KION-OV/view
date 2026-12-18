use super::*;
use crate::schnitt::{cuts, Cuts, Plane};
#[derive(Default)]
pub(super) struct Szene {
    planes: Cuts,
    sections: [BTreeMap<String, Vec<crate::schnitt::Section>>; 2],
    cache: Option<(
        Blick,
        [usize; 2],
        TextureHandle,
        Vec<u32>,
        Vec<(usize, String, Option<usize>)>,
    )>,
}
fn cut(a: P, b: P, plane: Plane) -> P {
    let t = plane.side(a) / (plane.side(a) - plane.side(b));
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}
fn clip(mut pts: Vec<P>, planes: &Cuts) -> Vec<P> {
    for plane in planes {
        if let Some(h) = plane {
            let mut out = vec![];
            for (j, &a) in pts.iter().enumerate() {
                let b = pts[(j + 1) % pts.len()];
                if h.side(a) <= 0. {
                    out.push(a)
                }
                if (h.side(a) <= 0.) != (h.side(b) <= 0.) {
                    out.push(cut(a, b, *h))
                }
            }
            pts = out
        }
    }
    pts
}
struct Raster {
    w: usize,
    h: usize,
    z: Vec<f32>,
    ids: Vec<u32>,
    image: ColorImage,
}
impl Raster {
    fn pixel(&mut self, x: usize, y: usize, z: f64, id: u32, c: Color32) {
        if x >= self.w || y >= self.h {
            return;
        }
        let i = y * self.w + x;
        if z as f32 >= self.z[i] {
            self.z[i] = z as f32;
            self.ids[i] = id;
            self.image.pixels[i] = c
        }
    }
    fn triangle(&mut self, [a, b, c]: [P; 3], id: u32, color: Color32) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let ex = c[0] - a[0];
        let ey = c[1] - a[1];
        let det = dx * ey - dy * ex;
        if det.abs() < 1e-8 {
            return;
        }
        let dz = b[2] - a[2];
        let ez = c[2] - a[2];
        let nx = dy * ez - dz * ey;
        let ny = dz * ex - dx * ez;
        let l = 0.56 + 0.44 * (0.36 * nx - 0.58 * ny + 0.72 * det).abs() / nx.hypot(ny).hypot(det);
        let shade = |x: u8| (x as f64 * l) as u8;
        let color = Color32::from_rgb(shade(color.r()), shade(color.g()), shade(color.b()));
        for y in (a[1].min(b[1]).min(c[1]) as usize)
            ..(a[1].max(b[1]).max(c[1]).ceil() as usize).min(self.h)
        {
            let py = y as f64 + 0.5 - a[1];
            for x in (a[0].min(b[0]).min(c[0]) as usize)
                ..(a[0].max(b[0]).max(c[0]).ceil() as usize).min(self.w)
            {
                let px = x as f64 + 0.5 - a[0];
                let u = (px * ey - py * ex) / det;
                let v = (py * dx - px * dy) / det;
                if u >= -1e-7 && v >= -1e-7 && u + v <= 1.0000001 {
                    self.pixel(x, y, a[2] + u * dz + v * ez, id, color)
                }
            }
        }
    }
    fn line(&mut self, a: P, b: P, id: u32, c: Color32, r: i32, overlay: bool) {
        let count = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil() as usize).clamp(1, 100000);
        for j in 0..=count {
            let f = j as f64 / count as f64;
            let at = |i: usize| a[i] + (b[i] - a[i]) * f;
            let (x, y) = (at(0).floor() as i32, at(1).floor() as i32);
            if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
                continue;
            }
            for i in -r..=r {
                for k in -r..=r {
                    self.pixel(
                        (x + i) as usize,
                        (y + k) as usize,
                        if overlay { 1e24 } else { at(2) + 1.2 },
                        id,
                        c,
                    )
                }
            }
        }
    }
}
impl Szene {
    fn berechne(&mut self, planes: Cuts, data: &[Option<Datei>; 3]) {
        if self.planes == planes {
            return;
        }
        self.planes = planes;
        self.sections = Default::default();
        if planes.iter().all(Option::is_none) {
            return;
        }
        for (i, d) in data[..2].iter().enumerate() {
            let Some(d) = d else { continue };
            for (id, o) in &d.obj {
                self.sections[i].insert(
                    id.clone(),
                    crate::schnitt::calculate(&o.flaechen, &o.parts, planes, o.blocked),
                );
            }
        }
    }
    pub(super) fn report(&mut self, ui: &mut Ui, b: &Blick, data: &[Option<Datei>; 3]) {
        let Some(planes) = cuts([b.x, b.y, b.schnitt], b.free) else {
            ui.colored_label(
                crate::design::WARNUNG,
                "Ungültige Ebene · Auswertung gesperrt",
            );
            return;
        };
        if b.pdf || planes.iter().all(Option::is_none) {
            return;
        }
        self.berechne(planes, data);
        ui.strong("Schnittflächen · Projektmaße");
        ui.small("Orange markiert die verbleibende Fläche bis zu den aktiven Ebenen. Werte je Bauteil, ohne Verrechnung überlappender Körper.");
        let mut keys = [b.id.as_str(), b.id.as_str()];
        if let Some(old) = b.paare.get(&b.id) {
            keys[0] = old.as_str()
        }
        let mut values = [[None; 4]; 2];
        for i in 0..2 {
            let Some(d) = &data[i] else { continue };
            let label = ["A", "B"][i];
            let failed = self.sections[i]
                .values()
                .filter(|v| v.iter().any(|s| s.warning.is_some()))
                .count();
            if failed > 0 {
                ui.colored_label(
                    crate::design::WARNUNG,
                    format!("{label} · {failed} Objekte ohne eindeutige Körperauswertung"),
                );
            }
            let Some(results) = self.sections[i].get(keys[i]) else {
                continue;
            };
            ui.label(format!("{label} · {} · {}", d.info.revision, keys[i]));
            for s in results {
                let axis = ["X", "Y", "Z", "Frei"][s.axis];
                ui.strong(format!("{axis} = {:.5} m", s.level));
                if s.axis == 3 {
                    ui.small(format!("Normale {:.6?}", s.normal));
                }
                if let Some(reason) = s.warning {
                    ui.colored_label(crate::design::WARNUNG, format!("Gesperrt · {reason}"));
                    continue;
                }
                if s.parts > 1 || s.shells > 1 {
                    ui.small(format!(
                        "{} Teilkörper · {} Hüllen · vereinigter Schnitt",
                        s.parts, s.shells
                    ));
                }
                let Some(net) = s.net else {
                    ui.label("Keine durchtrennte Fläche");
                    continue;
                };
                values[i][s.axis] = Some(net);
                ui.label(format!(
                    "{:.5} m² − {:.5} m² = {:.5} m² netto",
                    s.gross, s.openings, net
                ));
                for (j, r) in s.rings.iter().enumerate() {
                    ui.push_id((i, s.axis, j), |ui| {
                        ui.collapsing(
                            format!(
                                "{} {} · {:.5} m² · Umfang {:.4} m",
                                if r.hole { "Öffnung" } else { "Außenkontur" },
                                j + 1,
                                r.area,
                                r.perimeter
                            ),
                            |ui| {
                                for (n, (p, q)) in r.edges().enumerate() {
                                    ui.label(format!("Kante {} · {:.5} m", n + 1, r.lengths[n]));
                                    ui.small(format!(
                                        "({:.4}, {:.4}, {:.4}) → ({:.4}, {:.4}, {:.4})",
                                        p[0], p[1], p[2], q[0], q[1], q[2]
                                    ));
                                }
                            },
                        );
                    });
                }
            }
        }
        if b.id.is_empty() {
            ui.label("Bauteil für Maße und Konturen auswählen.");
        }
        for (j, axis) in ["X", "Y", "Z", "Frei"].iter().enumerate() {
            if let (Some(a), Some(z)) = (values[0][j], values[1][j]) {
                ui.strong(format!("Δ {axis} · B − A {:+.5} m²", z - a));
            }
        }
    }
    pub(super) fn zeichnen(
        &mut self,
        ui: &mut Ui,
        b: &mut Blick,
        daten: &[Option<Datei>; 3],
    ) -> bool {
        let (res, p) = ui.allocate_painter(
            vec2(ui.available_width().max(10.), 410.),
            Sense::click_and_drag(),
        );
        let rect = res.rect;
        let size = [(rect.width() as usize).clamp(10, 2048), 410];
        let [w, h] = size;
        if res.dragged_by(PointerButton::Secondary) {
            b.azimut = (b.azimut + res.drag_delta().x * 0.45).rem_euclid(360.);
            b.winkel = (b.winkel + res.drag_delta().y * 0.45).clamp(0., 180.)
        } else if res.dragged() {
            let delta = res.drag_delta() / rect.width();
            b.mitte[0] += delta.x;
            b.mitte[1] += delta.y
        }
        if !self
            .cache
            .as_ref()
            .is_some_and(|(v, s, ..)| v == b && *s == size)
        {
            let mut rast = Raster {
                w,
                h,
                z: vec![f32::NEG_INFINITY; w * h],
                ids: vec![0; w * h],
                image: ColorImage::new(size, Color32::from_rgb(241, 245, 248)),
            };
            let mut names = vec![(0, String::new(), None)];
            let (sa, ca) = (b.azimut as f64).to_radians().sin_cos();
            let (si, co) = (b.winkel as f64).to_radians().sin_cos();
            let origin = daten[1]
                .as_ref()
                .or(daten[0].as_ref())
                .unwrap()
                .info
                .verschiebung;
            let project = |[x, y, z]: P| {
                let (x, y, z) = (x + origin[0], y + origin[1], z + origin[2]);
                let u = x * ca - y * sa;
                let v = y * ca + x * sa;
                [u, -v * co - z * si, z * co - v * si]
            };
            let mut low = [f64::INFINITY; 3];
            let mut high = [f64::NEG_INFINITY; 3];
            let mut objects = vec![];
            for (i, d) in daten[..2].iter().enumerate() {
                let Some(d) = d else { continue };
                for (k, o) in &d.obj {
                    let sel = *k == b.id || i == 0 && b.paare.get(&b.id) == Some(k);
                    let old = i == 0 && daten[1].is_some();
                    if old
                        && !b.alt
                        && daten[1]
                            .as_ref()
                            .is_some_and(|q| q.obj.contains_key(k) || !sel)
                        || b.aus.contains(k)
                        || !b.ebene.is_empty() && b.ebene != o.ebene
                        || matches!(o.art.as_str(), "IFCOPENINGELEMENT" | "IFCSPACE") && !sel
                        || b.isoliert && !sel
                    {
                        continue;
                    }
                    let changed = daten[0].as_ref().is_some_and(|a| a.obj.get(k) != Some(o));
                    objects.push((i, k, o, sel, old, changed));
                    for &(a, c) in &o.kanten {
                        for p in [project(a), project(c)] {
                            for j in 0..3 {
                                low[j] = low[j].min(p[j]);
                                high[j] = high[j].max(p[j])
                            }
                        }
                    }
                }
            }
            let scale = ((w as f64 - 8.) / (high[0] - low[0]).max(0.01))
                .min(390. / (high[1] - low[1]).max(0.01))
                * b.zoom as f64;
            let screen = |p: P| {
                let v = project(p);
                let at = |j: usize| (v[j] - (low[j] + high[j]) * 0.5) * scale;
                [
                    at(0) + w as f64 * (0.5 + b.mitte[0] as f64),
                    at(1) + h as f64 * 0.5 + w as f64 * b.mitte[1] as f64,
                    at(2),
                ]
            };
            let planes = cuts([b.x, b.y, b.schnitt], b.free).unwrap_or_default();
            self.berechne(planes, daten);
            if !b.draht {
                for &(i, k, o, sel, old, changed) in &objects {
                    if old && b.alt {
                        continue;
                    }
                    let id = names.len() as u32;
                    names.push((i, k.clone(), None));
                    let color = if sel {
                        Color32::from_rgb(30, 209, 221)
                    } else if changed && b.alt {
                        Color32::from_rgb(147, 204, 217)
                    } else if o.art == "IFCWINDOW" {
                        Color32::from_rgb(139, 181, 203)
                    } else {
                        Color32::from_rgb(238, 232, 218)
                    };
                    for f in &o.flaechen {
                        let poly = clip(f.to_vec(), &planes);
                        for j in 2..poly.len() {
                            rast.triangle([poly[0], poly[j - 1], poly[j]].map(screen), id, color)
                        }
                    }
                }
            }
            // Caps participate in the same depth and picking buffers as source faces.
            for &(i, k, _, sel, old, _) in &objects {
                let Some(sections) = self.sections[i].get(k) else {
                    continue;
                };
                let id = names.len() as u32;
                names.push((i, k.clone(), None));
                for s in sections {
                    if !b.draht && !(old && b.alt) {
                        for tri in &s.triangles {
                            rast.triangle(
                                tri.map(screen),
                                id,
                                if sel {
                                    Color32::from_rgb(255, 182, 70)
                                } else {
                                    Color32::from_rgb(243, 145, 55)
                                },
                            )
                        }
                    }
                    for r in &s.rings {
                        for (a, c) in r.edges() {
                            rast.line(
                                screen(a),
                                screen(c),
                                id,
                                if old {
                                    Color32::from_rgb(182, 93, 15)
                                } else {
                                    Color32::from_rgb(133, 50, 12)
                                },
                                if sel { 1 } else { 0 },
                                old && b.alt,
                            )
                        }
                    }
                }
            }
            for &(i, k, o, sel, old, _) in &objects {
                let color = if old {
                    Color32::from_rgb(182, 93, 15)
                } else if sel {
                    crate::design::TEAL
                } else {
                    Color32::from_rgb(57, 73, 90)
                };
                for (j, &(mut a, mut c)) in o.kanten.iter().enumerate() {
                    let mut show = true;
                    for h in &planes {
                        if let Some(h) = h {
                            if h.side(a) > 0. && h.side(c) > 0. {
                                show = false;
                                break;
                            }
                            if h.side(a) > 0. {
                                a = cut(a, c, *h)
                            } else if h.side(c) > 0. {
                                c = cut(a, c, *h)
                            }
                        }
                    }
                    if !show {
                        continue;
                    }
                    let id = names.len() as u32;
                    names.push((i, k.clone(), Some(j)));
                    let marked = b
                        .kante
                        .as_ref()
                        .is_some_and(|(n, index)| *index == j && *n == format!("{i}{k}"));
                    rast.line(
                        screen(a),
                        screen(c),
                        id,
                        if marked { Color32::RED } else { color },
                        if marked {
                            2
                        } else if sel {
                            1
                        } else {
                            0
                        },
                        old && b.alt || marked,
                    )
                }
            }
            let tex = ui
                .ctx()
                .load_texture("Modell", rast.image, TextureOptions::LINEAR);
            self.cache = Some((b.clone(), size, tex, rast.ids, names))
        }
        let (_, _, tex, ids, names) = self.cache.as_ref().unwrap();
        p.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        if names.len() == 1 || ids.iter().all(|i| *i == 0) {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Keine sichtbare Geometrie",
                FontId::default(),
                crate::design::INK,
            );
        }
        if let Some(pt) = res.interact_pointer_pos().filter(|_| res.clicked()) {
            let rel = pt - rect.min;
            let x = (rel.x * w as f32 / rect.width()) as i32;
            let y = rel.y as i32;
            let mut best = 50;
            let mut pick = None;
            for dy in -6..=6 {
                for dx in -6..=6 {
                    let (x, y) = ((x + dx) as usize, (y + dy) as usize);
                    if x >= w || y >= h {
                        continue;
                    }
                    let id = ids[y * w + x] as usize;
                    if id == 0 {
                        continue;
                    }
                    let score = dx * dx + dy * dy + if names[id].2.is_none() { 30 } else { 0 };
                    if score < best {
                        best = score;
                        pick = Some(id)
                    }
                }
            }
            if let Some(id) = pick {
                let (i, k, j) = &names[id];
                b.id = k.clone();
                b.kante = j.map(|j| (format!("{i}{k}"), j));
                return true;
            }
        }
        false
    }
}
