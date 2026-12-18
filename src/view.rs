mod arbeit;
pub(crate) mod astra;
mod cde;
mod szene;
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
    #[serde(default)]
    azimut: f32,
    #[serde(default)]
    free: crate::schnitt::Free,
    #[serde(default)]
    x: Option<f64>,
    #[serde(default)]
    y: Option<f64>,
    #[serde(default)]
    draht: bool,
    #[serde(default)]
    isoliert: bool,
    #[serde(default)]
    edits: BTreeMap<String, Value>,
    #[serde(default)]
    korrekturen: BTreeMap<String, [Option<f64>; 3]>,
    #[serde(default)]
    belege: Vec<(String, usize)>,
    #[serde(default)]
    notiz: String,
    #[serde(default)]
    register: bool,
    #[serde(default)]
    archiv: Vec<serde_json::Value>,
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
        if k.starts_with("lokal:") || !ids.insert(k) || !d.obj.contains_key(k) {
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
    if a.art == b.art && matches!(a.art.as_str(), "Dachplatte" | "Tragplatte" | "Bodenaufbau") {
        return format!("{} · Dicke {}", a.art, pair(a.hoehe, b.hoehe));
    }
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
    Cde(cde::Antwort),
    Kontrolle(R<[String; 3]>),
    Quelle(usize, Datei),
    Bild(usize, u8, ColorImage),
}
#[derive(Default)]
pub struct View {
    cde: cde::Cde,
    queue: std::collections::VecDeque<(usize, PathBuf)>,
    erwartet: Option<[Option<Quelle>; 3]>,
    szene: szene::Szene,
    applied: BTreeMap<String, Value>,
    editor: BTreeMap<String, arbeit::Draft>,
    ki: astra::Astra,
    neuer_name: String,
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
fn egui_ablage(ui: &mut Ui, leer: bool, inhalt: impl FnOnce(&mut Ui)) {
    if leer {
        inhalt(ui)
    } else {
        CollapsingHeader::new("Dateien öffnen, verknüpfen und sichern")
            .id_salt("dateien")
            .show(ui, inhalt);
    }
}
impl View {
    pub fn start(&mut self, files: Vec<(usize, PathBuf)>) {
        self.queue = files.into()
    }
    pub fn suche(&self, q: &str) -> Vec<(usize, String)> {
        if self.cde.gesperrt {
            return vec![];
        }
        self.daten[..2]
            .iter()
            .flatten()
            .flat_map(|d| d.obj.iter())
            .enumerate()
            .filter_map(|(i, (k, o))| {
                let label = format!("{} · {} · {} · {}", o.art, o.name, o.ebene, k);
                label.to_lowercase().contains(q).then_some((i, label))
            })
            .take(10)
            .collect()
    }
    pub fn waehlen(&mut self, n: usize) {
        if let Some((id, _)) = self.daten[..2]
            .iter()
            .flatten()
            .flat_map(|d| d.obj.iter())
            .nth(n)
        {
            let alt = self.b.clone();
            self.b.id = id.clone();
            self.b.pdf = false;
            self.b.kante = None;
            self.b.ebene.clear();
            self.b.aus.remove(id);
            self.kandidat.clear();
            self.editor.clear();
            self.filter.clear();
            self.notiere(alt)
        }
    }
    pub fn belegt(&self) -> bool {
        self.daten.iter().any(Option::is_some)
    }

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
    pub fn quellen_info(&mut self) {
        self.info = self
            .daten
            .iter()
            .flatten()
            .map(|d| format!("{} · {} · {}", d.info.revision, d.info.einheit, d.info.hash))
            .collect::<Vec<_>>()
            .join("\n")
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
        self.editor.clear();
        self.fehlerbild = false;
        self.info.clear()
    }
    fn neu(&mut self, b: Blick) {
        self.szene = Default::default();
        self.ki.abbruch();
        self.filter.clear();
        self.b = b;
        self.gesichert = self.b.clone();
        self.zurueck.clear();
        self.vor.clear();
        self.reset();
        self.bild = None;
    }
    fn setze(&mut self, i: usize, d: Datei) {
        self.cde.aktualisieren();
        if self.daten[i].is_none() && self.belegt() {
            let dirty = self.offen();
            let old = self.gesichert.clone();

            self.daten[i] = Some(d);
            let mut b = self.b.clone();
            b.pdf = i == 2;
            if i == 2 {
                b.seite = 1;
                b.blaetter.insert(1, Blatt::default());
            }
            if i < 2 && self.daten[1 - i].is_none() {
                b.azimut = 330.;
                b.winkel = 55.;
            }
            if i == 1 {
                b.auftrag = None;
                b.register = false
            }
            self.neu(b);
            if dirty {
                self.gesichert = old;
                if i == 1 {
                    self.gesichert.auftrag = None;
                    self.gesichert.register = false
                }
            }
            return;
        }

        let spatial = d.obj.values().any(|o| !o.flaechen.is_empty());
        self.daten[i] = Some(d);
        let mut initial = Blick {
            zoom: 1.,
            seite: 1,
            pdf: i == 2,
            winkel: if spatial { 55. } else { 0. },
            azimut: if spatial { 330. } else { 0. },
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
        if self.cde.gesperrt {
            self.info = "CDE-Zugang prüfen oder abmelden.".into();
            return;
        }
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
        self.rechte()?;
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
            if v.get("empfaenger").is_some() {
                return Err(
                    "Adressierte Verweise über CDE → Verweis mit eigenem Zugang öffnen laden."
                        .into(),
                );
            }
            let mut pkt: Paket = serde_json::from_value(
                v.get("result")
                    .and_then(|r| r.get("payload"))
                    .cloned()
                    .unwrap_or(v),
            )
            .map_err(|e| e.to_string())?;
            if pkt.schema != "kionov.view/1" {
                return Err("Unbekanntes Ansichtspaket".into());
            }
            for (slot, file) in pkt.quellen.iter_mut().zip(self.daten.iter()) {
                if let (Some(q), Some(d)) = (slot, file) {
                    if q.hash == d.info.hash && q.format != "kplan" && q.cde.is_none() {
                        q.revision = d.info.revision.clone()
                    }
                }
            }
            if self.daten.iter().all(Option::is_none) || pkt.quellen != self.quellen() {
                self.erwartet = Some(pkt.quellen);
                return Err("Bitte dieselben Quellen in A, B und PDF zuordnen. Dateiprüfwerte und Revisionen müssen übereinstimmen.".into());
            }
            self.erwartet = None;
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
            self.validiere(&b)?;
            let mut b = b;
            if b.auftrag.is_some() && self.live(&b).is_err() {
                b.auftrag = None;
                b.register = false;
                self.neu(b);
                self.info =
                    "Auftrag nicht mehr gültig. Ansicht lokal ohne Rückgaberecht geöffnet.".into()
            } else {
                self.neu(b)
            }
        } else {
            let d = self.modell().ok_or("Bitte PLAN-Stand öffnen")?;
            let register = Self::request(d).is_ok_and(|q| q == v);
            if !register {
                pruefen(&v, d)?
            }
            if self
                .b
                .auftrag
                .as_ref()
                .is_some_and(|q| q["operationId"] == v["operationId"])
            {
                return Err("Auftrag bereits geladen".into());
            }
            let alt = self.b.clone();
            self.b.id = v["focus"][0].as_str().unwrap_or_default().into();
            self.b.kante = None;
            self.b.register = register;
            self.b.auftrag = Some(v);
            self.b.aus.remove(&self.b.id);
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
        self.validiere(&self.b)?;
        let pkt = json!(Paket {
            schema: "kionov.view/1".into(),
            quellen: self.quellen(),
            blick: self.b.clone()
        });
        if rueckgabe {
            let q = self.b.auftrag.as_ref().ok_or("PLAN-Auftrag fehlt")?;
            let live = self.live(&self.b)?;
            let focus = q["focus"].as_array().ok_or("Fokus fehlt")?;
            if !self.b.edits.is_empty()
                || self.b.archiv.iter().any(|entry| {
                    entry["blick"]["edits"]
                        .as_object()
                        .is_some_and(|m| !m.is_empty())
                })
            {
                return Err("Lokale Geometrievarianten vor PLAN-Rückgabe zurücksetzen.".into());
            }
            if self.b.id.starts_with("lokal:")
                || !live.obj.contains_key(&self.b.id)
                || !focus.is_empty() && !focus.iter().any(|x| x == &self.b.id)
            {
                return Err("Gültiges Objekt aus dem Auftrag auswählen.".into());
            }
            let mut payload = pkt;
            payload["evidence"] = self.belege();
            let result = crate::planauftrag::rueckgabe(q, &live.info.intern, payload)?;
            self.aktuell()?;
            schreiben(p, &result)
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
            Ok(Import::Cde(a)) => self.antwort(a),
            Ok(Import::Kontrolle(Ok(status))) => self.antwort(cde::Antwort::Status(status)),
            Ok(Import::Kontrolle(Err(e))) => {
                self.info = e;
                self.cde.gesperrt = true;
                self.bild = None;
                self.szene = Default::default()
            }
            Ok(Import::Quelle(i, d)) => {
                if !self.passt(&d, i) {
                    self.info =
                        "Dienst, CDE-Projekt, PLAN-Projekt oder Zweck passen nicht zusammen."
                            .into();
                    return;
                }
                if i < 2
                    && self.daten[1 - i].as_ref().is_some_and(|a| {
                        a.info.format != d.info.format
                            || a.info.projekt.is_empty()
                            || a.info.projekt != d.info.projekt
                            || a.info.modell != d.info.modell
                    })
                {
                    self.queue.clear();
                    self.info = "Format, Projekt oder Modell passen nicht zusammen.".into()
                } else if self.offen() && self.daten[i].is_some() {
                    self.wechsel = Some((i, d))
                } else {
                    self.setze(i, d)
                }
            }
            Err(e) => {
                self.queue.clear();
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
        self.sync_forms();
        if self.laden.is_none() && self.wechsel.is_none() {
            if let Some((slot, p)) = self.queue.pop_front() {
                self.laden(ui.ctx(), slot, p);
                ui.ctx().request_repaint()
            }
        }
        if let Some(want) = &self.erwartet {
            ui.label("Quellen zuordnen und Ansicht erneut laden");
            for (i, q) in want.iter().enumerate() {
                if let Some(q) = q {
                    ui.label(format!(
                        "{} · {} · {} · {}",
                        ["A", "B", "PDF"][i],
                        q.revision,
                        q.hash,
                        if self.daten[i]
                            .as_ref()
                            .is_some_and(|d| d.info.hash == q.hash)
                        {
                            "passt"
                        } else {
                            "fehlt"
                        }
                    ));
                }
            }
            if ui.button("Zuordnung abbrechen").clicked() {
                self.erwartet = None
            }
        }
        ui.heading("Modelle und Pläne");
        self.cde_ui(ui);
        if self.cde.gesperrt {
            ui.label(&self.info);
            if self.laden.is_some() {
                ui.spinner();
            }
            return;
        }
        let leer = !self.belegt();
        egui_ablage(ui, leer, |ui| {
            if self.modell().is_some_and(|d| d.info.format == "kplan")
                && ui.button("Aktiven Auftrag aus PLAN verknüpfen").clicked()
            {
                if let Err(e) = self.verknuepfen() {
                    self.info = e
                }
            }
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
        });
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
                if !self.cde.prueft() && ui.button("Import abbrechen").clicked() {
                    self.laden = None;
                    self.queue.clear();
                    self.fehlerbild = true
                }
            });
        }
        if !self.info.is_empty() {
            ui.colored_label(crate::design::WARNUNG, &self.info);
        }
        let hinweise = self
            .daten
            .iter()
            .flatten()
            .map(|d| d.warn.len())
            .sum::<usize>();
        if hinweise > 0 {
            ui.colored_label(
                crate::design::WARNUNG,
                format!("{hinweise} Importhinweise unter Quellen prüfen."),
            );
        }
        if let [Some(a), Some(b), _] = &self.daten {
            if a.info.karte != b.info.karte
                || a.info.ursprung != b.info.ursprung
                || a.info.nord != b.info.nord
            {
                ui.colored_label(crate::design::WARNUNG,"Bezugssystem geändert. Die Überlagerung zeigt lokale Projektkoordinaten ohne Kartenregistrierung.");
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
                self.b.isoliert = false;
                self.b.mitte = [0.; 2]
            }
        });
        if self.b.pdf {
            self.pdf(ui)
        } else if self.modell().is_some() {
            self.modell_ui(ui)
        }
        self.archiv(ui);
        ui.separator();
        ui.strong("Quellen");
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
                            if !d.info.revision_id.is_empty() {
                                ui.label(format!("Revision {}", d.info.revision_id));
                            }
                            if let Some(v) = &d.info.cde {
                                ui.label(format!(
                                    "{} · Projekt {} · Blatt {} · Revision {} · {}",
                                    v.dienst, v.projekt, v.plan, v.revision, v.link
                                ));
                                ui.label(format!(
                                    "PLAN {} · {} · {}",
                                    v.quelle.projekt_id, v.quelle.revision, v.quelle.digest
                                ));
                            }
                            if let Some(pt) = d.punkte.get(self.filter.trim()) {
                                if let Some([e, n, h, x, y, s]) = d.info.karte {
                                    ui.label(format!(
                                        "Kartenkoordinaten {:.3}, {:.3}, {:.3}",
                                        e + s * (x * pt[0] - y * pt[1]),
                                        n + s * (y * pt[0] + x * pt[1]),
                                        h + s * pt[2]
                                    ));
                                }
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

        self.notiere(alt)
    }
    fn pdf(&mut self, ui: &mut Ui) {
        let Some(d) = &self.daten[2] else { return };
        let old = self.b.seite;
        if ui.button("Messpunkte zurücksetzen").clicked() {
            if let Some(blatt) = self.b.blaetter.get_mut(&old) {
                blatt.messung = None
            }
            self.punkt = None
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Seite von {}", d.info.seiten));
            ui.add(DragValue::new(&mut self.b.seite).range(1..=d.info.seiten));
            if old != self.b.seite {
                self.punkt = None;
                self.fehlerbild = false
            }
            let b = self.b.blaetter.entry(self.b.seite).or_default();
            if b.referenz.is_none() || b.meter <= 0. {
                ui.label("Nicht kalibriert");
            }
            if ui.button("Referenz löschen").clicked() {
                b.referenz = None;
                b.meter = 0.;
                self.punkt = None
            }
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
        if self.szene.zeichnen(ui, &mut self.b, &self.daten) {
            self.kandidat.clear()
        }
        ui.small("Links ziehen zum Verschieben, rechts zum Drehen. Kante wählen für die volle Länge. A erscheint in Ocker.");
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
                    let l = format!(
                        "{status} · {} · {} · {} · {k} {}",
                        o.ebene,
                        o.art,
                        o.name,
                        o.eigenschaften
                            .get("KIONOV-ID")
                            .map(String::as_str)
                            .unwrap_or("")
                    );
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
            ui.add(Slider::new(&mut self.b.winkel, 0.0..=180.).text("Neigung °"));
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
                ui.add(
                    DragValue::new(z)
                        .range(-999_999_999.0..=999_999_999.0)
                        .speed(0.01)
                        .max_decimals(6)
                        .suffix(" m"),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(Slider::new(&mut self.b.azimut, 0.0..=360.).text("Drehung °"));
            ui.checkbox(&mut self.b.draht, "Drahtmodell");
            ui.checkbox(&mut self.b.isoliert, "Nur Auswahl");
            for (label, v) in [("X-Schnitt", &mut self.b.x), ("Y-Schnitt", &mut self.b.y)] {
                if ui.selectable_label(v.is_some(), label).clicked() {
                    *v = if v.is_some() { None } else { Some(0.) }
                }
                if let Some(val) = v {
                    ui.add(
                        DragValue::new(val)
                            .range(-999_999_999.0..=999_999_999.0)
                            .speed(0.01)
                            .max_decimals(6)
                            .suffix(" m"),
                    );
                }
            }
            if ui.button("3D").clicked() {
                self.b.winkel = 58.;
                self.b.azimut = 325.;
            }
            if ui.button("Grundriss").clicked() {
                self.b.winkel = 0.;
                self.b.azimut = 0.;
            }
            if ui.button("Schnitte aus").clicked() {
                self.b.free = None;
                self.b.schnitt = None;
                self.b.x = None;
                self.b.y = None
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.b.free.is_some(), "Freier Schnitt")
                .clicked()
            {
                self.b.free = if self.b.free.is_some() {
                    None
                } else {
                    Some([0., 0., 1., 0.])
                }
            }
            if let Some(q) = &mut self.b.free {
                for (i, label) in ["Nx", "Ny", "Nz", "Abstand m"].iter().enumerate() {
                    ui.label(*label);
                    ui.add(
                        DragValue::new(&mut q[i])
                            .range(-999_999_999.0..=999_999_999.0)
                            .speed(0.01)
                            .max_decimals(8),
                    );
                }
                if ui.button("Seite wechseln").clicked() {
                    *q = q.map(|x| -x)
                }
                if crate::schnitt::cuts([None; 3], Some(*q)).is_none() {
                    ui.colored_label(
                        crate::design::WARNUNG,
                        "Normalenvektor fehlt. Schnitt und Speichern gesperrt.",
                    );
                } else {
                    ui.small(
                        "Normale wird normiert. Abstand vom Projektnull entlang der Normalen.",
                    );
                }
            }
        });
    }
    pub fn details(&mut self, ui: &mut Ui) {
        if self.cde.gesperrt {
            ui.label("CDE-Zugang gesperrt");
            return;
        }
        let alt = self.b.clone();
        ui.heading("Auswahl");
        self.angaben(ui);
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
        self.szene.report(ui, &self.b, &self.daten);
        self.astra(ui);
        ui.heading("Vergleich · lokale Regeln");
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
                    ui.label(vergleich(&self.werte(0, key, x), &self.werte(1, id, y)));
                    if !x.gleiche_geometrie(y) {
                        ui.label("Geometrie oder Lage geändert");
                    }
                    if x.ebene != y.ebene {
                        ui.label(format!("Geschoss {} → {}", x.ebene, y.ebene));
                    }
                    for key in x
                        .eigenschaften
                        .keys()
                        .chain(y.eigenschaften.keys())
                        .collect::<BTreeSet<_>>()
                    {
                        if x.eigenschaften.get(key) != y.eigenschaften.get(key) {
                            ui.label(format!(
                                "{} · {} → {}",
                                key,
                                x.eigenschaften.get(key).map_or("offen", String::as_str),
                                y.eigenschaften.get(key).map_or("offen", String::as_str)
                            ));
                        }
                    }
                    if ui.button("Vergleich vorbereiten").clicked() {
                        self.ki.text.clear();
                        let mut v = self.b.clone();
                        v.alt = true;
                        v.pdf = false;
                        v.ebene.clear();
                        v.isoliert = true;
                        v.mitte = [0.; 2];
                        v.zoom = 1.;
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
            ui.label("Vorschau · Änderungen bleiben lokal");
            if !v.id.is_empty() && !v.pdf {
                let mut visible = !v.aus.contains(&v.id);
                if ui
                    .checkbox(&mut visible, "Gewähltes Objekt sichtbar")
                    .changed()
                {
                    if visible {
                        v.aus.remove(&v.id);
                    } else {
                        v.aus.insert(v.id.clone());
                        v.isoliert = false
                    }
                }
            }
            if v.pdf {
                ui.label(format!("PDF-Seite {}", v.seite));
            }
            if let Some(z) = &mut v.schnitt {
                ui.add(DragValue::new(z).speed(0.05).suffix(" m"));
            }
            ui.add(Slider::new(&mut v.azimut, 0.0..=360.).text("Drehung"));
            ui.checkbox(&mut v.alt, "A einblenden");
            ui.add(Slider::new(&mut v.winkel, 0.0..=90.).text("Neigung"));
            ui.checkbox(&mut v.isoliert, "Auf Auswahl begrenzen");
            ui.add(Slider::new(&mut v.zoom, 0.1..=30.).text("Zoom"));
            ui.label(format!(
                "{} · Drehung {:.1}° · Z-Schnitt {:?}",
                v.id, v.azimut, v.schnitt
            ));
            if ui.button("Vorschlag übernehmen").clicked() {
                match self
                    .aktuell()
                    .and_then(|_| self.validiere(self.vorschlag.as_ref().unwrap()))
                {
                    Ok(()) => {
                        self.b = self.vorschlag.take().unwrap();
                        self.ki.text.clear();
                    }
                    Err(e) => self.info = e,
                }
            }
            if ui.button("Verwerfen").clicked() {
                self.ki.text.clear();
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
            if ui.button("Auftrag lösen").clicked() {
                let prev = self.b.clone();
                self.b.auftrag = None;
                self.b.register = false;
                self.notiere(prev)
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
            assert_eq!(d.obj.values().next().unwrap().flaechen.len(), 12);
            assert_eq!(b[0] - a[0], 3.);
            assert!(d.warn[0].contains("IFCSPHERE"));
            v.setze(i, d)
        }
        v.b.id = "0000000000000000000002".into();
        v.b.schnitt = Some(1.25);
        let ctx = Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                v.modell_ui(ui);
            });
        });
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
    fn gerades_profil_als_variante_und_zurueck() {
        let mut d = Datei::default();
        let geometry = vec![([0., 0., 0.], [3., 0., 0.])];
        let spec = json!({"wall":{"a":{"x":0,"y":0},"b":{"x":3,"y":0},"height":2.5,"thick":0.2},"base":0,"token":"item/1","source":{"key":"item/1","lean":0,"bow":0}});
        d.obj.insert(
            "item/1".into(),
            Objekt {
                bim: Some(spec.clone()),
                kanten: geometry.clone(),
                ..Default::default()
            },
        );
        let mut view = View::default();
        view.setze(0, d);
        let old = view.b.clone();
        let result = bim::form::Form::new(
            &spec,
            spec["source"].clone(),
            &BTreeMap::from([("/bow".into(), "0,2".into())]),
            "",
        );
        assert!(result.error.is_empty(), "{}", result.error);
        view.b.edits.insert("0item/1".into(), result.value);
        view.notiere(old);
        view.sync_forms();
        assert!(!view.daten[0].as_ref().unwrap().obj["item/1"]
            .flaechen
            .is_empty());
        view.undo(false);
        view.sync_forms();
        assert_eq!(
            view.daten[0].as_ref().unwrap().obj["item/1"].kanten,
            geometry
        );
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

pub fn check(files: Vec<(usize, PathBuf)>) -> R<()> {
    let mut v = View::default();
    for (i, p) in files {
        if i < 3 {
            let d = Datei::lesen(p, i == 2)?;
            if i == 1
                && v.daten[0].as_ref().is_some_and(|a| {
                    a.info.projekt != d.info.projekt
                        || a.info.format != d.info.format
                        || a.info.modell != d.info.modell
                        || a.info.projekt.is_empty()
                })
            {
                return Err("Fremder Vergleichsstand".into());
            }
            v.setze(i, d)
        } else {
            v.json(i, &p)?
        }
    }
    v.validiere(&v.b)?;
    v.sync_forms();
    println!(
        "{}",
        json!({"module":"view","sources":v.quellen(),"objects":v.daten.iter().flatten().map(|d|d.obj.len()).collect::<Vec<_>>(),"warnings":v.daten.iter().flatten().flat_map(|d|&d.warn).collect::<Vec<_>>(),"evidence":v.belege()})
    );
    Ok(())
}

#[cfg(test)]
pub(crate) fn test_register(p: &Path, root: &Path, bezug: &crate::plan::Bezug) {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "view::register_und_widerruf"])
        .env("KIONOV_VIEW_TEST_ROOT", root)
        .env(
            if cfg!(windows) {
                "LOCALAPPDATA"
            } else {
                "HOME"
            },
            root,
        )
        .env("KIONOV_VIEW_TEST_FILE", p)
        .env("KIONOV_VIEW_TEST_DIGEST", &bezug.digest)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
#[test]
fn register_und_widerruf() {
    let Some(root) = std::env::var_os("KIONOV_VIEW_TEST_ROOT").map(PathBuf::from) else {
        return;
    };
    assert!(root.starts_with(std::env::temp_dir()));
    let dbpath = crate::planauftrag::register().unwrap();
    assert!(dbpath.starts_with(&root) && !dbpath.exists());
    std::fs::create_dir_all(dbpath.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&dbpath).unwrap();
    db.execute_batch("CREATE TABLE grants(app,project,revision,digest,model,op,focus,state)")
        .unwrap();
    db.execute("INSERT INTO grants VALUES('view','LOCAL-1','D · Stand 1',?1,'Modell','auftrag-1',?2,'active')",[std::env::var("KIONOV_VIEW_TEST_DIGEST").unwrap(),json!(["item/1"]).to_string()]).unwrap();
    let mut v = View::default();
    v.setze(
        0,
        Datei::lesen(
            std::env::var_os("KIONOV_VIEW_TEST_FILE").unwrap().into(),
            false,
        )
        .unwrap(),
    );
    v.verknuepfen().unwrap();
    assert_eq!(v.b.id, "item/1");
    let p = root.join("result.json");
    v.export(&p, true).unwrap();
    let res: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(res["result"]["type"], "viewpoint.created");
    assert_eq!(res["result"]["automaticApproval"], false);
    std::fs::remove_file(&p).unwrap();
    db.execute_batch("UPDATE grants SET state='revoked'")
        .unwrap();
    assert!(v.export(&p, true).is_err());
    assert!(!p.exists());
    drop(db);
    std::fs::remove_file(&dbpath).unwrap();
    std::fs::remove_dir(dbpath.parent().unwrap()).unwrap();
    std::fs::remove_dir(root.join(".kionov")).unwrap();
}
