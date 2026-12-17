use crate::quellen::*;
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::mpsc,
};
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Blatt {
    drehung: u8,
    referenz: Option<[[f32; 2]; 2]>,
    meter: f64,
    messung: Option<[[f32; 2]; 2]>,
}
impl Blatt {
    fn wert(&self) -> Option<f64> {
        let len = |[a, b]: [[f32; 2]; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) as f64;
        let l = len(self.referenz?);
        (l > 0. && self.meter > 0.).then_some(self.meter * len(self.messung?) / l)
    }
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Blick {
    id: String,
    ebene: String,
    aus: BTreeSet<String>,
    zoom: f32,
    mitte: [f32; 2],
    winkel: f32,
    schnitt: Option<f64>,
    alt: bool,
    pdf: bool,
    seite: usize,
    blaetter: BTreeMap<usize, Blatt>,
    kante: Option<(String, usize)>,
    paare: BTreeMap<String, String>,
    auftrag: Option<Value>,
}
#[derive(Serialize, Deserialize)]
struct Paket {
    schema: String,
    quellen: [Option<Quelle>; 3],
    blick: Blick,
}
fn pruefen(q: &Value, d: &Datei) -> R<()> {
    let s = &d.info;
    if q.as_object().map(|o| o.len()) != Some(11)
        || q["schemaVersion"] != "kionov.plan-handoff/1"
        || q["source"] != "KIONOV.plan"
        || q["appId"] != "view"
        || q["scope"] != "modelView"
        || q["tool"] != "compareElement"
        || q["operationId"].as_str().unwrap_or("").trim().is_empty()
    {
        return Err("Direkten VIEW-Auftrag ohne Freigabe wählen.".into());
    }
    if s.format != "kplan"
        || s.modell.trim().is_empty()
        || s.revision_id.trim().is_empty()
        || !s.snapshot.strip_prefix("sha256:").is_some_and(|x| {
            x.len() == 64
                && x.bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        })
        || q["projectId"] != s.projekt
        || q["modelId"] != s.modell
        || q["revisionId"] != s.revision_id
        || q["snapshotHash"] != s.snapshot
    {
        return Err("PLAN-Identität fehlt oder Auftrag ist veraltet.".into());
    }
    let mut ids = BTreeSet::new();
    for id in q["focus"].as_array().ok_or("Auswahl fehlt")? {
        let k = id.as_str().ok_or("Objektkennung fehlt")?;
        if !ids.insert(k) || !d.obj.contains_key(k) {
            return Err("Auswahl ist nicht eindeutig auflösbar.".into());
        }
    }
    if ids.is_empty() {
        return Err("Kein Objekt ausgewählt".into());
    }
    Ok(())
}
fn vergleich(a: &Objekt, b: &Objekt) -> String {
    let pair = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(x), Some(y)) => format!("{x:.3} → {y:.3} m ({:+.3} m)", y - x),
        _ => "offen".into(),
    };
    let area = match (a.breite, a.hoehe, b.breite, b.hoehe) {
        (Some(w), Some(h), Some(x), Some(y)) => format!("{:+.2} m²", x * y - w * h),
        _ => "offen".into(),
    };
    format!(
        "Breite {}\nHöhe {}\nBrüstung {}\nRechteckige Öffnung {area}",
        pair(a.breite, b.breite),
        pair(a.hoehe, b.hoehe),
        pair(a.bruestung, b.bruestung)
    )
}
fn schreiben(p: &Path, v: &Value) -> R<()> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(p)
        .map_err(|e| e.to_string())?;
    f.write_all(&bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())?;
    if std::fs::read(p).map_err(|e| e.to_string())? != bytes {
        return Err("Dateiprüfung fehlgeschlagen".into());
    }
    Ok(())
}
enum Import {
    Quelle(usize, Datei),
    Bild(usize, u8, ColorImage),
}
#[derive(Default)]
pub struct View {
    daten: [Option<Datei>; 3],
    b: Blick,
    gesichert: Blick,
    zurueck: Vec<Blick>,
    vor: Vec<Blick>,
    laden: Option<mpsc::Receiver<R<Import>>>,
    bild: Option<(usize, u8, TextureHandle)>,
    pub info: String,
    filter: String,
    pfad: String,
    kandidat: String,
    vorschlag: Option<Blick>,
    punkt: Option<[f32; 2]>,
    kalibrieren: bool,
    wechsel: Option<(usize, Datei)>,
    fehlerbild: bool,
}
impl View {
    pub fn oeffnen(&mut self, c: &Context) {
        if let Some(p) = self.pfad(false) {
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            self.laden(
                c,
                match ext.as_str() {
                    "pdf" => 2,
                    "json" => 3,
                    _ => self.slot(),
                },
                p,
            )
        }
    }
    pub fn slot(&self) -> usize {
        usize::from(self.daten[0].is_some())
    }
    pub fn offen(&self) -> bool {
        self.b != self.gesichert
    }
    fn quellen(&self) -> [Option<Quelle>; 3] {
        std::array::from_fn(|i| self.daten[i].as_ref().map(|d| d.info.clone()))
    }
    fn modell(&self) -> Option<&Datei> {
        self.daten[1].as_ref().or(self.daten[0].as_ref())
    }
    pub fn titel(&self) -> String {
        self.modell()
            .or(self.daten[2].as_ref())
            .map_or("Lokale Dateien".into(), |d| {
                format!("{} · {}", d.info.format.to_uppercase(), d.info.revision)
            })
    }
    fn notiere(&mut self, alt: Blick) {
        if alt != self.b {
            self.vor.clear();
            if self.zurueck.len() >= 80 {
                self.zurueck.remove(0);
            }
            self.zurueck.push(alt);
            self.vorschlag = None;
        }
    }
    pub fn undo(&mut self, redo: bool) {
        let (a, b) = if redo {
            (&mut self.vor, &mut self.zurueck)
        } else {
            (&mut self.zurueck, &mut self.vor)
        };
        if let Some(v) = a.pop() {
            b.push(std::mem::replace(&mut self.b, v));
            self.reset()
        }
    }
    fn reset(&mut self) {
        self.vorschlag = None;
        self.punkt = None;
        self.kandidat.clear();
        self.fehlerbild = false;
        self.info.clear()
    }
    fn neu(&mut self, b: Blick) {
        self.b = b;
        self.gesichert = self.b.clone();
        self.zurueck.clear();
        self.vor.clear();
        self.reset();
        self.bild = None;
    }
    fn setze(&mut self, i: usize, d: Datei) {
        self.daten[i] = Some(d);
        let mut initial = Blick {
            zoom: 1.,
            seite: 1,
            pdf: i == 2,
            ..Default::default()
        };
        if self.daten[2].is_some() {
            initial.blaetter.insert(1, Blatt::default());
        }
        self.neu(initial);
    }
    fn job(&mut self, c: &Context, f: impl FnOnce() -> R<Import> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.laden = Some(rx);
        let ctx = c.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }
    pub fn laden(&mut self, c: &Context, i: usize, p: PathBuf) {
        if self.laden.is_some() || self.wechsel.is_some() {
            self.info = "Bitte zuerst den laufenden Import abschließen.".into();
            return;
        }
        self.info.clear();
        if i < 3 {
            self.job(c, move || Ok(Import::Quelle(i, Datei::lesen(p, i == 2)?)))
        } else if let Err(e) = self.json(i, &p) {
            self.info = e
        }
    }
    fn aktuell(&self) -> R<()> {
        for d in self.daten.iter().flatten() {
            d.aktuell()?
        }
        Ok(())
    }
    fn json(&mut self, i: usize, p: &Path) -> R<()> {
        self.aktuell()?;
        let v: Value = serde_json::from_slice(&std::fs::read(p).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        if i == 3 {
            if self.offen() {
                return Err("Bitte die Ansicht zuerst sichern oder zurücksetzen.".into());
            }
            let pkt: Paket = serde_json::from_value(v).map_err(|e| e.to_string())?;
            if self.daten.iter().all(Option::is_none)
                || pkt.schema != "kionov.view/1"
                || pkt.quellen != self.quellen()
            {
                return Err("Bitte dieselben Quellen in A, B und PDF zuordnen. Dateiprüfwerte und Revisionen müssen übereinstimmen.".into());
            }
            let b = pkt.blick;
            if !(0.1..=30.).contains(&b.zoom)
                || b.seite == 0
                || b.seite > self.daten[2].as_ref().map_or(1, |d| d.info.seiten)
                || b.pdf && self.daten[2].is_none()
                || b.blaetter.values().any(|x| x.drehung > 3)
            {
                return Err("Ungültige Kamera oder PDF-Seite".into());
            }
            if !b.id.is_empty()
                && !self.daten[..2]
                    .iter()
                    .flatten()
                    .any(|d| d.obj.contains_key(&b.id))
            {
                return Err("Auswahl fehlt in den Quellen".into());
            }
            if let Some(q) = &b.auftrag {
                pruefen(q, self.modell().ok_or("Modell fehlt")?)?
            }
            self.neu(b)
        } else {
            let d = self.modell().ok_or("Bitte PLAN-Stand öffnen")?;
            pruefen(&v, d)?;
            if self
                .b
                .auftrag
                .as_ref()
                .is_some_and(|q| q["operationId"] == v["operationId"])
            {
                return Err("Auftrag bereits geladen".into());
            }
            let alt = self.b.clone();
            self.b.id = v["focus"][0].as_str().unwrap().into();
            self.b.auftrag = Some(v);
            self.b.pdf = false;
            self.b.ebene.clear();
            self.notiere(alt)
        }
        Ok(())
    }
    fn pfad(&self, save: bool) -> Option<PathBuf> {
        if !self.pfad.trim().is_empty() {
            return Some(self.pfad.trim().into());
        }
        #[cfg(windows)]
        {
            let f = rfd::FileDialog::new();
            if save {
                f.set_file_name("Ansicht.json").save_file()
            } else {
                f.pick_file()
            }
        }
        #[cfg(not(windows))]
        {
            let _ = save;
            None
        }
    }
    pub fn sichern(&mut self, rueckgabe: bool) {
        if let Some(p) = self.pfad(true) {
            self.info = match self.export(&p, rueckgabe) {
                Ok(()) => "Neue Datei lokal gesichert und geprüft.".into(),
                Err(e) => e,
            }
        } else if !cfg!(windows) {
            self.info = "Bitte einen neuen Dateipfad eintragen.".into()
        }
    }
    fn export(&mut self, p: &Path, rueckgabe: bool) -> R<()> {
        if self.daten.iter().all(Option::is_none) {
            return Err("Zuerst Quellen öffnen".into());
        }
        self.aktuell()?;
        let pkt = json!(Paket {
            schema: "kionov.view/1".into(),
            quellen: self.quellen(),
            blick: self.b.clone()
        });
        if rueckgabe {
            let q = self.b.auftrag.as_ref().ok_or("PLAN-Auftrag fehlt")?;
            pruefen(q, self.modell().ok_or("Stand fehlt")?)?;
            if !q["focus"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == &self.b.id)
            {
                return Err("Auswahl außerhalb des Auftrags".into());
            }
            schreiben(
                p,
                &json!({"request":q,"result":{"type":"viewpoint.created","baseRevision":q["revisionId"],"undoRef":q["operationId"],"automaticApproval":false,"automaticPublication":false,"payload":pkt}}),
            )
        } else {
            schreiben(p, &pkt)?;
            self.gesichert = self.b.clone();
            Ok(())
        }
    }
    fn poll(&mut self, c: &Context) {
        let Some(rx) = &self.laden else { return };
        let r = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            _ => Err("Import beendet".into()),
        };
        self.laden = None;
        match r {
            Ok(Import::Quelle(i, d)) => {
                if i < 2
                    && self.daten[1 - i].as_ref().is_some_and(|a| {
                        a.info.format != d.info.format
                            || a.info.projekt.is_empty()
                            || a.info.projekt != d.info.projekt
                            || a.info.modell != d.info.modell
                    })
                {
                    self.info = "Format, Projekt oder Modell passen nicht zusammen.".into()
                } else if self.offen() {
                    self.wechsel = Some((i, d))
                } else {
                    self.setze(i, d)
                }
            }
            Err(e) => {
                self.info = e;
                self.fehlerbild = true
            }
            Ok(Import::Bild(n, r, img)) => {
                self.bild = Some((n, r, c.load_texture("Plan", img, Default::default())))
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());
        ui.heading("Modelle und Pläne");
        ui.horizontal_wrapped(|ui| {
            for (i, s) in [
                "A öffnen",
                "B öffnen",
                "PDF öffnen",
                "Ansicht laden",
                "PLAN-Auftrag",
            ]
            .iter()
            .enumerate()
            {
                if ui.button(*s).clicked() {
                    if let Some(p) = self.pfad(false) {
                        self.laden(ui.ctx(), i, p)
                    } else if !cfg!(windows) {
                        self.info = "Dateipfad eintragen".into()
                    }
                }
            }
            if ui.button("Ansicht sichern").clicked() {
                self.sichern(false)
            }
            if ui
                .add_enabled(
                    !self.offen() && self.laden.is_none() && self.wechsel.is_none(),
                    Button::new("Quellen schließen"),
                )
                .clicked()
            {
                *self = Self::default();
            }
            if ui.button("Zurücksetzen").clicked() {
                let alt = self.b.clone();
                self.b = self.gesichert.clone();
                self.notiere(alt);
                self.reset()
            }
        });
        ui.add(
            TextEdit::singleline(&mut self.pfad)
                .hint_text("Dateipfad · alternativ Windows-Dialog")
                .desired_width(f32::INFINITY),
        );
        if let Some((i, d)) = &self.wechsel {
            ui.label(format!("{} öffnen und die aktuelle Ansicht zurücksetzen? Ungesicherte Änderungen gehen verloren.",d.info.revision));
            let _ = i;
            if ui.button("Verwerfen und öffnen").clicked() {
                let (i, d) = self.wechsel.take().unwrap();
                self.setze(i, d)
            }
            if ui.button("Abbrechen").clicked() {
                self.wechsel = None
            }
            return;
        }
        if self.laden.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.button("Import abbrechen").clicked() {
                    self.laden = None;
                    self.fehlerbild = true
                }
            });
        }
        if !self.info.is_empty() {
            ui.colored_label(crate::design::WARNUNG, &self.info);
        }
        for (i, d) in self.daten.iter().enumerate() {
            if let Some(d) = d {
                ui.push_id(i, |ui| {
                    ui.collapsing(
                        format!(
                            "{} · {} · {} · {} Hinweise",
                            ["A", "B", "PDF"][i],
                            d.info.revision,
                            d.info.einheit,
                            d.warn.len()
                        ),
                        |ui| {
                            ui.label(&d.info.hash);
                            if i < 2 {
                                ui.label(format!(
                                    "Projekt {} · Ursprung {:?} · Anzeigeversatz {:?} m",
                                    d.info.projekt, d.info.ursprung, d.info.verschiebung
                                ));
                            }
                            if let Some(pt) = d.punkte.get(self.filter.trim()) {
                                ui.label(format!("Bezug {} · {pt:?} m", self.filter));
                            }
                            for w in &d.warn {
                                ui.label(w);
                            }
                        },
                    );
                });
            }
        }
        if self.daten.iter().all(Option::is_none) {
            ui.label("A und B sind zwei Stände desselben Projekts. Öffne KPLAN oder IFC4 und ergänze bei Bedarf einen PDF-Plan.");
            return;
        }
        let alt = self.b.clone();
        ui.horizontal_wrapped(|ui| {
            if self.daten[..2].iter().any(Option::is_some) {
                ui.selectable_value(&mut self.b.pdf, false, "Modell");
            }
            if self.daten[2].is_some() {
                ui.selectable_value(&mut self.b.pdf, true, "PDF-Plan");
            }
            ui.add(
                Slider::new(&mut self.b.zoom, 0.1..=30.)
                    .logarithmic(true)
                    .text("Zoom"),
            );
            if ui.button("Einpassen").clicked() {
                self.b.zoom = 1.;
                self.b.mitte = [0.; 2]
            }
        });
        if self.b.pdf {
            self.pdf(ui)
        } else if self.modell().is_some() {
            self.modell_ui(ui)
        }
        self.notiere(alt)
    }
    fn pdf(&mut self, ui: &mut Ui) {
        let Some(d) = &self.daten[2] else { return };
        let old = self.b.seite;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Seite von {}", d.info.seiten));
            ui.add(DragValue::new(&mut self.b.seite).range(1..=d.info.seiten));
            if old != self.b.seite {
                self.punkt = None;
                self.fehlerbild = false
            }
            let b = self.b.blaetter.entry(self.b.seite).or_default();
            if ui.button("90° drehen").clicked() {
                b.drehung = (b.drehung + 1) % 4;
                self.punkt = None;
                self.fehlerbild = false
            }
            if ui
                .selectable_value(&mut self.kalibrieren, true, "Referenz")
                .clicked()
            {
                self.punkt = None
            }
            ui.add(
                DragValue::new(&mut b.meter)
                    .speed(0.1)
                    .range(0.0..=1e6)
                    .suffix(" m"),
            );
            if ui
                .selectable_value(&mut self.kalibrieren, false, "Messen")
                .clicked()
            {
                self.punkt = None
            }
        });
        let n = self.b.seite;
        let b = self.b.blaetter.entry(n).or_default();
        let r = b.drehung;
        let Some((_, _, tex)) = self.bild.as_ref().filter(|(i, j, _)| (*i, *j) == (n, r)) else {
            if self.fehlerbild && ui.button("Seite erneut laden").clicked() {
                self.fehlerbild = false
            }
            if self.laden.is_none() && !self.fehlerbild {
                let p = d.pfad.clone();
                let h = d.info.hash.clone();
                self.job(ui.ctx(), move || {
                    let img = seite(&p, n, r)?;
                    if hash(&p)? != h {
                        return Err("PDF geändert".into());
                    }
                    Ok(Import::Bild(n, r, img))
                })
            }
            return;
        };
        ui.label(match b.wert() {
            Some(m) => format!("{m:.3} m · Referenz {:.3} m", b.meter),
            None => "Für ein Maß Referenzlänge eingeben und je zwei Punkte wählen.".into(),
        });
        let (res, p) =
            ui.allocate_painter(vec2(ui.available_width(), 380.), Sense::click_and_drag());
        let size = tex.size_vec2();
        let scale = (res.rect.width() / size.x).min(res.rect.height() / size.y) * self.b.zoom;
        let rect = Rect::from_center_size(
            res.rect.center() + vec2(self.b.mitte[0], self.b.mitte[1]) * res.rect.width(),
            size * scale,
        );
        p.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        let unit = size.x.max(size.y) * scale;
        if res.dragged() {
            let delta = res.drag_delta() / res.rect.width();
            self.b.mitte[0] += delta.x;
            self.b.mitte[1] += delta.y
        }
        if res.clicked() {
            if let Some(pt) = res.interact_pointer_pos().filter(|x| rect.contains(*x)) {
                let mut v = (pt - rect.center()) / unit;
                for _ in 0..r {
                    v = vec2(v.y, -v.x)
                }
                let pt = [v.x, v.y];
                if let Some(a) = self.punkt.take() {
                    if a != pt {
                        if self.kalibrieren {
                            b.referenz = Some([a, pt])
                        } else {
                            b.messung = Some([a, pt])
                        }
                    }
                } else {
                    self.punkt = Some(pt)
                }
            }
        }
        let screen = |[x, y]: [f32; 2]| {
            let mut v = vec2(x, y);
            for _ in 0..r {
                v = vec2(-v.y, v.x)
            }
            rect.center() + v * unit
        };
        for (line, color) in [
            (b.referenz, Color32::DARK_GREEN),
            (b.messung, crate::design::TEAL),
        ] {
            if let Some(l) = line {
                p.line_segment(l.map(screen), Stroke::new(3_f32, color));
            }
        }
        if let Some(pt) = self.punkt {
            p.circle_filled(screen(pt), 4., Color32::RED);
        }
    }
    fn modell_ui(&mut self, ui: &mut Ui) {
        let [a, b, _] = &self.daten;
        let mut rows = BTreeMap::new();
        let mut ebenen = BTreeSet::new();
        for d in [a, b].into_iter().flatten() {
            for (k, o) in &d.obj {
                ebenen.insert(o.ebene.clone());
                rows.insert(k, o);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(TextEdit::singleline(&mut self.filter).hint_text("Kennung oder Bauteil"));
            ComboBox::from_id_salt("geschoss")
                .selected_text(if self.b.ebene.is_empty() {
                    "Alle Geschosse"
                } else {
                    &self.b.ebene
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.b.ebene, String::new(), "Alle Geschosse");
                    for e in ebenen {
                        ui.selectable_value(&mut self.b.ebene, e.clone(), e);
                    }
                });
            if ui.button("Alle einblenden").clicked() {
                self.b.aus.clear()
            }
        });
        ui.horizontal_wrapped(|ui| {
            for label in ["Geändert", "Entfallen", "Neu", "Gleich", "Alle"] {
                if ui.small_button(label).clicked() {
                    self.filter = if label == "Alle" {
                        String::new()
                    } else {
                        format!("{label} ·")
                    };
                }
            }
        });
        let f = self.filter.to_lowercase();
        ui.scope(|ui| {
            let list = rows
                .iter()
                .filter(|(_, o)| self.b.ebene.is_empty() || self.b.ebene == o.ebene)
                .filter_map(|(&k, &o)| {
                    let status = match (a, b) {
                        (Some(a), Some(b)) => match (a.obj.get(k), b.obj.get(k)) {
                            (Some(x), Some(y)) if x != y => "Geändert",
                            (None, _) => "Neu",
                            (_, None) => "Entfallen",
                            _ => "Gleich",
                        },
                        _ => "Einzelstand",
                    };
                    let l = format!("{status} · {} · {} · {k} · {}", o.ebene, o.art, o.name);
                    l.to_lowercase().contains(&f).then_some((k, l))
                })
                .collect::<Vec<_>>();
            if list.is_empty() {
                ui.label("Keine Treffer");
            }
            ui.set_min_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
            let h = ui.spacing().interact_size.y;
            ScrollArea::vertical()
                .id_salt("treffer")
                .max_height(130.)
                .show_rows(ui, h, list.len(), |ui, range| {
                    for (k, l) in &list[range] {
                        let k = *k;
                        if ui
                            .add_sized(
                                [ui.available_width(), h],
                                SelectableLabel::new(self.b.id == *k, l.as_str()),
                            )
                            .clicked()
                        {
                            self.b.id = k.clone();
                            self.b.kante = None;
                            self.kandidat.clear()
                        }
                    }
                });
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.b.alt, "A überlagern");
            ui.add(Slider::new(&mut self.b.winkel, 0.0..=90.).text("Neigung °"));
            if ui
                .selectable_label(self.b.schnitt.is_some(), "Z-Schnitt")
                .clicked()
            {
                self.b.schnitt = if self.b.schnitt.is_some() {
                    None
                } else {
                    Some(0.)
                }
            }
            if let Some(z) = &mut self.b.schnitt {
                ui.add(DragValue::new(z).speed(0.1).suffix(" m"));
            }
        });
        let (res, p) =
            ui.allocate_painter(vec2(ui.available_width(), 340.), Sense::click_and_drag());
        let rot = self.b.winkel.to_radians() as f64;
        let origin = b.as_ref().or(a.as_ref()).unwrap().info.verschiebung;
        let project = |v: P| {
            pos2(
                (v[0] + origin[0]) as f32,
                (-rot.cos() * (v[1] + origin[1]) - rot.sin() * (v[2] + origin[2])) as f32,
            )
        };
        let mut bounds = Rect::NOTHING;
        let mut lines = vec![];
        for (i, d) in [a, b].into_iter().enumerate() {
            let Some(d) = d else { continue };
            for (k, o) in &d.obj {
                if i == 0 && b.is_some() && !self.b.alt && self.b.id != *k
                    || self.b.aus.contains(k)
                    || !self.b.ebene.is_empty() && self.b.ebene != o.ebene
                {
                    continue;
                }
                for (j, &(mut x, mut y)) in o.kanten.iter().enumerate() {
                    if let Some(z) = self.b.schnitt {
                        if x[2] > z && y[2] > z {
                            continue;
                        }
                        if (x[2] > z) != (y[2] > z) {
                            let t = (z - x[2]) / (y[2] - x[2]);
                            let cut = std::array::from_fn(|i| x[i] + t * (y[i] - x[i]));
                            if x[2] > z {
                                x = cut
                            } else {
                                y = cut
                            }
                        }
                    }
                    let pts = [project(x), project(y)];
                    for v in pts {
                        bounds.extend_with(v)
                    }
                    lines.push((i, k, j, pts));
                }
            }
        }
        if lines.is_empty() {
            p.text(
                res.rect.center(),
                Align2::CENTER_CENTER,
                "Keine sichtbaren Kanten",
                FontId::default(),
                Color32::GRAY,
            );
            return;
        }
        let scale = ((res.rect.width() - 24.) / bounds.width().max(0.01))
            .min(310. / bounds.height().max(0.01))
            * self.b.zoom;
        if res.dragged() {
            let delta = res.drag_delta() / res.rect.width();
            self.b.mitte[0] += delta.x;
            self.b.mitte[1] += delta.y
        }
        let center = res.rect.center() + vec2(self.b.mitte[0], self.b.mitte[1]) * res.rect.width();
        let mut best = 9.;
        let mut hit = None;
        for (i, k, j, pts) in lines {
            let sel = *k == self.b.id || i == 0 && self.b.paare.get(&self.b.id) == Some(k);
            let pts = pts.map(|x| center + (x - bounds.center()) * scale);
            let color = if i == 0 && b.is_some() {
                Color32::from_rgb(180, 105, 24)
            } else if sel {
                crate::design::TEAL
            } else {
                crate::design::INK
            };
            p.line_segment(pts, Stroke::new(if sel { 3. } else { 1.3_f32 }, color));
            if let Some(x) = res.interact_pointer_pos().filter(|_| res.clicked()) {
                let v = pts[1] - pts[0];
                let t = ((x - pts[0]).dot(v) / v.length_sq().max(0.00001)).clamp(0., 1.);
                let dist = x.distance(pts[0] + v * t);
                if dist <= best {
                    best = dist;
                    hit = Some((i, k.clone(), j))
                }
            }
        }
        if let Some((i, k, j)) = hit {
            self.b.id = k.clone();
            self.kandidat.clear();
            self.b.kante = Some((format!("{i}{k}"), j))
        }
        ui.label("Kante anklicken zum Messen · Ziehen verschiebt den Blick · A in Ocker");
    }

    pub fn details(&mut self, ui: &mut Ui) {
        let alt = self.b.clone();
        ui.heading("Auswahl");
        if self.b.pdf {
            ui.label(format!("PDF · Seite {}", self.b.seite));
            if let Some(b) = self.b.blaetter.get(&self.b.seite) {
                ui.label(format!("Drehung {}°", 90 * b.drehung as i32));
                if let Some(m) = b.wert() {
                    ui.label(format!("{m:.3} m"));
                } else {
                    ui.label("Maß offen");
                }
            }
        } else {
            let id = &self.b.id;
            ui.label(if id.is_empty() {
                "Bauteil im Modell wählen"
            } else {
                id
            });
            if !id.is_empty() && ui.button("Ausblenden").clicked() {
                self.b.aus.insert(id.clone());
            }
            for (i, d) in self.daten[..2].iter().enumerate() {
                if let Some(d) = d {
                    if let Some(o) = d.obj.get(id) {
                        ui.label(format!(
                            "{} · {} · {} · {}",
                            ["A", "B"][i],
                            d.info.revision,
                            o.art,
                            o.name
                        ));
                        if let Some((k, j)) = &self.b.kante {
                            if *k == format!("{i}{id}") {
                                if let Some((a, b)) = o.kanten.get(*j) {
                                    ui.label(format!(
                                        "Kante {:.3} m",
                                        (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
                                    ));
                                    ui.small(format!("{a:?} → {b:?} m"));
                                }
                            }
                        }
                    }
                }
            }
        }
        ui.separator();
        ui.heading("Astra · lokale Regeln");
        if let [Some(a), Some(b), _] = &self.daten {
            let id = &self.b.id;
            if let Some(y) = b.obj.get(id) {
                let same = a.obj.contains_key(id);
                if !same {
                    ui.label("Kennung fehlt in A. Ähnliche Bauteile nur nach manueller Zuordnung vergleichen.");
                    if ui.text_edit_singleline(&mut self.kandidat).changed() {
                        self.vorschlag = None;
                    }
                    let kandidaten = a
                        .obj
                        .iter()
                        .filter(|(k, x)| {
                            x.art == y.art && !b.obj.contains_key(*k) && k.contains(&self.kandidat)
                        })
                        .collect::<Vec<_>>();
                    if kandidaten.len() > 1 {
                        ui.label("Mehrere Kandidaten. Bitte eindeutig auswählen.");
                    }
                    for (k, x) in kandidaten.into_iter().take(6) {
                        if ui.button(format!("{k} · {}", x.name)).clicked() {
                            self.kandidat = k.clone();
                            self.vorschlag = None
                        }
                    }
                }
                let key = if same {
                    id
                } else if !self.kandidat.is_empty() {
                    &self.kandidat
                } else {
                    self.b.paare.get(id).unwrap_or(id)
                };
                if let Some(x) = a.obj.get(key).filter(|x| {
                    x.art == y.art
                        && (same
                            || !b.obj.contains_key(key)
                                && !self.b.paare.iter().any(|(k, v)| k != id && v == key))
                }) {
                    ui.label(format!("A {key} → B {id}"));
                    ui.label(if same {
                        "Identische Kennung und Bauteilart"
                    } else {
                        "Manuell gewählte Zuordnung"
                    });
                    ui.label(vergleich(x, y));
                    if ui.button("Vergleich vorbereiten").clicked() {
                        let mut v = self.b.clone();
                        v.alt = true;
                        v.pdf = false;
                        v.ebene.clear();
                        v.aus.remove(id);
                        v.aus.remove(key);
                        if !same {
                            v.paare.insert(id.clone(), key.clone());
                        }
                        self.vorschlag = Some(v)
                    }
                } else {
                    ui.label("Keine eindeutige Zuordnung derselben Art.");
                }
            } else {
                ui.label("Für den Vergleich ein Bauteil aus B wählen.");
            }
        } else {
            ui.label("Öffne A und B, um Änderungen zu vergleichen.");
        }
        if let Some(v) = &mut self.vorschlag {
            ui.label("Beide Stände im aktuellen Blick zeigen. Die Quellen bleiben unverändert.");
            ui.checkbox(&mut v.alt, "A einblenden");
            ui.add(Slider::new(&mut v.winkel, 0.0..=90.).text("Neigung"));
            if ui.button("Vorschlag übernehmen").clicked() {
                match self.aktuell() {
                    Ok(()) => self.b = self.vorschlag.take().unwrap(),
                    Err(e) => self.info = e,
                }
            }
            if ui.button("Verwerfen").clicked() {
                self.vorschlag = None
            }
        }
        self.notiere(alt);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.zurueck.is_empty(), Button::new("Rückgängig"))
                .clicked()
            {
                self.undo(false)
            }
            if ui
                .add_enabled(!self.vor.is_empty(), Button::new("Wiederholen"))
                .clicked()
            {
                self.undo(true)
            }
        });
        if let Some(q) = &self.b.auftrag {
            ui.label(format!("Auftrag {} · {}", q["operationId"], q["focus"]));
            if ui.button("PLAN-Entwurf lokal ausgeben").clicked() {
                self.sichern(true)
            }
        } else {
            ui.small("Rückgabe nur mit passendem PLAN-Auftrag. Keine automatische Freigabe.");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projektkoordinaten_und_quellbindung() {
        let dir = std::env::temp_dir().join(format!("view-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut v = View::default();
        for (i, (u, x)) in [("$", 3), (".MILLI.", 3000)].into_iter().enumerate() {
            let p = dir.join(format!("{i}.ifc"));
            std::fs::write(&p,format!("ISO-10303-21;FILE_SCHEMA(('IFC4'));DATA;
 #1=IFCPROJECT('0000000000000000000001',$,$,$,$,$,$,$,#2);
 #2=IFCUNITASSIGNMENT((#3));#3=IFCSIUNIT(*,.LENGTHUNIT.,{u},.METRE.);
 #4=IFCCARTESIANPOINT((0.,0.,0.));#5=IFCAXIS2PLACEMENT3D(#4,$,$);
 #6=IFCLOCALPLACEMENT($,#11);#7=IFCBLOCK(#5,{x},{x},{x});
 #8=IFCSHAPEREPRESENTATION($,'Body',$,(#7,#13));
 #9=IFCPRODUCTDEFINITIONSHAPE($,$,(#8));
 #10=IFCWALL('0000000000000000000002',$,'F-21',$,$,#6,#9,$,$);
 #11=IFCAXIS2PLACEMENT3D(#12,$,$);#12=IFCCARTESIANPOINT(({x}00000.,0.,0.));#13=IFCSPHERE(#5,1.);ENDSEC;END-ISO-10303-21;")).unwrap();
            let d = Datei::lesen(p, false).unwrap();
            let (a, b) = d.obj.values().next().unwrap().kanten[0];
            assert_eq!(a[0], 300000.);
            assert_eq!(b[0] - a[0], 3.);
            assert!(d.warn[0].contains("IFCSPHERE"));
            v.setze(i, d)
        }
        v.b.id = "0000000000000000000002".into();
        v.b.schnitt = Some(1.25);
        let file = dir.join("blick.json");
        v.export(&file, false).unwrap();
        v.b.schnitt = None;
        v.gesichert = v.b.clone();
        v.json(3, &file).unwrap();
        assert_eq!(v.b.schnitt, Some(1.25));
        std::fs::write(dir.join("1.ifc"), "ersetzt").unwrap();
        assert!(v.json(3, &file).is_err());
        for f in ["0.ifc", "1.ifc", "blick.json"] {
            std::fs::remove_file(dir.join(f)).unwrap()
        }
        std::fs::remove_dir(dir).unwrap()
    }
    #[test]
    fn kalibrierung_und_vergleich() {
        let beispiel: Value =
            serde_json::from_str(include_str!("../beispiele/uebergabe.json")).unwrap();
        let q = &beispiel["request"];
        let mut d = Datei::default();
        d.info.format = "kplan".into();
        d.info.projekt = "lindenhof".into();
        d.info.modell = "schule".into();
        d.info.revision_id = "P27".into();
        d.info.snapshot = q["snapshotHash"].as_str().unwrap().into();
        for id in ["F-21", "A-03"] {
            d.obj.insert(id.into(), Objekt::default());
        }
        pruefen(q, &d).unwrap();
        d.info.revision_id = "P28".into();
        assert!(pruefen(q, &d).is_err());
        let mut b = Blatt {
            messung: Some([[0., 0.], [0.25, 0.]]),
            ..Default::default()
        };
        assert_eq!(b.wert(), None);
        b.referenz = Some([[0., 0.], [0.5, 0.]]);
        b.meter = 4.;
        b.drehung = 1;
        assert_eq!(b.wert(), Some(2.));
        let o = |w| Objekt {
            breite: Some(w),
            hoehe: Some(2.),
            bruestung: Some(0.8),
            ..Default::default()
        };
        assert!(vergleich(&o(1.2), &o(1.5)).contains("+0.60 m²"));
    }
    #[test]
    fn pdf_oeffnen() {
        if std::process::Command::new("pdfinfo")
            .arg("-v")
            .output()
            .is_err()
        {
            return;
        }
        let p = std::env::temp_dir().join(format!("view-{}.pdf", std::process::id()));
        let mut s = "%PDF-1.4\n".to_string();
        let mut x = "xref\n0 4\n0000000000 65535 f \n".to_string();
        for (i, body) in [
            "/Type /Catalog /Pages 2 0 R",
            "/Type /Pages /Kids [3 0 R] /Count 1",
            "/Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << >>",
        ]
        .iter()
        .enumerate()
        {
            x += &format!("{:010} 00000 n \n", s.len());
            s += &format!("{} 0 obj\n<< {body} >>\nendobj\n", i + 1)
        }
        let start = s.len();
        s += &format!("{x}trailer\n<< /Root 1 0 R /Size 4 >>\nstartxref\n{start}\n%%EOF\n");
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&p)
            .and_then(|mut f| std::io::Write::write_all(&mut f, s.as_bytes()))
            .unwrap();
        assert_eq!(Datei::lesen(p.clone(), true).unwrap().info.seiten, 1);
        assert_eq!(seite(&p, 1, 1).unwrap().size, [900, 1800]);
        std::fs::remove_file(p).unwrap()
    }
}
