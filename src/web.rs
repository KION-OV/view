//! One short-lived reader per web import. No port, session or access tokens.
use crate::quellen::*;
use std::io::{self, Write};

pub fn worker(mut args: impl Iterator<Item = std::ffi::OsString>) -> R<()> {
    let path = std::path::PathBuf::from(args.next().ok_or("Quelle fehlt")?);
    let mut out = io::BufWriter::new(io::stdout().lock());
    if path.to_str() == Some("sections") {
        #[derive(serde::Deserialize)]
        struct Request {
            planes: [Option<f64>; 3],
            objects: Vec<Vec<[P; 3]>>,
        }
        let input: Request =
            serde_json::from_reader(io::stdin().lock()).map_err(|e| e.to_string())?;
        if !crate::schnitt::valid(input.planes) {
            return Err("Schnittposition ungültig".into());
        }
        let sections = input
            .objects
            .iter()
            .map(|faces| crate::schnitt::sections(faces, input.planes))
            .collect::<Vec<_>>();
        serde_json::to_writer(&mut out, &sections).map_err(|e| e.to_string())?;
    } else if path.to_str() == Some("astra") {
        let q: serde_json::Value =
            serde_json::from_reader(io::stdin()).map_err(|e| e.to_string())?;
        let port = std::env::var("KIONOV_LLM_PORT")
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or("Kein lokales Modell konfiguriert")?;
        let t = crate::view::astra::anfrage(
            port,
            std::env::var("KIONOV_LLM_MODEL").unwrap_or_else(|_| "kionov-local".into()),
            q["frage"].as_str().ok_or("Frage fehlt")?.into(),
            q["kontext"].clone(),
        )?;
        serde_json::to_writer(&mut out, &t).map_err(|e| e.to_string())?;
    } else if let Some(page) = args.next() {
        let n = page
            .to_str()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n > 0)
            .ok_or("Seite fehlt")?;
        let png = poppler(
            "pdftoppm",
            &path,
            &[
                "-f",
                &n.to_string(),
                "-singlefile",
                "-scale-to",
                "2400",
                "-png",
            ],
        )?;
        out.write_all(&png).map_err(|e| e.to_string())?;
    } else {
        #[derive(serde::Serialize)]
        struct Model {
            info: Quelle,
            objects: std::collections::BTreeMap<String, Objekt>,
            warnings: Vec<String>,
        }
        let d = Datei::lesen(path.clone(), path.extension().is_some_and(|x| x == "pdf"))?;
        serde_json::to_writer(
            &mut out,
            &Model {
                info: d.info,
                objects: d.obj,
                warnings: d.warn,
            },
        )
        .map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())
}
