use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};
pub type R<T> = Result<T, String>;
pub type P = [f64; 3];
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Objekt {
    pub name: String,
    pub art: String,
    pub ebene: String,
    pub kanten: Vec<(P, P)>,
    pub breite: Option<f64>,
    pub hoehe: Option<f64>,
    pub bruestung: Option<f64>,
    pub daten: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Quelle {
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
#[derive(Default)]
pub struct Datei {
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
                let daten: BTreeMap<_, _> = bild
                    .rows
                    .iter()
                    .map(|(k, r)| (k.clone(), format!("{:x}", Sha256::digest(&r.payload))))
                    .collect();
                let plan = crate::plan::Plan::aus_bild(bild, rev, &false.into())?;
                d.info.projekt = plan.bezug.projekt_id;
                d.info.revision = plan.bezug.revision;
                d.info.intern = plan.bezug.digest;
                d.info.einheit = "m".into();
                for t in plan.teile {
                    let a = [t.a.x, t.a.y, 0.];
                    let b = [t.b.x, t.b.y, 0.];
                    d.obj.insert(
                        t.token.clone(),
                        Objekt {
                            name: t.token.clone(),
                            art: t.art.clone(),
                            ebene: plan.ebenen[t.geschoss].clone(),
                            kanten: vec![(a, b)],
                            breite: matches!(t.art.as_str(), "Fenster" | "Tür").then(|| t.laenge()),
                            hoehe: (t.hoehe > 0.).then_some(t.hoehe),
                            daten: format!("{:?} {}", t.bezug, daten[&t.token]),
                            ..Default::default()
                        },
                    );
                }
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
fn poppler(name: &str, p: &Path, args: &[&str]) -> R<Vec<u8>> {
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
