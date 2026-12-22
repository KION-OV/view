# KIONOV.view

[PLAN-Modell in 3D öffnen, schneiden und messen](docs/Ansicht3D.md)

**Plan- und Modellansicht** · Entwicklungsstand 0.1.0

[VIEW im Browser einrichten](docs/Online.md) · Zieladresse `https://view.kionov.com/` · Persönliche Anmeldung, CDE-Ansichten und Widerruf.

## PLAN-Platten in Desktop und Browser

VIEW liest im Format 2 die Kontur jeder Tragplatte und des Bodenaufbaus sowie die eigene Dachkontur. Die Oberkante des Bodenaufbaus ist der Fertigfußboden. Von der Bezugsebene aus verbindet die lichte Höhe unten plus Tragplatte und Aufbau oben die Geschosse. Die Dachplatte beginnt über der lichten Höhe des letzten Geschosses. Achsparallele Treppen schneiden das darüberliegende Plattenpaar aus. Treppenläufe selbst werden hier nicht modelliert.

Geschoss, Schicht und Dach verwenden die dauerhaften PLAN-Kennungen aus dem Register im Projektkopf. Die Referenz auf Revision und Prüfwert bleibt bei der jeweiligen Quelldatei. Damit lässt sich eine geänderte Platte vergleichen, ohne andere Platten allein wegen des neuen Stands als geändert zu markieren. Die Eigenschaften zeigen Dicke, Höhen und Nettofläche. Bei fehlender Kennung oder unvollständiger Geometrie nennt der Importbericht die Lücke. Doppelte Kennungen verhindern die Zuordnung. Ältere Dateien ohne Gebäudekopf behalten ihre Zeichnung.

## Schnittflächen messen

X, Y oder Z einschalten und die Position in Projektmetern eingeben. Im Desktop dazu den Zahlenwert anklicken, im Browser das entsprechende Feld ausfüllen und mit Enter bestätigen. Alle Ebenen behalten die Seite mit den kleineren Koordinaten. Orange markiert die geschnittene Fläche. Im Drahtmodell und für den überlagerten alten Stand erscheinen die Konturen. Zum Prüfen das Bauteil auswählen und **Schnittflächen** öffnen. Bei gleicher Kennung oder manueller Zuordnung stehen die Nettoflächen beider Stände und ihre Differenz bereit. Aufklappen zeigt den Umfang und die einzelnen Kanten mit Projektkoordinaten.

Für jede aktive Ebene berechnet VIEW die Schnittlinie des Dreiecksnetzes, verbindet sie zu Ringen und schneidet diese an den übrigen aktiven Ebenen ab. Die Summe der Außenflächen abzüglich geschlossener Innenringe ergibt die Nettofläche. Ein zum Rand geöffneter Ausschnitt reduziert bereits die Außenfläche. Die triangulierte Füllung wird gegen den Flächenwert geprüft. Der Kantenabgleich arbeitet auf einem Mikrometerraster. Berührung ohne Durchtrennung ergibt keine Schnittfläche. Offene oder nicht eindeutig geschlossene Netze erhalten keinen Messwert. VIEW prüft die Kantenbelegung, zusammenhängende Flächenfächer an den Eckpunkten, doppelte und entartete Dreiecke und Überlappungen von Dreieckspaaren. Bei erkannten Fehlern oder überschrittenem Prüfbudget (500 000 Dreiecke oder 30 Millionen Kandidatenpaare je Teilkörper) bleibt der Messwert gesperrt. Die Prüfung ist toleranzabhängig. Getrennte native IFC-Teilkörper und Deckenschichten werden in der Schnittebene vereinigt. Innerhalb eines Netzes wechseln Material und Hohlraum nach Verschachtelungstiefe. Das gilt auch, wenn IFC-Lite mehrere Hüllen als ein Netz liefert. Flächen verschiedener Bauteile werden nicht addiert.

Die Ansicht sichert die Ebenen, Objektwahl, Zuordnungen und Quellprüfwerte. Beim Wiederöffnen berechnet VIEW die Flächen aus den zugeordneten Originalen neu. Eine Änderung der Ebene aktualisiert auch die Konturen. „Rückgängig“ stellt die vorherige Einstellung wieder her.

**Freier Schnitt** ergänzt X, Y und Z. Nx, Ny und Nz legen die Richtung fest. Der Abstand in Metern bezieht sich auf den Projektursprung und die normierte Richtung. Mit (1, 1, 0) und Abstand 1,41421356 verläuft die Ebene beispielsweise durch (2, 0, 0) und (0, 2, 0). „Seite wechseln“ kehrt Richtung und Vorzeichen gemeinsam um. Der Nullvektor ist ungültig.

## PLAN-Profile

Format 2 liefert zusätzlich BIM-12-Decken und BIM-10-Wandprofile. Mehrschichtige Decken bleiben von den einfachen Geschossplatten getrennt. Die Eigenschaften zeigen Grundfläche und Volumen je Schicht nach Abzug der gewählten Öffnungen und Randversätze. Das Gefälle wirkt auch auf die Unterkante der darüberliegenden Schichten. Ohne eigenen PLAN-Token steht die Decke unter einer lokalen Referenz aus Projekt und decke/{id}. Wandprofile ersetzen die gerade Darstellung unter derselben Kennung. Bogen, veränderliche Dicke und Höhe, Neigung und Laibungen werden trianguliert. Gebundene Wandköpfe folgen der Dachunterseite einschließlich Firstlage, Dachstärke, Neigung, Wandneigung und Abstand. Wie in PLAN muss der Anschluss auf einer einzigen Dachseite ohne Durchbrüche liegen. Bei fehlender Bezugshöhe, Firstkreuzung oder Überschreitung der Dachkontur bleibt der Körper gesperrt. Die separaten Fenster- und Türdarstellungen folgen ihren gespeicherten Achsen.

Bei lokalen Dateien unter **Eigenschaften und Korrekturen** oder im Browser unter **Auswahl** das Profil öffnen. Auch gerade PLAN-Wände ohne hinterlegtes BIM-10-Profil lassen sich als lokale Varianten ändern. Mit **Profil lokal korrigieren** Punkte, Schichten, Gefälle, Randanschlüsse, Wandachsen und Ausschnitte bearbeiten. Die Nummerierung beginnt bei 1. Bei Öffnungen bedeutet eine leere Schichtauswahl alle Schichten. In Dezimalfeldern sind Komma und Punkt möglich. **Vorschau berechnen** prüft die Angaben und zeigt die berechneten Kanten. Erst **Übernehmen** ändert das Modell in VIEW. **Abbrechen** verwirft den Entwurf. Neue Wandausschnitte sind lokale Abzüge und erzeugen kein Fenster- oder Türobjekt. Die Variante bleibt in der Ansicht an die geprüfte Quelle gebunden. Das Original bleibt unverändert. „Quelle wiederherstellen“ oder Rücknahme verwirft die Änderung. Varianten sind für lokale Vergleiche bestimmt und von PLAN-Rückgabe und CDE-Weitergabe ausgeschlossen.

## Desktop

Zwei lokale Modellstände vergleichen, Kanten messen und einen ergänzenden PDF-Plan kalibrieren. Die Anwendung startet unter **Modelle und Pläne**.

[Arbeitsablauf](#ausprobieren) · [Produktziel](docs/Produkt.md) · [Websitetext](docs/Website.md) · [Arbeitspakete](docs/Arbeitspakete.md) · [Design](docs/Design.md) · [PLAN und Astra](docs/Anbindung.md)

![Windows-Arbeitsplatz mit zwei synthetischen IFC-Ständen aus dem PLAN-Testbestand](docs/Modellvergleich.png)

## Starten

Benötigt werden ein aktuelles stabiles Rust mit Cargo, ein C-Compiler für das mitgelieferte SQLite und eine grafische Umgebung mit OpenGL. Unter Windows ist eine vollständige MSVC- oder GNU-Werkzeugkette möglich. Unter Linux sind die Entwicklungsdateien der verwendeten X11- oder Wayland-Umgebung nötig.

```sh
git clone https://github.com/KION-OV/view.git
cd view
cargo run --locked
```

Der erste Build kann Pakete von crates.io laden. Mit vorhandenem Cargo-Cache lässt sich `--offline` ergänzen. Der Arbeitsbereich startet leer. Ein weiterer Checkout, ein Server und ein API-Schlüssel sind für diesen Stand entbehrlich.

## Ausprobieren

Im separaten Beispiel **Planvergleich** ist bei F-21 Ausgabe C 300 mm breiter als B. Die Öffnungsfläche wächst um 0,60 m². Wähle „Wie B“ und prüfe, dass die Differenz verschwindet.

**Entwicklungsgrenze**

Das Fensterbeispiel bleibt getrennt von eigenen Dateien. Die Fachansicht zeigt räumliche Körper und Zeichnungen aus dem unterstützten IFC4- und PLAN-Profil. PDF benötigt die lokalen Poppler-Programme `pdfinfo` und `pdftoppm` im PATH. Ohne sie funktionieren die Modellansichten weiterhin.

## Lokale KI und PLAN-Aufträge

Unter **Astra · lokale KI → Modell auf diesem Rechner** ist im Desktop Port 18473 für Grat voreingestellt. Port und Modellname können dort oder über `KIONOV_LLM_PORT` und `KIONOV_LLM_MODEL` eingestellt werden. Der Webserver braucht eine explizite Portkonfiguration. Beide nutzen curl und einen selbst kontrollierten lokalen Dienst mit llama.cpp-kompatibler Chat-Schnittstelle und JSON-Schema. Die Kommunikation mit dem Modell läuft nur über 127.0.0.1. Ohne Verbindung bleiben die manuellen Werkzeuge und der lokale Vergleich verfügbar.

Eine Frage wie „Was ist bei den Fenstern im Obergeschoss anders als zuvor?“ geht mit **Astra fragen** an das lokale Modell. Es erhält die Auswahl, die Gruppierung nach Geschoss und Art, bis zu 32 Bauteile mit Maßen, die verfügbaren Stände, PDF-Seitenzahl, Schnitte und bis zu vier letzte Gesprächsschritte. Bei mehrdeutiger Zuordnung im selben Feld präzisieren. Die Ansicht kann einzelne Objekte oder Gruppen vergleichen, zeigen, isolieren oder ausblenden, einen Grundriss oder eine PDF-Seite öffnen, in X, Y oder Z schneiden und die Sichtbarkeit zurücksetzen. Der Vergleich zählt die Unterschiede aus den Quelldaten. Bei mehr als 128 Gruppen oder großen Beständen das gesuchte Bauteil vor der Frage auswählen. Die Zuordnung und Maße in der Vorschau prüfen. Korrekturen als Folgefrage formulieren. Übernahme und Rücknahme bleiben eigene Schritte. Ein Quellenwechsel leert das Gespräch. Es wird nicht in Ansichten gespeichert.

Für eine Rückgabe in PLAN unter **Baustelle → Fachmodule** den Auftrag erteilen. In VIEW die zugehörige Datei in B oder als einzigen Stand öffnen und **Aktiven Auftrag aus PLAN verknüpfen** wählen. Nach der Prüfung unter **Details** den PLAN-Entwurf lokal ausgeben. Die Ausgabe verschickt nichts und verändert die Quelle nicht.

## Mit einem PLAN-Projekt arbeiten

Für den separaten PLAN-Grundriss über **Öffnen → PLAN-Datei** eine .kplan-Datei im Format 2 wählen. Für räumliche Ansichten und den Vergleich im Startbereich **A öffnen** verwenden. Beim Projektwechsel wird der gespeicherte Modellstand geprüft. In der Objektliste kannst du nach Art oder Kennung filtern, im Grundriss das Geschoss wechseln, zoomen und Bauteile auswählen. Unter **Projektstand** findest du „Modellinhalt nach Geschoss“. Ein Klick auf den Geschossnamen öffnet die entsprechende Ebene.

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

1. Über **A öffnen** den älteren und über **B öffnen** den neueren Stand desselben Projekts wählen. Nach dem ersten Öffnen liegen die weiteren Dateibefehle unter **Dateien öffnen, verknüpfen und sichern**. Beide Stände müssen dasselbe Format haben. Ergänze bei Bedarf den PDF-Plan vor der Arbeit am Blick. Beim Wechsel der Quellen beginnt eine neue Ansicht. Unter Linux zuvor jeweils den Dateipfad eintragen.
2. Nach Geschoss, Kennung oder Änderungsstatus filtern. Eine Zeile wählt das Bauteil. Eine angeklickte Kante zeigt ihre räumliche Länge rechts unter Auswahl. Ziehen verschiebt die Ansicht. Rechts ziehen dreht das Modell. Neigung, Zoom und Schnitte in X, Y und Z bestimmen den Blick. Unter **Eigenschaften und Korrekturen** lassen sich fehlende Maße lokal ergänzen. **Kantenmaß merken** hält den Beleg fest. Die aufklappbaren Quellen enthalten Importhinweise und Prüfwerte.
3. Für ein Objekt aus B rechts bei Astra den Vergleich vorbereiten, korrigieren und übernehmen. Bei neuer Kennung den passenden entfallenen Eintrag aus A ausdrücklich wählen. Strg+Z nimmt einen Schritt zurück. Auf schmalen Fenstern liegen Auswahl und Astra unter Details.
4. Im PDF **Referenz** wählen, die bekannte Länge in Metern eingeben und beide Endpunkte anklicken. Danach unter **Messen** zwei Punkte wählen. Jede Seite hat ihre eigene Referenz und Drehung.
5. Unter **Gespeicherte Blicke und Maßbelege** einzelne Blicke benennen und die Übergabe kommentieren. **Ansicht sichern** schreibt eine neue JSON-Datei ohne Modelle. Zum Wiederöffnen die Originale in denselben Plätzen zuordnen und **Ansicht laden** wählen. Geänderte Dateien sperren das Laden. **Quellen schließen** ist nach dem Sichern oder Zurücksetzen möglich.

Details zu [Importprofil und Grenzen](docs/Anbindung.md) sowie zur [gemeinsamen Übergabe](docs/Koordination.md).

Die [Entwicklungsanleitung](docs/Entwicklung.md) beschreibt die Codebereiche, den optionalen Windows-Build und die Testdaten. [Design.html](docs/Design.html) nach dem Klonen direkt im Browser öffnen. Die Galerie enthält den laufenden Arbeitsplatz und 2 Entwurfsansichten. Die Anzeige auf GitHub funktioniert über [Design.md](docs/Design.md).

## Freigegebene PLAN-Ausgaben über CDE öffnen

1. Im Bereich **Modelle und Pläne** den Abschnitt **CDE · Freigegebene Ausgaben und Verweise** öffnen. Eigene Dienstadresse und persönlichen Schlüssel eintragen. Der lokale Standard ist `http://127.0.0.1:8971`. Für entfernte Dienste HTTPS verwenden. Der Client braucht curl und die persönliche Schlüsselschnittstelle des Projektdienstes.
2. **Projekte abrufen**, Projekt und Zweck wählen, anschließend **Register lesen**. Ein aus CDE heruntergeladener **VIEW-Beleg** lässt sich dem Eintrag zuordnen. Original und Beleg werden beim Abruf geprüft.
3. Eine ältere Freigabe bei vorhandener Leseberechtigung als A öffnen. Den aktuell gültigen Stand als B und bei Bedarf den aktuellen PDF-Plan ergänzen. Unter **Quellen** stehen Plan, Revision, PLAN-Bezug und Prüfwerte. **Rechte und Stand prüfen** aktualisiert die Anzeige.
4. Zum Weitergeben den Blick einstellen, Notiz und Maße prüfen und den genauen CDE-Anzeigenamen der Zielperson eintragen. **Verweis lokal ausgeben** erzeugt eine neue JSON-Datei. Sie enthält nur den aktuellen Blick, seine Angaben und die Quellenverweise. Die Datei enthält weder Zugangsschlüssel noch Originale. Die verantwortliche Person entscheidet getrennt über eine Weitergabe.
5. Die Zielperson trägt die ihr bekannte Dienstadresse und ihren eigenen Schlüssel ein und wählt **Verweis mit eigenem Zugang öffnen**. VIEW prüft Anzeigename und Zugriffsrechte, lädt die referenzierten Originale erneut und öffnet die Ansicht erst nach vollständiger Prüfung.

Die Verweisdatei ist lesbarer Klartext. Notizen und Maße können vertraulich sein. Der Abgleich des Anzeigenamens dient der Zuordnung. Zugriffsrechte vergibt ausschließlich CDE. Für gemischte lokale und CDE-Quellen die normale Ansicht sichern und die Quellen beim Wiederöffnen einzeln zuordnen.

## Direkt öffnen

```sh
kionov-view --a Alt.ifc --b Neu.ifc --pdf Plan.pdf
kionov-view --a Alt.ifc --b Neu.ifc --pdf Plan.pdf --ansicht Blick.json
kionov-view --a Projekt.kplan --auftrag Auftrag.json
```

Mit `--check` prüft derselbe Aufruf die Dateien ohne Fenster. Ohne Eingabedatei bezieht sich `--check` auf das eingebaute Beispiel.

## Lizenz

Für den [Quellcode von KIONOV.view](https://github.com/KION-OV/view) gilt die [GNU Affero General Public License](LICENSE) ausschließlich in Version 3 (`AGPL-3.0-only`). Die [gemeinsame 3D-Engine](https://github.com/KION-OV/ansicht3d) verwendet [dieselbe Lizenz](module/ansicht3d/LICENSE).

Für die mitgelieferten Schriften [Inter](assets/Inter-Lizenz.txt) und [Montserrat](assets/Montserrat-Lizenz.txt) sowie die [Lucide-Symbole](assets/Lucide-Lizenz.txt) gelten die jeweils verlinkten Lizenzen. Weitere Abhängigkeiten behalten ihre eigenen Lizenzen.
