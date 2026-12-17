# KIONOV.view

**Plan- und Modellansicht** · Entwicklungsstand 0.1.0

Zwei lokale Modellstände vergleichen, Kanten messen und einen ergänzenden PDF-Plan kalibrieren. Der Start zeigt den synthetischen Fenstervergleich. Für eigene Dateien **Modelle und Pläne** öffnen.

[Arbeitsablauf](#ausprobieren) · [Produktziel](docs/Produkt.md) · [Websitetext](docs/Website.md) · [Arbeitspakete](docs/Arbeitspakete.md) · [Design](docs/Design.md) · [PLAN und Astra](docs/Anbindung.md)

![Laufende Windows-Anwendung KIONOV.view mit dem synthetischen Teststand](docs/Arbeitsplatz.png)

## Starten

Benötigt werden ein aktuelles stabiles Rust mit Cargo, ein C-Compiler für das mitgelieferte SQLite und eine grafische Umgebung mit OpenGL. Unter Windows ist eine vollständige MSVC- oder GNU-Werkzeugkette möglich. Unter Linux sind die Entwicklungsdateien der verwendeten X11- oder Wayland-Umgebung nötig.

```sh
git clone https://github.com/KION-OV/view.git
cd view
cargo run --locked
```

Der erste Build kann Pakete von crates.io laden. Mit vorhandenem Cargo-Cache lässt sich `--offline` ergänzen. Das Programm startet direkt mit Beispieldaten. Ein weiterer Checkout, ein Server und ein API-Schlüssel sind für diesen Stand entbehrlich.

## Ausprobieren

Bei F-21 ist Ausgabe C 300 mm breiter als B. Die Öffnungsfläche wächst um 0,60 m². Wähle „Wie B“ und prüfe, dass die Differenz verschwindet.

**Entwicklungsgrenze**

Das Fensterbeispiel bleibt getrennt von eigenen Dateien. Die neue Fachansicht zeigt Kanten im IFC4-Teilprofil und PLAN-Zeichenobjekte. PDF benötigt die lokalen Poppler-Programme `pdfinfo` und `pdftoppm` im PATH. Ohne sie funktionieren die Modellansichten weiterhin.

Astra verwendet hier lokale Regeln. Vorschläge lassen sich prüfen, übernehmen und zurücknehmen. Ein KI-Dienst ist noch nicht angebunden. Der [Produktentwurf](docs/Produkt.md) beschreibt den geplanten Ausbau.

## Mit einem PLAN-Projekt arbeiten

Ziehe eine .kplan-Datei im Format 2 ins Fenster oder öffne sie über **Strg+O**. Beim Projektwechsel wird der gespeicherte Modellstand geprüft. In der Objektliste kannst du nach Art oder Kennung filtern, im Grundriss das Geschoss wechseln, zoomen und Bauteile auswählen. Unter **Projektstand** findest du „Modellinhalt nach Geschoss“. Ein Klick auf den Geschossnamen öffnet die entsprechende Ebene.

- **Strg+K** sucht Bereiche und Bauteile. Pfeiltasten wechseln den Treffer. Eingabe öffnet ihn, Esc führt zurück.
- **Strg+S** schreibt den Entwurf in eine neue JSON-Datei. Ein bestehender Dateiname wird abgewiesen. Zum Wiederöffnen zuerst denselben PLAN-Stand laden.
- **Strg+Z** und **Strg+Y** nehmen Änderungen zurück oder wiederholen sie. Im Textfeld gilt die lokale Textbearbeitung.
- **F1** öffnet die Hilfe. Bei schmalem Fenster liegen Auswahl und Astra unter **Details**.

Beispieldaten und reale Projekte bleiben getrennt. Der Import erschließt die gespeicherten Zeichenobjekte. Er liefert noch keine vollständige semantische Übergabe zwischen den Programmen.

## Entwickeln und prüfen

```sh
cargo fmt --all -- --check
cargo test --locked
cargo build --locked
cargo run --locked -- --check
cargo run --locked -- --check "Projekt.kplan"
cargo run --locked -- --capture Sichtprobe.png --size 1440x900
cargo run --locked -- --grat
```

`--check` gibt lokal eine JSON-Zusammenfassung aus. Bei echten Projekten kann sie Projektangaben enthalten. Für Screenshots einen freien Dateinamen wählen. `--grat` zeigt den App-Rahmen ohne zweite Wortmarke. Eine Integration in die Systemleiste wird dadurch nicht simuliert.

## Modelle und Pläne

1. Über **A öffnen** den älteren und über **B öffnen** den neueren Stand desselben Projekts wählen. Beide müssen dasselbe Format haben. Ergänze bei Bedarf den PDF-Plan vor der Arbeit am Blick. Beim Wechsel der Quellen beginnt eine neue Ansicht. Unter Linux zuvor jeweils den Dateipfad eintragen.
2. Nach Geschoss, Kennung oder Änderungsstatus filtern. Eine Zeile wählt das Bauteil. Eine angeklickte Kante zeigt ihre räumliche Länge rechts unter Auswahl. Ziehen verschiebt die Ansicht. Neigung, Zoom und Z-Schnitt bestimmen den Blick. Die aufklappbaren Quellen enthalten Importhinweise und Prüfwerte.
3. Für ein Objekt aus B rechts bei Astra den Vergleich vorbereiten, korrigieren und übernehmen. Bei neuer Kennung den passenden entfallenen Eintrag aus A ausdrücklich wählen. Strg+Z nimmt einen Schritt zurück. Auf schmalen Fenstern liegen Auswahl und Astra unter Details.
4. Im PDF **Referenz** wählen, die bekannte Länge in Metern eingeben und beide Endpunkte anklicken. Danach unter **Messen** zwei Punkte wählen. Jede Seite hat ihre eigene Referenz und Drehung.
5. **Ansicht sichern** schreibt eine neue JSON-Datei ohne Modelle. Zum Wiederöffnen die Originale in denselben Plätzen zuordnen und **Ansicht laden** wählen. Geänderte Dateien sperren das Laden. **Quellen schließen** ist nach dem Sichern oder Zurücksetzen möglich.

Details zu [Importprofil und Grenzen](docs/Anbindung.md) sowie zur [gemeinsamen Übergabe](docs/Koordination.md).

Die [Entwicklungsanleitung](docs/Entwicklung.md) beschreibt die Codebereiche, den optionalen Windows-Build und die Testdaten. [Design.html](docs/Design.html) nach dem Klonen direkt im Browser öffnen. Die Galerie enthält den laufenden Arbeitsplatz und 2 Entwurfsansichten. Die Anzeige auf GitHub funktioniert über [Design.md](docs/Design.md).

Internes KIONOV-Projekt. Die mitgelieferten Schriften und Symbole behalten ihre jeweiligen [Lizenzhinweise](assets/).
