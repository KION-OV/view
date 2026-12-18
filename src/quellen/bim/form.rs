//! Gemeinsame Feldbeschreibung und Bearbeitungsregeln für Browser und Desktop.
use super::*;
#[derive(Serialize, Default)]
pub(crate) struct Row {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub kind: String,
    pub text: String,
    pub choices: Vec<(String, String)>,
    pub error: String,
    #[serde(skip)]
    range: Option<(f64, f64)>,
}
#[derive(Serialize, Default)]
pub(crate) struct Form {
    pub value: V,
    pub rows: Vec<Row>,
    pub lines: Vec<[[f32; 2]; 2]>,
    pub info: Vec<String>,
    pub error: String,
}
impl Form {
    fn row(&mut self, path: &str, label: &str, unit: &str, kind: &str) -> &mut Row {
        let mut row = Row {
            key: path.into(),
            label: label.into(),
            unit: unit.into(),
            kind: kind.into(),
            ..Default::default()
        };
        let x = self.value.pointer(path).unwrap_or(&V::Null);
        row.text = match kind {
            "group" | "action" => String::new(),
            "layers" if x.is_array() => x
                .as_array()
                .unwrap()
                .iter()
                .filter_map(V::as_u64)
                .map(|i| i.saturating_add(1).to_string())
                .collect::<Vec<_>>()
                .join(", "),
            "index" if x.is_u64() => x.as_u64().unwrap().saturating_add(1).to_string(),
            _ if x.is_null() => String::new(),
            _ if x.is_string() => x.as_str().unwrap().into(),
            _ => x.to_string(),
        };
        self.rows.push(row);
        self.rows.last_mut().unwrap()
    }
    fn group(&mut self, s: &str) {
        self.row("", s, "", "group");
    }
    fn action(&mut self, k: &str, s: &str) {
        self.row(k, s, "", "action");
    }
    fn field(&mut self, k: &str, s: &str, unit: &str) {
        self.row(k, s, unit, "number");
    }
    fn limit(&mut self, k: &str, s: &str, unit: &str, min: f64, max: f64) {
        self.row(k, s, unit, "number").range = Some((min, max));
    }
    fn point(&mut self, p: &str, name: &str) {
        for (a, l) in [("x", "X"), ("y", "Y")] {
            self.field(&format!("{p}/{a}"), &format!("{name} · {l}"), "m")
        }
    }
    fn contour(&mut self, p: &str) {
        for i in 0..count(&self.value, p) {
            let key = format!("{p}/{i}");
            self.point(&key, &format!("Punkt {}", i + 1));
            self.action(&format!("insert:{key}"), "Punkt danach einfügen");
            self.action(&format!("remove:{key}"), "Punkt entfernen");
        }
        self.action(&format!("add:{p}"), "Punkt anhängen");
    }
    fn deck(&mut self) {
        self.group("Decke · PLAN-Koordinaten");
        self.field("/unterkante", "Unterkante ab Fertigfußboden", "m");
        self.contour("/kontur");
        for i in 0..count(&self.value, "/typ/schichten") {
            let p = format!("/typ/schichten/{i}");
            self.group(&format!("Schicht {} · von unten", i + 1));
            let options = [
                ("unterdecke", "Unterdecke", 0.005, 0.4),
                ("tragschicht", "Tragschicht", 0.01, 0.5),
                ("trittschall", "Trittschall", 0.005, 0.2),
                ("estrich", "Estrich", 0.025, 0.15),
                ("belag", "Belag", 0.002, 0.05),
            ];
            let r = self.row(&format!("{p}/rolle"), "Funktion", "", "choice");
            r.choices = options
                .iter()
                .map(|(k, s, _, _)| (k.to_string(), s.to_string()))
                .collect();
            let (_, _, lo, hi) = options
                .iter()
                .find(|x| x.0 == r.text)
                .copied()
                .unwrap_or(("", "", 0.002, 0.5));
            self.row(&format!("{p}/stoff"), "Baustoffkürzel", "", "text");
            self.limit(&format!("{p}/dicke"), "Nenndicke", "m", lo, hi);
            self.action(&format!("insert:{p}"), "Schicht darüber einfügen");
            self.action(&format!("remove:{p}"), "Schicht entfernen");
        }
        self.action("add:/typ/schichten", "Schicht oben ergänzen");
        for i in 0..count(&self.value, "/oeffnungen") {
            let p = format!("/oeffnungen/{i}");
            self.group(&format!("Deckenöffnung {}", i + 1));
            self.row(&format!("{p}/name"), "Name", "", "text");
            self.row(
                &format!("{p}/schichten"),
                "Schichten ab 1, leer für alle",
                "z. B. 1, 3",
                "layers",
            );
            self.contour(&format!("{p}/kontur"));
            self.action(&format!("remove:{p}"), "Öffnung entfernen");
        }
        self.action("add:/oeffnungen", "Deckenöffnung anlegen");
        for i in 0..count(&self.value, "/gefaelle") {
            let p = format!("/gefaelle/{i}");
            self.group(&format!("Gefälle {}", i + 1));
            self.row(&format!("{p}/schicht"), "Schicht ab 1", "", "index");
            self.point(&format!("{p}/tiefpunkt"), "Tiefpunkt");
            self.point(&format!("{p}/richtung"), "Richtungsvektor");
            self.limit(&format!("{p}/neigung"), "Steigung", "m/m", 0., 0.05);
            self.action(&format!("remove:{p}"), "Gefälle entfernen");
        }
        self.action("add:/gefaelle", "Gefälle hinzufügen");
        for i in 0..count(&self.value, "/raender") {
            let p = format!("/raender/{i}");
            self.group(&format!("Randanschluss {}", i + 1));
            self.row(&format!("{p}/schicht"), "Schicht ab 1", "", "index");
            self.row(&format!("{p}/kante"), "Kante ab Punkt Nr.", "", "index");
            let r = self.row(&format!("{p}/art/art"), "Ausbildung", "", "choice");
            r.choices = [
                ("buendig", "Bündig"),
                ("ruecksprung", "Rücksprung"),
                ("randstreifen", "Randstreifen"),
                ("ueberstand", "Überstand"),
            ]
            .map(|(a, b)| (a.into(), b.into()))
            .to_vec();
            if let Some(key) = border_field(&r.text) {
                self.limit(&format!("{p}/art/{key}"), "Versatz", "m", 0., 0.5)
            }
            self.action(&format!("remove:{p}"), "Rand entfernen");
        }
        self.action("add:/raender", "Randanschluss hinzufügen");
    }
    fn wall(&mut self, spec: &V) {
        self.group("Wandachse · PLAN-Koordinaten");
        self.point("/axis/a", "Anfang");
        self.point("/axis/b", "Ende");
        self.limit("/axis/thick", "Anfangsdicke", "m", 0.025, 3.);
        self.limit("/axis/height", "Anfangshöhe", "m", 0.05, 100.);
        self.field("/bow", "Pfeilhöhe", "m");
        self.limit("/lean", "Neigung nach innen", "m/m", -0.65, 0.65);
        self.row("/end_depth", "Enddicke · leer wie Anfang", "m", "optional")
            .range = Some((0.025, 3.));
        if !self.value["head"].is_null() {
            self.group(&format!(
                "Dachanschluss · {}",
                self.value["head"]["roof"].as_str().unwrap_or("Bezug fehlt")
            ));
            self.limit("/head/gap", "Abstand zur Dachunterseite", "m", 0., 2.);
            self.action("detach", "Dachbindung lokal lösen");
        } else {
            self.row("/end_height", "Endhöhe · leer wie Anfang", "m", "optional")
                .range = Some((0.05, 100.));
            if !spec["source"]["head"].is_null() {
                self.action("attach", "PLAN-Dachbindung wiederherstellen");
            }
        }
        for i in 0..count(&self.value, "/cuts") {
            let p = format!("/cuts/{i}");
            self.group(&format!("Wandausschnitt {} · nur Wandkörper", i + 1));
            self.point(&format!("{p}/a"), "Anfang");
            self.point(&format!("{p}/b"), "Ende");
            self.limit(&format!("{p}/height"), "Lichte Höhe", "m", 0.001, 100.);
            self.limit(&format!("{p}/sill"), "Brüstung", "m", 0., 100.);
            for (k, name) in [("start", "Laibung Anfang"), ("end", "Laibung Ende")] {
                self.limit(&format!("{p}/splay/{k}"), name, "m", -2., 2.);
            }
            self.action(&format!("remove:{p}"), "Ausschnitt entfernen");
        }
        self.action("add:/cuts", "Wandausschnitt hinzufügen");
    }
}
fn count(v: &V, path: &str) -> usize {
    v.pointer(path).and_then(V::as_array).map_or(0, Vec::len)
}
fn border_field(k: &str) -> Option<&'static str> {
    match k {
        "ruecksprung" => Some("abstand"),
        "randstreifen" => Some("dicke"),
        "ueberstand" => Some("mass"),
        _ => None,
    }
}

fn parse(kind: &str, s: &str) -> V {
    let s = s.trim();
    let index = |x: &str| {
        x.trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
    };
    match kind {
        "index" => index(s).map(|i| json!(i)),
        "layers" | "optional" if s.is_empty() => Some(V::Null),
        "layers" => s
            .split(',')
            .map(index)
            .collect::<Option<Vec<_>>>()
            .map(|v| json!(v)),
        "number" | "optional" => s
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(|x| json!(x)),
        _ => None,
    }
    .unwrap_or_else(|| json!(s))
}
fn set(v: &mut V, path: &str, value: V) -> R<()> {
    let (p, k) = path.rsplit_once('/').ok_or("Feld fehlt")?;
    let parent = v
        .pointer_mut(p)
        .and_then(V::as_object_mut)
        .ok_or("Feldgruppe unvollständig")?;
    if path.ends_with("/art/art") && parent.get(k) != Some(&value) {
        parent.clear()
    }
    parent.insert(k.into(), value);
    Ok(())
}
fn reindex(v: &mut V, path: &str, i: usize, remove: bool) -> R<()> {
    let layer = path == "/typ/schichten";
    if !layer && path != "/kontur" {
        return Ok(());
    }
    let mut keys = vec![];
    for group in if layer {
        vec!["gefaelle", "raender"]
    } else {
        vec!["raender"]
    } {
        for j in 0..count(v, &format!("/{group}")) {
            keys.push(format!(
                "/{group}/{j}/{}",
                if layer { "schicht" } else { "kante" }
            ))
        }
    }
    if layer {
        for j in 0..count(v, "/oeffnungen") {
            let p = format!("/oeffnungen/{j}/schichten");
            for k in 0..count(v, &p) {
                keys.push(format!("{p}/{k}"))
            }
        }
    }
    for p in &keys {
        let n = idx(v.pointer(p).ok_or("Zuordnung fehlt")?)?;
        ensure(
            !remove || n != i,
            "Zuerst zugehörige Öffnung, Gefälle oder Randanschluss anpassen",
        )?;
    }
    for p in keys {
        let x = v.pointer_mut(&p).ok_or("Zuordnung fehlt")?;
        let n = idx(x)?;
        if n >= i {
            *x = json!(if remove {
                n - 1
            } else {
                n.checked_add(1).ok_or("Ungültiger Index")?
            })
        }
    }
    Ok(())
}
fn action(spec: &V, v: &mut V, cmd: &str) -> R<()> {
    if cmd == "detach" {
        v["head"] = V::Null;
        v["end_height"] = V::Null;
        return Ok(());
    }
    if cmd == "attach" {
        v["head"] = spec["source"]["head"].clone();
        v["end_height"] = V::Null;
        return Ok(());
    }
    let (kind, target) = cmd.split_once(':').ok_or("Aktion fehlt")?;
    let remove = kind == "remove";
    let (p, i) = if kind == "add" {
        (target, count(v, target))
    } else {
        let (p, k) = target.rsplit_once('/').ok_or("Auswahl fehlt")?;
        (
            p,
            k.parse::<usize>().map_err(|_| "Auswahl ungültig")? + usize::from(!remove),
        )
    };
    if v.pointer(p).is_none_or(V::is_null) {
        set(v, p, json!([]))?
    }
    let n = count(v, p);
    ensure(
        remove || n < if p == "/typ/schichten" { 16 } else { 1024 },
        "Maximale Anzahl erreicht",
    )?;
    reindex(v, p, i, remove)?;
    let a = v
        .pointer_mut(p)
        .and_then(V::as_array_mut)
        .ok_or("Liste fehlt")?;
    ensure(i <= a.len() && (!remove || i < a.len()), "Auswahl fehlt")?;
    if remove {
        a.remove(i);
        return Ok(());
    }
    let pt = json!({"x":null,"y":null});
    let id = a
        .iter()
        .filter_map(|x| x["id"].as_u64())
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("ID ungültig")?;
    let new = match p {
        "/typ/schichten" => json!({"rolle":"","stoff":"","dicke":null}),
        "/gefaelle" => json!({"schicht":null,"tiefpunkt":pt,"richtung":pt,"neigung":null}),
        "/raender" => json!({"kante":null,"schicht":null,"art":{"art":""}}),
        "/cuts" => {
            json!({"id":id,"a":pt,"b":pt,"height":null,"sill":null,"splay":{"start":0,"end":0}})
        }
        "/oeffnungen" => json!({"id":id,"name":"","kontur":[pt,pt,pt],"schichten":null}),
        _ => pt,
    };
    a.insert(i, new);
    Ok(())
}
fn prepare(spec: &V, v: &mut V) -> R<()> {
    ensure(v.is_object(), "Profil fehlt")?;
    if spec["wall"].is_null() {
        return Ok(());
    }
    if v.get("axis").is_none() {
        let w = &spec["wall"];
        v["axis"] = json!({"a":w["a"],"b":w["b"],"height":w["height"],"thick":w["thick"]});
    }
    if v.get("cuts").is_none() {
        let mut cuts = vec![];
        for h in list(spec, "holes")? {
            let id = idx(&h["id"])?;
            let splay = &v["openings"][id.to_string()];
            let sp = if splay.is_null() {
                json!({"start":0,"end":0})
            } else {
                splay.clone()
            };
            cuts.push(json!({"id":id,"a":h["a"],"b":h["b"],"sill":h["sill"],"height":h["height"],"splay":sp}));
        }
        v["cuts"] = json!(cuts);
    }
    Ok(())
}
fn validate_row(r: &Row, v: &V) -> R<()> {
    let x = v.pointer(&r.key).unwrap_or(&V::Null);
    match r.kind.as_str() {
        "choice" => ensure(
            r.choices.iter().any(|(k, _)| *k == r.text),
            "Bitte auswählen",
        ),
        "text" => ensure(!r.text.trim().is_empty(), "Bitte ausfüllen"),
        "optional" if x.is_null() => Ok(()),
        "number" | "optional" => {
            let n = num(x).map_err(|_| "Gültige Zahl eingeben")?;
            if let Some((a, b)) = r.range {
                ensure(
                    (a..=b).contains(&n),
                    &format!("Zulässig sind {a} bis {b} {}", r.unit),
                )?
            }
            Ok(())
        }
        "index" => {
            let n = count(
                v,
                if r.key.ends_with("/kante") {
                    "/kontur"
                } else {
                    "/typ/schichten"
                },
            );
            ensure(
                idx(x).is_ok_and(|i| i < n),
                &format!("Nummer von 1 bis {n} wählen"),
            )
        }
        "layers" if !x.is_null() => {
            let mut seen = BTreeSet::new();
            ensure(
                x.as_array().is_some_and(|a| {
                    !a.is_empty()
                        && a.iter().all(|i| {
                            idx(i).is_ok_and(|n| n < count(v, "/typ/schichten") && seen.insert(n))
                        })
                }),
                "Gültige Schichtnummern durch Komma trennen",
            )
        }
        _ => Ok(()),
    }
}

fn project(edges: &[(P, P)]) -> Vec<[[f32; 2]; 2]> {
    let iso = |[x, y, z]: P| [x - 0.65 * y, -z - 0.32 * x - 0.5 * y];
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for &(a, b) in edges {
        for p in [iso(a), iso(b)] {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i])
            }
        }
    }
    let scale = (0.9 / (hi[0] - lo[0])).min(0.54 / (hi[1] - lo[1])).min(1e8);
    let pt = |p| {
        let a = iso(p);
        std::array::from_fn(|i| ([0.5, 0.3][i] + scale * (a[i] - (lo[i] + hi[i]) * 0.5)) as f32)
    };
    edges
        .iter()
        .step_by(1 + edges.len() / 8000)
        .map(|&(a, b)| [pt(a), pt(b)])
        .collect()
}
fn geometry_path(v: &V, msg: &str) -> String {
    if msg.contains("Dach") || msg.contains("First") {
        return "/head/gap".into();
    }
    if msg.contains("Bogen") {
        return "/bow".into();
    }
    if msg.contains("Sehne") || msg.contains("Richtung oder Kante") && v.get("axis").is_some() {
        return "/axis/b/x".into();
    }
    if msg.contains("Laibung") || msg.contains("Wandprofil") {
        return "/cuts/".into();
    }
    if msg.contains("Gefälle") {
        return "/gefaelle/".into();
    }
    if msg.contains("Rand") {
        return "/raender/".into();
    }
    if msg.contains("Schicht") {
        return "/typ/schichten/".into();
    }
    if msg.contains("Öffnung") {
        return "/oeffnungen/".into();
    }
    "/kontur/".into()
}
impl Form {
    fn layout(&mut self, spec: &V) {
        self.rows.clear();
        if spec["wall"].is_null() {
            self.deck()
        } else {
            self.wall(spec)
        }
    }
    fn evaluate(&mut self, spec: &V, input: &BTreeMap<String, String>, cmd: &str) -> R<()> {
        prepare(spec, &mut self.value)?;
        self.layout(spec);
        for r in &self.rows {
            if let Some(s) = input.get(&r.key) {
                if r.kind != "group" && r.kind != "action" && r.text != *s {
                    set(&mut self.value, &r.key, parse(&r.kind, s))?
                }
            }
        }
        if !cmd.is_empty() {
            ensure(
                self.rows.iter().any(|r| r.kind == "action" && r.key == cmd),
                "Bearbeitung nicht möglich",
            )?;
            let mut next = self.value.clone();
            action(spec, &mut next, cmd)?;
            self.value = next;
        }
        self.layout(spec);
        let mut errors = 0;
        for r in &mut self.rows {
            if let Err(e) = validate_row(r, &self.value) {
                r.error = e;
                errors += 1
            }
        }
        ensure(
            errors == 0,
            &format!("Bitte markierte Felder korrigieren ({errors})"),
        )?;
        let o = match build(spec, &self.value) {
            Ok(o) => o,
            Err(e) => {
                let (key, msg) = if let Some((path, m)) = e.split_once('|') {
                    (path.to_string(), m)
                } else {
                    (geometry_path(&self.value, &e), e.as_str())
                };
                if let Some(r) = self.rows.iter_mut().find(|r| r.key.starts_with(&key)) {
                    r.error = msg.into()
                }
                return Err(msg.into());
            }
        };
        let mut original = spec["source"].clone();
        if prepare(spec, &mut original).is_ok() && self.value == original {
            self.value = spec["source"].clone();
        }
        self.lines = project(&o.kanten);
        self.info = o
            .eigenschaften
            .iter()
            .filter(|(k, _)| *k != "Variante")
            .map(|(k, x)| format!("{k} · {x}"))
            .collect();
        Ok(())
    }
    pub(crate) fn new(spec: &V, value: V, input: &BTreeMap<String, String>, cmd: &str) -> Self {
        let mut form = Self {
            value,
            ..Default::default()
        };
        if let Err(e) = form.evaluate(spec, input, cmd) {
            form.error = e;
            if !cmd.is_empty() && form.rows.iter().all(|r| r.error.is_empty()) {
                form.layout(spec)
            }
        }
        form
    }
}
