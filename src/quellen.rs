pub(crate) mod bim;
mod platten;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};
pub type R<T> = Result<T, String>;
pub type P = [f64; 3];
#[derive(Clone, Debug, Default, Serialize)]
pub struct Objekt {
    pub name: String,
    pub art: String,
    pub ebene: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bim: Option<serde_json::Value>,
    // Exact imported edge order for undo, including ordinary straight walls.
    #[serde(skip)]
    pub original: Option<Box<Objekt>>,
    pub parts: Vec<usize>,
    pub blocked: bool,
    pub flaechen: Vec<[P; 3]>,
    pub eigenschaften: BTreeMap<String, String>,
    pub kanten: Vec<(P, P)>,
    pub breite: Option<f64>,
    pub hoehe: Option<f64>,
    pub bruestung: Option<f64>,
    pub daten: String,
}
impl Objekt {
    pub fn gleiche_geometrie(&self, other: &Self) -> bool {
        let punkt = |p: &P, q: &P| p.iter().zip(q).all(|(a, b)| (a - b).abs() <= 1e-7);
        self.parts == other.parts
            && self.blocked == other.blocked
            && self.kanten.len() == other.kanten.len()
            && self
                .kanten
                .iter()
                .zip(&other.kanten)
                .all(|((a, b), (c, d))| punkt(a, c) && punkt(b, d))
            && self.flaechen.len() == other.flaechen.len()
            && self
                .flaechen
                .iter()
                .flatten()
                .zip(other.flaechen.iter().flatten())
                .all(|(a, b)| punkt(a, b))
    }
}
impl PartialEq for Objekt {
    fn eq(&self, other: &Self) -> bool {
        let mass = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-7,
            _ => a == b,
        };
        self.name == other.name
            && self.art == other.art
            && self.ebene == other.ebene
            && self.daten == other.daten
            && self.eigenschaften == other.eigenschaften
            && mass(self.breite, other.breite)
            && mass(self.hoehe, other.hoehe)
            && mass(self.bruestung, other.bruestung)
            && self.gleiche_geometrie(other)
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Quelle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cde: Option<Verweis>,
    #[serde(default)]
    pub karte: Option<[f64; 6]>,
    #[serde(default)]
    pub nord: Option<[f64; 2]>,
    pub modell: String,
    pub revision_id: String,
    pub intern: String,
    pub format: String,
    pub projekt: String,
    pub revision: String,
    pub hash: String,
    pub snapshot: String,
    pub einheit: String,
    pub ursprung: P,
    pub verschiebung: P,
    pub seiten: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Verweis {
    pub dienst: String,
    pub projekt: usize,
    pub zweck: usize,
    pub blatt: usize,
    pub j: usize,
    pub link: String,
    pub plan: String,
    pub revision: String,
    pub datei: String,
    pub hash: String,
    pub quelle: crate::plan::Bezug,
}
pub struct Temp(pub PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
#[derive(Default)]
pub struct Datei {
    pub temp: Option<Temp>,
    pub punkte: BTreeMap<String, P>,
    pub pfad: PathBuf,
    pub info: Quelle,
    pub obj: BTreeMap<String, Objekt>,
    pub warn: Vec<String>,
}
pub fn hash(p: &Path) -> R<String> {
    let mut h = Sha256::new();
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    Ok(format!("sha256:{:x}", h.finalize()))
}
impl Datei {
    pub fn aktuell(&self) -> R<()> {
        if hash(&self.pfad)? != self.info.hash {
            return Err("Quelle geändert. Bitte neu zuordnen.".into());
        }
        Ok(())
    }
    pub fn lesen(p: PathBuf, pdf: bool) -> R<Self> {
        let ext = p
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let mut d = Self {
            info: Quelle {
                hash: hash(&p)?,
                format: ext.clone(),
                revision: p.file_stem().unwrap_or_default().to_string_lossy().into(),
                ..Default::default()
            },
            pfad: p.clone(),
            ..Default::default()
        };
        match ext.as_str() {
            "kplan" if !pdf => {
                let (bild, rev) = crate::kplan::load(&p, &false.into())?;
                let kopf: serde_json::Value =
                    serde_json::from_slice(&bild.project).map_err(|e| e.to_string())?;
                let meta = &kopf["book"]["meta"];
                let feld = |k: &str| meta[k].as_str().unwrap_or_default().to_owned();
                d.info.modell = feld("modelId");
                d.info.revision_id = feld("revisionId");
                d.info.snapshot = feld("snapshotHash");
                let house = &kopf["book"]["house"];
                let sill: BTreeMap<_, _> = bild
                    .rows
                    .iter()
                    .filter_map(|(k, r)| {
                        Some((
                            k.clone(),
                            serde_json::from_slice::<serde_json::Value>(&r.payload).ok()?["item"]
                                ["sill"]
                                .as_f64()?,
                        ))
                    })
                    .collect();
                let daten: BTreeMap<_, _> = bild
                    .rows
                    .iter()
                    .map(|(k, r)| (k.clone(), format!("{:x}", Sha256::digest(&r.payload))))
                    .collect();
                let items = bild
                    .rows
                    .iter()
                    .map(|(k, r)| {
                        let mut v: serde_json::Value =
                            serde_json::from_slice(&r.payload).map_err(|e| e.to_string())?;
                        Ok((k.clone(), (r.local, r.floor as usize, v["item"].take())))
                    })
                    .collect::<R<BTreeMap<_, _>>>()?;
                let plan = crate::plan::Plan::aus_bild(bild, rev, &false.into())?;
                d.info.projekt = plan.bezug.projekt_id;
                d.info.revision = plan.bezug.revision;
                d.info.intern = plan.bezug.digest;
                d.info.einheit = "m".into();
                let z = platten::elevations(house, plan.ebenen.len());
                let mut cuts: BTreeMap<String, Vec<Vec<P>>> = BTreeMap::new();
                let walls: BTreeMap<_, _> = plan
                    .teile
                    .iter()
                    .filter(|t| t.art == "Wand")
                    .map(|t| (t.token.clone(), t.dicke))
                    .collect();
                for t in plan.teile {
                    let floor = z[t.geschoss];
                    let basis = floor.unwrap_or(0.);
                    let a = [t.a.x, -t.a.y, basis];
                    let b = [t.b.x, -t.b.y, basis];
                    let cut = matches!(t.art.as_str(), "Fenster" | "Tür");
                    let bruestung = if cut {
                        sill.get(&t.token).copied()
                    } else {
                        None
                    };
                    let mut kanten = vec![(a, b)];
                    let mut flaechen = vec![];
                    if floor.is_none() {
                        d.warn
                            .push(format!("{} · Geschosshöhe offen, nur Zeichnung", t.token));
                    } else if t.art == "Wand" || cut {
                        let len = t.laenge();
                        if t.dicke > 0. && t.hoehe > 0. && len > 0. && (!cut || bruestung.is_some())
                        {
                            let x = (b[0] - a[0]) / len;
                            let y = (b[1] - a[1]) / len;
                            let at = |[u, v, w]: P| {
                                Some([
                                    a[0] + x * u - y * v,
                                    a[1] + y * u + x * v,
                                    basis + bruestung.unwrap_or(0.) + w,
                                ])
                            };
                            let shape = |width: f64| {
                                crate::ifc::prism(
                                    vec![vec![
                                        [0., -width / 2., 0.],
                                        [len, -width / 2., 0.],
                                        [len, width / 2., 0.],
                                        [0., width / 2., 0.],
                                    ]],
                                    [0., 0., t.hoehe],
                                    at,
                                )
                            };
                            if let Some(mesh) = shape(t.dicke) {
                                (kanten, flaechen) = mesh
                            }
                            if let Some(host) = &t.bezug {
                                if let Some(width) = walls.get(host) {
                                    if let Some((e, _)) = shape(*width) {
                                        cuts.entry(host.clone())
                                            .or_default()
                                            .push(e.iter().map(|p| p.0).collect())
                                    }
                                }
                            }
                        } else {
                            d.warn.push(format!(
                                "{} · Körpermaße unvollständig, nur Zeichnung",
                                t.token
                            ))
                        }
                    }
                    d.obj.insert(
                        t.token.clone(),
                        Objekt {
                            name: t.token.clone(),
                            art: t.art.clone(),
                            ebene: plan.ebenen[t.geschoss].clone(),
                            kanten,
                            flaechen,
                            bruestung,
                            breite: matches!(t.art.as_str(), "Fenster" | "Tür").then(|| t.laenge()),
                            hoehe: (t.hoehe > 0.).then_some(t.hoehe),
                            daten: format!("{:?} {}", t.bezug, daten[&t.token]),
                            ..Default::default()
                        },
                    );
                }
                for (k, points) in cuts {
                    if d.obj
                        .get_mut(&k)
                        .and_then(|o| crate::ifc::wall(o, &points))
                        .is_none()
                    {
                        if let Some(o) = d.obj.get_mut(&k) {
                            o.blocked = true;
                        }
                        d.warn.push(format!("{k} · Öffnung nicht abgezogen"))
                    }
                }
                platten::read(&mut d, &kopf, &plan.ebenen, &z)?;
                bim::read(&mut d, &kopf, &plan.ebenen, &z, &items)?;
            }
            "ifc" if !pdf => {
                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                crate::ifc::lesen(&mut d, &String::from_utf8_lossy(&bytes))?
            }
            "pdf" if pdf => {
                let s = String::from_utf8_lossy(&poppler("pdfinfo", &p, &[])?).into_owned();
                d.info.seiten = s
                    .lines()
                    .find_map(|l| l.strip_prefix("Pages:")?.trim().parse().ok())
                    .filter(|n| *n > 0)
                    .ok_or("Kein PDF-Katalog")?;
                d.info.einheit = "Seitenanteil".into();
            }
            _ => return Err("Modell als IFC4 oder KPLAN wählen, Plan als PDF.".into()),
        }
        if let Some((a, _)) = d.obj.values().flat_map(|o| &o.kanten).next() {
            d.info.verschiebung = a.map(|x| -x)
        }
        d.aktuell()?;
        Ok(d)
    }
}
pub(crate) fn poppler(name: &str, p: &Path, args: &[&str]) -> R<Vec<u8>> {
    let mut cmd = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .args(args)
        .arg(p)
        .output()
        .map_err(|_| format!("Für PDF bitte Poppler ({name}) im PATH bereitstellen."))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into());
    }
    Ok(out.stdout)
}
pub fn seite(p: &Path, n: usize, rotation: u8) -> R<eframe::egui::ColorImage> {
    let bytes = poppler(
        "pdftoppm",
        p,
        &[
            "-f",
            &n.to_string(),
            "-singlefile",
            "-scale-to",
            "1800",
            "-png",
        ],
    )?;
    let mut img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    for _ in 0..rotation % 4 {
        img = img.rotate90()
    }
    Ok(eframe::egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.to_rgba8().as_raw(),
    ))
}
