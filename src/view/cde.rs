//! Read-only client for the personal bearer-key interface of KIONOV.cde.
use super::*;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone)]
struct Zugang {
    url: String,
    key: String,
}
impl Default for Zugang {
    fn default() -> Self {
        Self {
            url: "http://127.0.0.1:8971".into(),
            key: String::new(),
        }
    }
}
#[derive(Default)]
pub(super) struct Cde {
    zugang: Zugang,
    projekte: Vec<(usize, String)>,
    projekt: usize,
    zweck: usize,
    wahl: Vec<Eintrag>,
    empfang: String,
    pub(super) gesperrt: bool,
    prueft: bool,
    letzte: Option<Instant>,
    status: [String; 3],
    wer: String,
}
#[derive(Deserialize)]
struct Register {
    id: usize,
    wer: String,
    blaetter: Vec<Blatt>,
}
#[derive(Deserialize)]
struct Blatt {
    id: usize,
    nr: String,
    gilt: Option<usize>,
    rev: Vec<Revision>,
}
#[derive(Deserialize)]
struct Revision {
    id: usize,
    label: String,
    hash: String,
    datei: String,
    link: String,
    quelle: Option<crate::plan::Bezug>,
    #[serde(default)]
    entscheidungen: Vec<Value>,
}
#[derive(Clone)]
pub(super) struct Eintrag {
    v: Verweis,
    aktuell: bool,
}
pub(super) enum Antwort {
    Projekte(Vec<(usize, String)>),
    Register(String, Vec<Eintrag>),
    Status([String; 3]),
    Paket(Box<View>, String),
    Gesichert,
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn original(v: &Verweis) -> Value {
    json!({"datei":v.datei,"hash":v.hash,"revision":v.revision,"plan":v.plan,"quelle":v.quelle})
}
impl Zugang {
    fn api(&self, op: &str, id: usize, z: usize, j: usize) -> R<Value> {
        let host = self
            .url
            .strip_prefix("https://")
            .or_else(|| {
                self.url
                    .strip_prefix("http://")
                    .filter(|h| h.split(':').next() == Some("127.0.0.1"))
            })
            .ok_or("HTTPS-Adresse oder lokales http://127.0.0.1:Port eingeben.")?;
        if host.is_empty()
            || !host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-:".contains(&c))
            || self.key.len() < 32
            || !self
                .key
                .bytes()
                .all(|c| c.is_ascii_graphic() && !matches!(c, b'"' | b'\\'))
        {
            return Err("Dienstadresse oder persönlicher Schlüssel ungültig.".into());
        }
        let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let body = json!({"op":op,"id":id,"z":z,"j":j});
        let mut child = cmd
            .args([
                "-q",
                "--silent",
                "--fail",
                "--noproxy",
                "*",
                "--connect-timeout",
                "5",
                "--max-time",
                "60",
                "--max-filesize",
                "72000000",
                "--header",
                "@-",
                "--header",
                "Content-Type: application/json",
                "--data-binary",
                &body.to_string(),
                &format!("{}/api", self.url),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Für den CDE-Zugang wird curl benötigt.")?;
        writeln!(
            child.stdin.take().ok_or("CDE-Eingabe fehlt")?,
            "Authorization: Bearer {}",
            self.key
        )
        .map_err(err)?;
        let out = child.wait_with_output().map_err(err)?;
        if !out.status.success() {
            return Err("CDE nicht erreichbar oder Zugriff verweigert. Dienst, Schlüssel und Rechte prüfen.".into());
        }
        serde_json::from_slice(&out.stdout).map_err(|_| "Ungültige CDE-Antwort.".into())
    }
    fn liste(&self) -> R<Vec<(usize, String)>> {
        serde_json::from_value(self.api("liste", 0, 0, 0)?["projekte"].take()).map_err(err)
    }
    fn register(&self, id: usize, z: usize) -> R<(String, Vec<Eintrag>)> {
        let r: Register = serde_json::from_value(self.api("sicht", id, z, 0)?).map_err(err)?;
        if r.id != id || z > 1 {
            return Err("Falsches Projekt oder Zweck.".into());
        }
        let mut result = vec![];
        for b in r.blaetter {
            for rev in b.rev {
                let aktuell = b.gilt == Some(rev.id);
                let alt = rev.entscheidungen.last().is_some_and(|x| {
                    x["aktion"] == "Freigeben" && x["zweck"] == z && x["rev"] == rev.id
                });
                if !aktuell && !alt {
                    continue;
                }
                let Some(quelle) = rev.quelle else { continue };
                if quelle.beispiel
                    || quelle.projekt_id.trim().is_empty()
                    || quelle.revision.trim().is_empty()
                    || quelle.digest.len() != 64
                    || !quelle.digest.bytes().all(|x| x.is_ascii_hexdigit())
                {
                    continue;
                }
                result.push(Eintrag {
                    aktuell,
                    v: Verweis {
                        dienst: self.url.clone(),
                        projekt: id,
                        zweck: z,
                        blatt: b.id,
                        j: rev.id,
                        plan: b.nr.clone(),
                        datei: rev.datei,
                        revision: rev.label,
                        hash: rev.hash,
                        quelle,
                        link: rev.link,
                    },
                })
            }
        }
        Ok((r.wer, result))
    }
    fn pruefe(&self, v: &Verweis, i: usize) -> R<bool> {
        if v.dienst != self.url {
            return Err("Verweis gehört zu einem anderen Dienst. Adresse manuell prüfen.".into());
        }
        let (_, rows) = self.register(v.projekt, v.zweck)?;
        let row = rows.iter().find(|r| r.v == *v).ok_or_else(|| {
            format!(
                "{} · {} nicht mehr zugänglich, zurückgezogen oder geändert.",
                v.plan, v.revision
            )
        })?;
        if !row.aktuell && i != 0 {
            return Err(format!(
                "{} · {} ist veraltet. Aktuellen Stand neu öffnen.",
                v.plan, v.revision
            ));
        }
        Ok(row.aktuell)
    }
    fn hole(&self, v: &Verweis, i: usize) -> R<Datei> {
        self.pruefe(v, i)?;
        let mut reply = self.api("datei", v.projekt, v.zweck, v.j)?;
        let raw = reply
            .as_object_mut()
            .and_then(|o| o.remove("bytes"))
            .ok_or("Original fehlt")?;
        if reply != original(v) {
            return Err("Original und VIEW-Beleg stimmen nicht überein.".into());
        }
        let hex = raw.as_str().ok_or("Ungültiges Original")?;
        if hex.len() > 64 << 20 || hex.len() % 2 != 0 || !hex.is_ascii() {
            return Err("Ungültige Originalgröße".into());
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|p| u8::from_str_radix(&hex[p..p + 2], 16).map_err(err))
            .collect::<R<Vec<_>>>()?;
        use sha2::{Digest, Sha256};
        if format!("sha256:{:x}", Sha256::digest(&bytes)) != v.hash {
            return Err("Prüfsumme des CDE-Originals stimmt nicht.".into());
        }
        let ext = Path::new(&v.datei)
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if !matches!((i, ext.as_str()), (0 | 1, "ifc" | "kplan") | (2, "pdf")) {
            return Err("Modell als IFC oder KPLAN, Plan als PDF wählen.".into());
        }
        use std::hash::BuildHasher;
        let rand = std::collections::hash_map::RandomState::new().hash_one(v.j);
        let p = std::env::temp_dir().join(format!("view-{rand:016x}.{ext}"));
        let mut mode = std::fs::OpenOptions::new();
        mode.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            mode.mode(0o600);
        }
        let mut f = mode.open(&p).map_err(err)?;
        let tmp = Temp(p.clone());
        let result = f.write_all(&bytes);
        drop(f);
        result.map_err(err)?;
        let mut d = Datei::lesen(p, i == 2)?;
        d.temp = Some(tmp);
        if d.info.hash != v.hash {
            return Err("CDE-Datei während des Lesens geändert".into());
        }
        if ext == "kplan" {
            if d.info.projekt != v.quelle.projekt_id
                || d.info.revision != v.quelle.revision
                || d.info.intern != v.quelle.digest
            {
                return Err("KPLAN passt nicht zum CDE-Quellstand.".into());
            }
        } else {
            d.info.revision = format!("{} · {}", v.plan, v.revision)
        }
        d.info.cde = Some(v.clone());
        self.pruefe(v, i)?;
        Ok(d)
    }
    fn status(&self, refs: &[Option<Quelle>; 3]) -> R<[String; 3]> {
        let mut status: [String; 3] = Default::default();
        let mut context = None;
        for (i, q) in refs.iter().enumerate() {
            if let Some(v) = q.as_ref().and_then(|q| q.cde.as_ref()) {
                let key = (&v.dienst, v.projekt, v.zweck, &v.quelle.projekt_id);
                if context.replace(key).is_some_and(|old| old != key) {
                    return Err("CDE-Projekt, PLAN-Projekt oder Zweck weicht ab.".into());
                }
                let aktuell = self.pruefe(v, i)?;
                status[i] = format!(
                    "{} · {} {} · {} · {}",
                    ["A", "B", "PDF"][i],
                    v.plan,
                    v.revision,
                    ["Ausführung", "Fachprüfung"][v.zweck],
                    if aktuell {
                        "freigegeben"
                    } else {
                        "veraltet · nur zum Vergleich"
                    }
                );
            }
        }
        Ok(status)
    }
    fn paket(&self, p: &Path) -> R<Antwort> {
        let raw: Value = serde_json::from_slice(&std::fs::read(p).map_err(err)?).map_err(err)?;
        let ziel = raw["empfaenger"].as_str().unwrap_or_default();
        let pkt: Paket = serde_json::from_value(raw.clone()).map_err(err)?;
        if pkt.schema != "kionov.view/1"
            || pkt.quellen.iter().all(Option::is_none)
            || pkt.blick.auftrag.is_some()
        {
            return Err("Lokales CDE-Ansichtspaket ohne PLAN-Auftrag wählen.".into());
        }
        if !ziel.is_empty() {
            let v = pkt
                .quellen
                .iter()
                .flatten()
                .find_map(|q| q.cde.as_ref())
                .ok_or("Keine CDE-Verweise")?;
            if v.dienst != self.url {
                return Err("Dienst stimmt nicht mit dem Verweis überein".into());
            }
            if self.register(v.projekt, v.zweck)?.0 != ziel {
                return Err("Der Verweis ist für einen anderen CDE-Anzeigenamen bestimmt.".into());
            }
        }
        let mut view = View::default();
        for (i, q) in pkt.quellen.iter().enumerate() {
            if let Some(q) = q {
                let v = q
                    .cde
                    .as_ref()
                    .ok_or("Gemischtes Paket über Ansicht laden öffnen.")?;
                let d = self.hole(v, i)?;
                if d.info != *q {
                    return Err("Original oder Bezug geändert".into());
                }
                view.daten[i] = Some(d);
            }
        }
        if let [Some(a), Some(b), _] = &view.daten {
            if a.info.projekt != b.info.projekt
                || a.info.format != b.info.format
                || a.info.modell != b.info.modell
            {
                return Err("Vergleich gehört zu einem anderen Modell.".into());
            }
        }
        view.validiere(&pkt.blick)?;
        view.neu(pkt.blick);
        view.cde.status = self.status(&view.quellen())?;
        Ok(Antwort::Paket(Box::new(view), ziel.to_owned()))
    }
}

impl Cde {
    pub(super) fn aktualisieren(&mut self) {
        self.letzte = None;
        self.status = Default::default()
    }
    pub(super) fn prueft(&self) -> bool {
        self.prueft
    }
}
impl View {
    pub(super) fn remote(&self) -> bool {
        self.daten.iter().flatten().any(|d| d.info.cde.is_some())
    }
    pub(super) fn passt(&self, d: &Datei, i: usize) -> bool {
        let Some(v) = &d.info.cde else { return true };
        self.daten
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != i)
            .filter_map(|(_, d)| d.as_ref()?.info.cde.as_ref())
            .all(|q| {
                q.dienst == v.dienst
                    && q.projekt == v.projekt
                    && q.zweck == v.zweck
                    && q.quelle.projekt_id == v.quelle.projekt_id
            })
    }
    pub(super) fn rechte(&self) -> R<()> {
        if self.remote() {
            self.cde.zugang.status(&self.quellen())?;
        }
        Ok(())
    }
    pub(super) fn antwort(&mut self, a: Antwort) {
        match a {
            Antwort::Projekte(p) => {
                self.cde.projekte = p;
                self.cde.wahl.clear();
                self.info = "Projekt und Zweck auswählen.".into()
            }
            Antwort::Register(wer, v) => {
                self.cde.wer = wer;
                self.cde.wahl = v;
                self.info = "Register aktualisiert.".into()
            }
            Antwort::Status(s) => {
                self.cde.prueft = false;
                self.cde.status = s;
                self.cde.gesperrt = false;
                self.cde.letzte = Some(Instant::now());
                self.info.clear()
            }
            Antwort::Gesichert => {
                self.info =
                    "Adressierter Verweis lokal gesichert. Keine Veröffentlichung oder Nachricht."
                        .into()
            }
            Antwort::Paket(mut v, ziel) => {
                if self.offen() {
                    self.info = "Bitte aktuelle Änderungen vor dem Öffnen sichern.".into();
                    return;
                }
                let status = std::mem::take(&mut v.cde.status);
                v.cde = std::mem::take(&mut self.cde);
                v.cde.status = status;
                v.cde.letzte = Some(Instant::now());
                v.cde.gesperrt = false;
                v.info = if ziel.is_empty() {
                    "Verweise geprüft und geöffnet.".into()
                } else {
                    format!("Ansicht für {ziel} · eigener Lesezugriff geprüft")
                };
                *self = *v;
            }
        }
    }
    fn refresh_cde(&mut self, c: &Context) {
        self.cde.prueft = true;
        let z = self.cde.zugang.clone();
        let refs = self.quellen();
        self.cde.letzte = Some(Instant::now());
        self.job(c, move || Ok(Import::Kontrolle(z.status(&refs))))
    }
    fn verweis(&self) -> R<Value> {
        self.validiere(&self.b)?;
        if self.cde.empfang.trim().is_empty() {
            return Err("Empfänger angeben.".into());
        }
        for d in self.daten.iter().flatten() {
            d.aktuell()?
        }
        if !self.remote() || self.daten.iter().flatten().any(|d| d.info.cde.is_none()) {
            return Err("Für diesen Verweis alle Quellen über CDE öffnen.".into());
        }
        let mut b = self.b.clone();
        b.auftrag = None;
        b.register = false;
        b.archiv.clear();
        Ok(
            json!({"schema":"kionov.view/1","quellen":self.quellen(),"blick":b,"empfaenger":self.cde.empfang.trim()}),
        )
    }
    pub(super) fn cde_ui(&mut self, ui: &mut Ui) {
        let remote = self.remote();
        if self.laden.is_none() {
            self.cde.prueft = false;
        }
        let idle = self.laden.is_none() && self.wechsel.is_none();
        if remote
            && idle
            && !self.cde.gesperrt
            && self.cde.letzte.is_none_or(|t| t.elapsed().as_secs() >= 60)
        {
            self.refresh_cde(ui.ctx())
        }
        if remote {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(60));
            for s in &self.cde.status {
                if !s.is_empty() && !self.cde.gesperrt {
                    ui.colored_label(
                        if s.contains("veraltet") {
                            crate::design::WARNUNG
                        } else {
                            crate::design::TEAL
                        },
                        s,
                    );
                }
            }
            if self.cde.gesperrt {
                ui.colored_label(crate::design::WARNUNG,"CDE-Zugriff nicht bestätigt. Ansicht gesperrt. Schlüssel prüfen und erneut abgleichen.");
            }
        }
        ui.collapsing("CDE · Freigegebene Ausgaben und Verweise", |ui| {
            ui.add_enabled_ui(self.laden.is_none() && self.wechsel.is_none(), |ui| {
                self.dienst_ui(ui, remote)
            });
        });
    }
    fn dienst_ui(&mut self, ui: &mut Ui, remote: bool) {
        ui.label("Persönlicher Lesezugang · Der Verweis enthält die Dienstadresse. Dein Schlüssel bleibt auf diesem Rechner.");
        let changed = ui
            .add_enabled(
                !remote,
                TextEdit::singleline(&mut self.cde.zugang.url).desired_width(f32::INFINITY),
            )
            .changed();
        let key = ui
            .add(
                TextEdit::singleline(&mut self.cde.zugang.key)
                    .password(true)
                    .hint_text("Persönlicher Schlüssel")
                    .desired_width(f32::INFINITY),
            )
            .changed();
        if changed || key {
            self.cde.projekt = 0;
            self.cde.wahl.clear();
            self.cde.projekte.clear();
            self.cde.wer.clear();
            self.cde.gesperrt = remote
        }
        let z = self.cde.zugang.clone();
        let ctx = ui.ctx().clone();
        if ui.button("Projekte abrufen").clicked() {
            self.job(&ctx, move || Ok(Import::Cde(Antwort::Projekte(z.liste()?))));
            return;
        }
        if remote && ui.button("Rechte und Stand prüfen").clicked() {
            self.refresh_cde(&ctx);
            return;
        }
        if ui
            .add_enabled(
                !self.offen(),
                Button::new("Verweis mit eigenem Zugang öffnen"),
            )
            .clicked()
        {
            if let Some(p) = self.pfad(false) {
                self.job(&ctx, move || z.paket(&p).map(Import::Cde))
            }
            return;
        }
        if ui
            .add_enabled(
                !self.offen() || self.cde.gesperrt,
                Button::new(if self.cde.gesperrt {
                    "Gesperrte Ansicht verwerfen und abmelden"
                } else {
                    "Abmelden und Quellen schließen"
                }),
            )
            .clicked()
        {
            *self = Default::default();
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (i, p) in &self.cde.projekte {
                if ui.selectable_value(&mut self.cde.projekt, *i, p).changed() {
                    self.cde.wer.clear();
                    self.cde.wahl.clear()
                }
            }
        });
        if self.cde.projekt != 0 {
            ui.horizontal(|ui| {
                for (i, s) in ["Ausführung", "Fachprüfung"].iter().enumerate() {
                    if ui.selectable_value(&mut self.cde.zweck, i, *s).changed() {
                        self.cde.wer.clear();
                        self.cde.wahl.clear()
                    }
                }
            });
            if !self.cde.wahl.is_empty() && ui.button("VIEW-Beleg zuordnen").clicked() {
                if let Some(p) = self.pfad(false) {
                    let proof = std::fs::read(p)
                        .ok()
                        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                    let matches = self
                        .cde
                        .wahl
                        .iter()
                        .filter(|e| Some(original(&e.v)) == proof)
                        .cloned()
                        .collect::<Vec<_>>();
                    if matches.len() == 1 {
                        self.cde.wahl = matches;
                        self.info = "Beleg zugeordnet. Ziel für das Original wählen.".into()
                    } else {
                        self.info =
                            "Beleg nicht eindeutig oder nicht zugänglich. Register aktualisieren."
                                .into()
                    }
                }
            }
            if ui.button("Register lesen").clicked() {
                let (p, art) = (self.cde.projekt, self.cde.zweck);
                self.job(&ctx, move || {
                    let (wer, rows) = z.register(p, art)?;
                    Ok(Import::Cde(Antwort::Register(wer, rows)))
                });
                return;
            }
        }
        if !self.cde.wer.is_empty() {
            if self.cde.wahl.is_empty() {
                ui.label("Keine zugänglichen Freigaben mit PLAN-Bezug. Projekt, Zweck und Rechte prüfen.");
            }
            ui.label(format!(
                "{} · nur freigegebene PLAN-Ausgaben mit Quellbezug",
                self.cde.wer
            ));
        }
        let mut open = None;
        for e in &self.cde.wahl {
            let v = &e.v;
            ui.push_id(v.j, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{} · {} · {} · {}",
                        v.plan,
                        v.revision,
                        v.datei,
                        if e.aktuell {
                            "freigegeben"
                        } else {
                            "veraltet · Vergleich"
                        }
                    ))
                    .on_hover_text(format!(
                        "{} · {}\n{}",
                        v.quelle.projekt_id, v.quelle.revision, v.hash
                    ));
                    let ext = Path::new(&v.datei)
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    for (i, label) in ["Als A", "Als B", "Als PDF"].iter().enumerate() {
                        if matches!((i, ext.as_str()), (0 | 1, "ifc" | "kplan") | (2, "pdf"))
                            && (i == 0 || e.aktuell)
                            && ui.button(*label).clicked()
                        {
                            open = Some((i, v.clone()))
                        }
                    }
                });
            });
        }
        if let Some((i, v)) = open {
            self.job(&ctx, move || z.hole(&v, i).map(|d| Import::Quelle(i, d)));
            return;
        }
        if remote && !self.cde.gesperrt {
            ui.separator();
            ui.label("Nur aktueller Blick mit Notiz, Maßen und Korrekturen. Der Empfänger benötigt eigene Quellenrechte. Der Anzeigename wird beim Öffnen abgeglichen. Er ersetzt keine Berechtigung.");
            ui.add(
                TextEdit::singleline(&mut self.cde.empfang).hint_text("Genauer CDE-Anzeigename"),
            );
            if ui.button("Verweis lokal ausgeben").clicked() {
                match self.verweis() {
                    Err(e) => self.info = e,
                    Ok(v) => {
                        if let Some(p) = self.pfad(true) {
                            let refs = self.quellen();
                            self.job(&ctx, move || {
                                z.status(&refs)?;
                                schreiben(&p, &v)?;
                                Ok(Import::Cde(Antwort::Gesichert))
                            })
                        }
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Isolierter CDE-Dienst mit zwei freigegebenen synthetischen IFC-Ständen"]
    fn register_und_instanz() {
        let port = std::env::var("VIEW_TEST_PORT")
            .unwrap()
            .parse::<u16>()
            .unwrap();
        let client = |name| Zugang {
            url: format!("http://127.0.0.1:{port}"),
            key: std::env::var(name).unwrap(),
        };
        let z = client("VIEW_TEST_SENDER");
        let recipient = client("VIEW_TEST_RECIPIENT");
        assert_eq!(z.liste().unwrap().len(), 1);
        let (_, rows) = z.register(1, 0).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(!rows[0].aktuell && rows[1].aktuell);
        assert!(z.hole(&rows[0].v, 1).is_err());
        let mut view = View::default();
        let key = "0PRX056789ABCDEFGHIJKL";
        for (i, r) in rows.iter().enumerate() {
            let d = z.hole(&r.v, i).unwrap();
            assert!(d.warn.is_empty(), "{:?}", d.warn);
            let obj = &d.obj[key];
            assert_eq!(obj.flaechen.len(), 12);
            let p = obj.kanten[0].0;
            assert_eq!(p, [10.5 + i as f64, 1.5, 0.]);
            view.setze(i, d)
        }
        view.b.id = key.into();
        view.b.alt = true;
        view.b.schnitt = Some(1.);
        view.cde.empfang = recipient.register(1, 0).unwrap().0;
        let v = view.verweis().unwrap();
        assert!(!v.to_string().contains(&z.key) && !v.to_string().contains("IFCMAPPEDITEM"));
        let p = PathBuf::from(std::env::var_os("VIEW_TEST_OUTPUT").unwrap());
        schreiben(&p, &v).unwrap();
        assert!(z.paket(&p).is_err());
        let Antwort::Paket(dst, _) = recipient.paket(&p).unwrap() else {
            panic!()
        };
        assert!(dst.b == view.b);
        assert!(dst.cde.status[0].contains("veraltet"));
        let mut tampered = rows[1].v.clone();
        tampered.hash.push('0');
        assert!(recipient.hole(&tampered, 1).is_err());
        assert!(client("VIEW_TEST_DENIED").hole(&rows[1].v, 1).is_err());
    }
}
