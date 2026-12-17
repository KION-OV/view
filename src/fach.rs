//! Maßvergleich zweier Fensterfassungen im gleichen lokalen Bezugssystem.
use crate::{anzeige::*, design::*, plan::Plan};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fach {
    breite: i32,
    hoehe: i32,
    alt: bool,
    differenz: bool,
}
impl Default for Fach {
    fn default() -> Self {
        Self {
            breite: 1500,
            hoehe: 2000,
            alt: true,
            differenz: false,
        }
    }
}
const BESTAND: [i32; 2] = [1200, 2000];
impl Fach {
    pub fn gueltig(&self) -> bool {
        (600..=2700).contains(&self.breite) && (600..=2450).contains(&self.hoehe)
    }
    fn delta(&self) -> [i32; 2] {
        [self.breite - BESTAND[0], self.hoehe - BESTAND[1]]
    }
    fn flaeche(&self) -> f64 {
        (self.breite * self.hoehe - BESTAND[0] * BESTAND[1]) as f64 * 1e-6
    }
    pub fn vorschlag(&self) -> Self {
        Self {
            differenz: self.delta() != [0, 0],
            alt: true,
            ..self.clone()
        }
    }
    pub fn empfehlung(&self) -> String {
        let [b, h] = self.delta();
        if b == 0 && h == 0 {
            return "Beide Öffnungen haben dieselben Maße. Es gibt keine Differenz zu markieren."
                .into();
        }
        format!("Bei gleicher Mittelachse und Brüstung ändert sich die Breite um {b:+} mm und die Höhe um {h:+} mm. Ich markiere die betroffenen Kanten.")
    }
    pub fn fakten(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Bezug", "Achse 4".into()),
            ("Brüstung", "800 mm".into()),
            ("Breitendifferenz", format!("{:+} mm", self.delta()[0])),
            ("Höhendifferenz", format!("{:+} mm", self.delta()[1])),
        ]
    }
    pub fn zeigen(&mut self, ui: &mut Ui, _: &Plan) {
        werte(
            ui,
            &[
                ("Ausgabe B", "1.200 × 2.000".into()),
                (
                    "C in mm",
                    format!(
                        "{} × {}",
                        zahl(self.breite as f64, 0),
                        zahl(self.hoehe as f64, 0)
                    ),
                ),
                (
                    "Flächendifferenz",
                    format!("{} m²", zahl(self.flaeche(), 2)),
                ),
            ],
        );
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.alt, "B einblenden");
            ui.checkbox(&mut self.differenz, "Geänderte Kanten");
            ui.colored_label(TEAL, "C · neuer Stand");
        });
        let (p, r, _) = flaeche(ui, flaechenhoehe(ui), false);
        let s = ((r.width() - 124.) / 3100.).min((r.height() - 54.) / 2700.);
        let y = r.bottom() - 24.;
        let c = r.center().x;
        let window = |b: i32, h: i32| {
            Rect::from_min_max(
                pos2(c - b as f32 * s / 2., y - h as f32 * s),
                pos2(c + b as f32 * s / 2., y),
            )
        };
        let b = window(BESTAND[0], BESTAND[1]);
        let n = window(self.breite, self.hoehe);
        let line = |a, b, col| {
            p.line_segment([a, b], Stroke::new(1.0_f32, col));
        };
        for i in -10..=10 {
            let x = c + i as f32 * s * 250.;
            if x > r.left() && x < r.right() {
                line(pos2(x, r.top()), pos2(x, r.bottom()), EDGE);
            }
        }
        for i in 0..=10 {
            let y = y - i as f32 * s * 250.;
            line(pos2(r.left(), y), pos2(r.right(), y), EDGE);
        }
        p.rect_filled(n, 0, Color32::from_rgb(209, 235, 240));
        p.rect_stroke(n, 0, Stroke::new(2_f32, TEAL), StrokeKind::Inside);
        p.rect_stroke(
            n.shrink(5.),
            0,
            Stroke::new(1_f32, TEAL),
            StrokeKind::Inside,
        );
        line(n.center_top(), n.center_bottom(), TEAL);
        if self.alt {
            let points = [
                b.left_bottom(),
                b.left_top(),
                b.right_top(),
                b.right_bottom(),
                b.left_bottom(),
            ];
            p.extend(Shape::dashed_line(
                &points,
                Stroke::new(1.8_f32, NAVY),
                6.,
                4.,
            ));
        }
        if self.differenz {
            if self.delta()[0] != 0 {
                for x in [n.left(), n.right()] {
                    p.line_segment([pos2(x, n.top()), pos2(x, y)], Stroke::new(3_f32, WARNUNG));
                }
            }
            if self.delta()[1] != 0 {
                p.line_segment([n.left_top(), n.right_top()], Stroke::new(3_f32, WARNUNG));
            }
        }
        let top = b.top().min(n.top()) - 13.;
        let right = b.right().max(n.right()) + 14.;
        line(pos2(n.left(), top), pos2(n.right(), top), INK);
        for x in [n.left(), n.right()] {
            line(pos2(x, top - 4.), pos2(x, top + 4.), INK);
        }
        line(pos2(right, n.top()), pos2(right, y), INK);
        for yy in [n.top(), n.bottom()] {
            line(pos2(right - 4., yy), pos2(right + 4., yy), INK);
        }
        p.text(
            pos2(c, top - 2.),
            Align2::CENTER_BOTTOM,
            format!("{} mm", self.breite),
            sem(12.),
            INK,
        );
        p.text(
            pos2(right + 5., n.center().y),
            Align2::LEFT_CENTER,
            format!("{} mm", self.hoehe),
            sem(12.),
            INK,
        );
        p.text(
            pos2(c, y + 7.),
            Align2::CENTER_TOP,
            "F-21  /  Süd",
            sem(12.),
            SUB,
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Ausgabe C");
            ui.label("Breite");
            ui.add(
                DragValue::new(&mut self.breite)
                    .range(600..=2700)
                    .speed(10)
                    .suffix(" mm"),
            );
            ui.label("Höhe");
            ui.add(
                DragValue::new(&mut self.hoehe)
                    .range(600..=2450)
                    .speed(10)
                    .suffix(" mm"),
            );
            if ui.button("Wie B").clicked() {
                [self.breite, self.hoehe] = BESTAND;
            }
        });
    }
}
pub fn pruefe(p: &Plan) -> String {
    format!("Im aktuellen Stand liegen {} Fenster und {} Türen auf {} Geschossen. Bauteile über die Suche finden und im Grundriss prüfen. Für einen Vergleich ist eine zweite Revision erforderlich.",p.anzahl("Fenster"),p.anzahl("Tür"),p.ebenen.len())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn massvergleich() {
        let mut f = Fach::default();
        assert_eq!(f.delta(), [300, 0]);
        assert!((f.flaeche() - 0.6).abs() < 1e-8);
        assert!(f.vorschlag().differenz);
        f.breite = 1200;
        assert!(!f.vorschlag().differenz);
        f.hoehe = 1800;
        assert!(f.flaeche() < 0.);
        f.breite = -1;
        assert!(!f.gueltig());
    }
}
