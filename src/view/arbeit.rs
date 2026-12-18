use super::*;
fn laenge((a, b): (P, P)) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}
impl View {
    fn lese_plan(&self) -> R<Datei> {
        let d = self
            .modell()
            .filter(|d| d.info.format == "kplan")
            .ok_or("Bitte KPLAN öffnen.")?;
        self.rechte()?;
        let mut neu = Datei::lesen(d.pfad.clone(), false)?;
        neu.info.cde = d.info.cde.clone();
        if neu.info != d.info {
            return Err("PLAN-Quelle geändert. Stand neu öffnen.".into());
        }
        Ok(neu)
    }
    pub(super) fn request(d: &Datei) -> R<Value> {
        let s = &d.info;
        let q = crate::planauftrag::auftrag("view", &s.projekt, &s.revision, &s.intern)?;
        for id in q["focus"].as_array().ok_or("Fokus fehlt")? {
            if id.as_str().is_some_and(|s| s.starts_with("lokal:"))
                || !d.obj.contains_key(id.as_str().ok_or("Kennung fehlt")?)
            {
                return Err(format!("PLAN-Auswahl {id} fehlt im Modell."));
            }
        }
        Ok(q)
    }
    pub(super) fn live(&self, b: &Blick) -> R<Datei> {
        let d = self.lese_plan()?;
        let q = b.auftrag.as_ref().ok_or("Auftrag fehlt")?;
        if b.register {
            if Self::request(&d)? != *q {
                return Err("Auftrag geändert oder zurückgezogen.".into());
            }
        } else {
            pruefen(q, &d)?
        }
        Ok(d)
    }
    pub(super) fn verknuepfen(&mut self) -> R<()> {
        let d = self.lese_plan()?;
        let q = Self::request(&d)?;
        if self.b.auftrag.as_ref() == Some(&q) && self.b.register {
            return Err("Auftrag bereits verknüpft.".into());
        }
        let old = self.b.clone();
        if let Some(k) = q["focus"][0].as_str() {
            self.b.id = k.into()
        }
        self.b.auftrag = Some(q);
        self.b.register = true;
        self.b.kante = None;
        self.b.pdf = false;
        self.b.ebene.clear();
        self.b.aus.remove(&self.b.id);
        self.info = "Auftrag verknüpft · lokaler Entwurf".into();
        self.notiere(old);
        Ok(())
    }
    fn objekt(&self, key: &str) -> Option<&Objekt> {
        let slot = match key.as_bytes().first()? {
            b'0' => 0,
            b'1' => 1,
            _ => return None,
        };
        self.daten[slot].as_ref()?.obj.get(&key[1..])
    }
    pub(super) fn sync_forms(&mut self) {
        if self.applied == self.b.edits {
            return;
        }
        for key in self
            .applied
            .keys()
            .chain(self.b.edits.keys())
            .collect::<BTreeSet<_>>()
        {
            if self.applied.get(key) == self.b.edits.get(key) {
                continue;
            }
            let i = usize::from(key.starts_with('1'));
            if let Some(o) = self.daten[i]
                .as_mut()
                .and_then(|d| d.obj.get_mut(&key[1..]))
            {
                if let Some(previous) = o.original.take() {
                    *o = *previous
                }
                if let (Some(spec), Some(value)) = (&o.bim, self.b.edits.get(key)) {
                    if let Ok(variant) = bim::build(spec, value) {
                        let original = std::mem::replace(o, variant);
                        o.original = Some(Box::new(original));
                    }
                }
            }
        }
        self.applied = self.b.edits.clone();
        self.szene = Default::default();
        self.editor.clear();
    }
    pub(super) fn validiere(&self, b: &Blick) -> R<()> {
        if crate::schnitt::cuts([b.x, b.y, b.schnitt], b.free).is_none() {
            return Err("Schnittposition oder Normalenvektor ungültig".into());
        }
        if b.seite == 0
            || b.seite > self.daten[2].as_ref().map_or(1, |d| d.info.seiten)
            || b.pdf && self.daten[2].is_none()
            || !(0.1..=30.).contains(&b.zoom)
            || !(0.0..=180.).contains(&b.winkel)
            || !(0.0..=360.).contains(&b.azimut)
            || b.mitte.iter().any(|v| !v.is_finite() || v.abs() > 1000.)
        {
            return Err("Ungültige Kamera.".into());
        }
        let known = |k: &str| {
            self.daten[..2]
                .iter()
                .flatten()
                .any(|d| d.obj.contains_key(k))
        };
        if !b.id.is_empty() && !known(&b.id) || b.aus.iter().any(|k| !known(k)) {
            return Err("Unbekannte Objektkennung.".into());
        }
        let mut variants = BTreeMap::new();
        for (key, v) in &b.edits {
            let spec = self
                .objekt(key)
                .and_then(|o| o.bim.as_ref())
                .ok_or("Geometriebezug fehlt")?;
            if self.daten.iter().flatten().any(|d| d.info.cde.is_some()) {
                return Err("Varianten nur mit lokalen Quellen".into());
            }
            variants.insert(key.clone(), bim::build(spec, v)?);
        }
        for (k, v) in &b.korrekturen {
            if self.objekt(k).is_none()
                || v.iter().enumerate().any(|(i, x)| {
                    x.is_some_and(|x| !x.is_finite() || x.abs() > 1e5 || i < 2 && x <= 0.)
                })
            {
                return Err(format!("Ungültige lokale Maße für {k}"));
            }
        }
        for (k, j) in b.belege.iter().chain(b.kante.iter()) {
            if variants
                .get(k)
                .or_else(|| self.objekt(k))
                .and_then(|o| o.kanten.get(*j))
                .is_none()
            {
                return Err("Kante nicht mehr vorhanden".into());
            }
        }
        let mut used = BTreeSet::new();
        for (neu, alt) in &b.paare {
            let [Some(a), Some(z), _] = &self.daten else {
                return Err("Vergleichsstand fehlt".into());
            };
            if !used.insert(alt)
                || a.obj.contains_key(neu)
                || z.obj.contains_key(alt)
                || !a
                    .obj
                    .get(alt)
                    .zip(z.obj.get(neu))
                    .is_some_and(|(x, y)| x.art == y.art)
            {
                return Err("Widersprüchliche Objektzuordnung".into());
            }
        }
        for (n, blatt) in &b.blaetter {
            if *n == 0
                || *n > self.daten[2].as_ref().map_or(0, |d| d.info.seiten)
                || blatt.drehung > 3
                || !(0.0..=1e6).contains(&blatt.meter)
                || blatt
                    .referenz
                    .iter()
                    .chain(blatt.messung.iter())
                    .any(|p| p[0] == p[1] || p.iter().flatten().any(|x| x.abs() > 0.50001))
            {
                return Err("Ungültiger PDF-Maßbeleg".into());
            }
        }
        for item in &b.archiv {
            let v: Blick =
                serde_json::from_value(item["blick"].clone()).map_err(|e| e.to_string())?;
            if !v.archiv.is_empty() || v.auftrag.is_some() {
                return Err("Verschachtelte Ansicht".into());
            }
            self.validiere(&v)?
        }
        Ok(())
    }
    pub(super) fn werte(&self, i: usize, k: &str, o: &Objekt) -> Objekt {
        let v = self
            .b
            .korrekturen
            .get(&format!("{i}{k}"))
            .copied()
            .unwrap_or_default();
        Objekt {
            art: o.art.clone(),
            breite: v[0].or(o.breite).filter(|x| *x > 0.),
            hoehe: v[1].or(o.hoehe).filter(|x| *x > 0.),
            bruestung: v[2].or(o.bruestung),
            ..Default::default()
        }
    }
    pub(super) fn belege(&self) -> Value {
        let mut result = vec![];
        for (k, j) in self.b.belege.iter().chain(self.b.kante.iter()) {
            if let Some(e) = self.objekt(k).and_then(|o| o.kanten.get(*j)) {
                result
                    .push(json!({"slot":&k[..1],"object":&k[1..],"anchors":e,"metres":laenge(*e)}))
            }
        }
        for (n, b) in &self.b.blaetter {
            if let Some(m) = b.wert() {
                result.push(json!({"page":n,"metres":m,"calibration":b}))
            }
        }
        json!(result)
    }
    pub(super) fn archiv(&mut self, ui: &mut Ui) {
        ui.collapsing("Gespeicherte Blicke und Maßbelege", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.neuer_name).hint_text("Name der Ansicht"));
                if ui
                    .add_enabled(
                        !self.neuer_name.trim().is_empty(),
                        Button::new("Blick merken"),
                    )
                    .clicked()
                {
                    let mut v = self.b.clone();
                    v.archiv.clear();
                    v.auftrag = None;
                    v.register = false;
                    self.b
                        .archiv
                        .push(json!({"name":self.neuer_name.trim(),"blick":v}));
                    self.neuer_name.clear()
                }
            });
            let mut del = None;
            let mut restore = None;
            for (i, v) in self.b.archiv.iter().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(v["name"].as_str().unwrap_or("Blick")).clicked() {
                            restore = serde_json::from_value::<Blick>(v["blick"].clone()).ok()
                        }
                        if ui.small_button("Entfernen").clicked() {
                            del = Some(i)
                        }
                    });
                });
            }
            if let Some(i) = del {
                self.b.archiv.remove(i);
            }
            if let Some(mut v) = restore {
                v.archiv = std::mem::take(&mut self.b.archiv);
                v.auftrag = self.b.auftrag.take();
                v.register = self.b.register;
                self.b = v;
                self.reset()
            }
            ui.add(
                TextEdit::multiline(&mut self.b.notiz)
                    .hint_text("Anmerkung für die nächste Person")
                    .desired_rows(2),
            );
            let mut remove = None;
            for (i, (key, j)) in self.b.belege.iter().enumerate() {
                if let Some(e) = self.objekt(key).and_then(|o| o.kanten.get(*j)) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!(
                            "{} · {} · {:.3} m",
                            if key.starts_with('0') { "A" } else { "B" },
                            &key[1..],
                            laenge(*e)
                        ));
                        if ui.small_button("Lösen").clicked() {
                            remove = Some(i)
                        }
                    });
                }
            }
            if let Some(i) = remove {
                self.b.belege.remove(i);
            }
            for (n, b) in &self.b.blaetter {
                if let Some(m) = b.wert() {
                    ui.label(format!("PDF · Seite {n} · {m:.3} m"));
                }
            }
        });
    }
    pub(super) fn angaben(&mut self, ui: &mut Ui) {
        if self.b.pdf {
            return;
        }
        let id = self.b.id.clone();
        if self.b.paare.contains_key(&id) && ui.button("Manuelle Zuordnung lösen").clicked() {
            self.b.paare.remove(&id);
            self.kandidat.clear()
        }
        if let Some((key, j)) = &self.b.kante {
            if self.objekt(key).and_then(|o| o.kanten.get(*j)).is_some()
                && !self.b.belege.contains(&(key.clone(), *j))
                && ui.button("Kantenmaß merken").clicked()
            {
                self.b.belege.push((key.clone(), *j))
            }
        }
        for i in 0..2 {
            let k = if i == 0 {
                self.b.paare.get(&id).unwrap_or(&id)
            } else {
                &id
            };
            let Some(o) = self.daten[i].as_ref().and_then(|d| d.obj.get(k)) else {
                continue;
            };
            let key = format!("{i}{k}");
            ui.push_id(&key, |ui| {
                ui.collapsing(
                    format!("{} · Eigenschaften und Korrekturen", ["A", "B"][i]),
                    |ui| {
                        for (k, v) in &o.eigenschaften {
                            ui.label(format!("{k} · {v}"));
                        }
                        if let Some(spec) = &o.bim {
                            if !self.daten.iter().flatten().any(|d| d.info.cde.is_some()) {
                                let current = self.b.edits.get(&key).unwrap_or(&spec["source"]);
                                let draft = self.editor.entry(key.clone()).or_default();
                                if let Some(result) = profile_editor(ui, spec, current, draft) {
                                    match result {
                                        Err(e) => self.info = e,
                                        Ok(value) => {
                                            if value == spec["source"] {
                                                self.b.edits.remove(&key);
                                            } else {
                                                self.b.edits.insert(key.clone(), value);
                                            }
                                            self.b.belege.retain(|(k, _)| k != &key);
                                            self.b.kante = None;
                                            self.editor.remove(&key);
                                            self.info = "Lokales Profil aktualisiert".into();
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                }
                            }
                        }
                        let mut values = self.b.korrekturen.get(&key).copied().unwrap_or_default();
                        let source = [o.breite, o.hoehe, o.bruestung];
                        for (j, name) in ["Breite", "Höhe", "Brüstung"].into_iter().enumerate() {
                            let mut local = values[j].is_some();
                            ui.label(format!(
                                "{name} · Quelle {}",
                                source[j].map_or("offen".into(), |x| format!("{x:.3} m"))
                            ));
                            ui.push_id(j, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if ui.checkbox(&mut local, "Lokaler Wert").changed() {
                                        values[j] = if local {
                                            Some(source[j].unwrap_or(0.))
                                        } else {
                                            None
                                        }
                                    }
                                    if let Some(x) = &mut values[j] {
                                        ui.add(
                                            DragValue::new(x)
                                                .range(-1e5..=1e5)
                                                .speed(0.01)
                                                .suffix(" m"),
                                        );
                                        if j < 2 && *x <= 0. {
                                            ui.colored_label(
                                                crate::design::WARNUNG,
                                                "Positives Maß erforderlich",
                                            );
                                        }
                                    }
                                });
                            });
                        }
                        if values.iter().any(Option::is_some) {
                            self.b.korrekturen.insert(key.clone(), values);
                        } else {
                            self.b.korrekturen.remove(&key);
                        }
                    },
                );
            });
        }
        if !self.b.korrekturen.is_empty() {
            ui.small("Lokale Maße ergänzen den Vergleich. Die Modellgeometrie bleibt unverändert.");
        }
    }
}

#[derive(Default)]
pub(super) struct Draft {
    form: Option<bim::form::Form>,
    input: BTreeMap<String, String>,
}
fn profile_editor(
    ui: &mut Ui,
    spec: &Value,
    current: &Value,
    draft: &mut Draft,
) -> Option<R<Value>> {
    if ui.button("Profil lokal korrigieren").clicked() {
        draft.form = Some(bim::form::Form::new(
            spec,
            current.clone(),
            &BTreeMap::new(),
            "",
        ));
        draft.input.clear();
    }
    let form = draft.form.as_mut()?;
    let mut result = None;
    let mut cancel = ui.input(|i| i.key_pressed(Key::Escape));
    let mut action = None;
    let mut open = true;
    Window::new(format!("Lokales Profil · {}",spec["token"].as_str().unwrap_or_default()))
 .id(ui.id().with("profile")).open(&mut open).resizable(true).default_width(582.).show(ui.ctx(),|ui|{
 ui.label("Die Variante bleibt in der Ansicht. Beim Übernehmen entfallen die Kantenmaße dieses Bauteils.");
 ui.horizontal_wrapped(|ui|{
 if ui.button("Vorschau berechnen").clicked(){action=Some(String::new())}
 if ui.add_enabled(draft.input.is_empty()&&form.error.is_empty(),Button::new("Übernehmen")).clicked(){result=Some(Ok(form.value.clone()))}
 if ui.button("Quelle wiederherstellen").clicked(){result=Some(Ok(spec["source"].clone()))}
 if ui.button("Abbrechen").clicked(){cancel=true}
 });
 if !draft.input.is_empty(){ui.label("Eingaben geändert. Bitte Vorschau neu berechnen.");}
 else if !form.error.is_empty(){ui.colored_label(crate::design::WARNUNG,&form.error);}
 let height=(ui.ctx().screen_rect().height()-225.).clamp(150.,510.);
 ui.columns(2,|cols|{
 ScrollArea::vertical().id_salt("felder").max_height(height).show(&mut cols[0],|ui|{
profile_fields(ui,form,&mut draft.input,&mut action);
 });
 ScrollArea::vertical().id_salt("vorschau").max_height(height).show(&mut cols[1],|ui|{
 ui.strong("Geometrievorschau");
 if !draft.input.is_empty()||!form.error.is_empty(){ui.label("Noch keine gültige Vorschau.");return}
 let width=ui.available_width();
 let (rect,_)=ui.allocate_exact_size(vec2(width,width*0.6),Sense::hover());
 for line in &form.lines{
 ui.painter().line_segment(line.map(|[x,y]|rect.min+vec2(x*width,y*width)),Stroke::new(1.2_f32,ui.visuals().text_color()));
 }
 for s in &form.info{ui.label(s);}
 });
 });
 });
    if cancel || !open {
        *draft = Draft::default();
        return None;
    }
    if let Some(cmd) = action {
        let value = form.value.clone();
        *form = bim::form::Form::new(spec, value, &draft.input, &cmd);
        draft.input.clear();
        ui.ctx().request_repaint();
    }
    result
}

fn profile_fields(
    ui: &mut Ui,
    form: &bim::form::Form,
    input: &mut BTreeMap<String, String>,
    action: &mut Option<String>,
) {
    for r in &form.rows {
        if r.kind == "group" {
            ui.separator();
            ui.strong(&r.label);
            continue;
        }
        if r.kind == "action" {
            if ui.button(&r.label).clicked() {
                *action = Some(r.key.clone())
            }
            continue;
        }
        ui.push_id(&r.key, |ui| {
            ui.label(&r.label);
            let mut text = input.get(&r.key).unwrap_or(&r.text).clone();
            if r.kind == "choice" {
                let selected = r
                    .choices
                    .iter()
                    .find(|(k, _)| *k == text)
                    .map_or("Auswählen", |x| x.1.as_str());
                ComboBox::from_id_salt("auswahl")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for (key, label) in &r.choices {
                            ui.selectable_value(&mut text, key.clone(), label);
                        }
                    });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.add(TextEdit::singleline(&mut text).desired_width(112.));
                    ui.small(&r.unit);
                });
            }
            if text != r.text {
                input.insert(r.key.clone(), text);
            } else {
                input.remove(&r.key);
            }
            if !r.error.is_empty() {
                ui.colored_label(crate::design::WARNUNG, &r.error);
            }
        });
    }
}
