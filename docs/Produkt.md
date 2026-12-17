# KIONOV.view · Plan- und Modellansicht

[Start](../README.md) · [PLAN und Astra](Anbindung.md) · [Ansichten](Design.md) · [Übergabe](../beispiele/uebergabe.json) · [Arbeitspakete](Arbeitspakete.md)

Interner Entwicklungsentwurf · 17.12.2026 · Die Bilder zeigen beabsichtigte Arbeitsschritte mit Beispieldaten.

> Dieses Dokument beschreibt das Produktziel. Den heute ausführbaren Umfang und die Grenzen der Entwicklungsversion zeigt die [Startanleitung](../README.md).

## Ziel und Nutzer

Zwei IFC-Ausgaben aus KIONOV.plan und einen ergänzenden PDF-Plan lokal öffnen, ein Bauteil über beide Stände verfolgen und eine reproduzierbare Ansicht an die nächste Person übergeben.

Bauherrschaft, Handwerk und Planung öffnen eine Lieferung ohne Autorensoftware. Lesende dürfen persönliche Schnitte und Messungen speichern. Eine Freigabe zum Teilen ist ein separates Projektprivileg.

## Entwurfsansicht

![Schnitt durch den Erweiterungsbau mit türkis markiertem Fenster F-21 und dem Breitenvergleich von 1,20 auf 1,50 Meter.](Bilder/KIONOV.view.webp)

## Erste fachlich nutzbare Version

Den Stand aus PLAN direkt öffnen. Freigegebene PLAN-Ausgaben lassen sich auch lokal ohne Konto oder lesend über CDE aufrufen. Für die erste Version ein klar benanntes IFC4-Teilprofil für Geschosse, Wände, Öffnungen und Fenster sowie PDF-Seiten. Jede ausgelassene Geometrie im Importbericht nennen. DWG und Punktwolken erst nach eigenen Importtests bewerben.

## Daten aus KIONOV.plan

### Übernehmen

3D-Geometrie, Schnitte, Pläne, Räume, Bauteilkennungen, Eigenschaften und Vergleichsrevisionen.

### Fachdaten ergänzen

VIEW ergänzt lesende Ansichten und lokale Messungen. Für externe Partner bleiben freigegebene PLAN-Ausgaben als PDF und IFC ein zweiter Einstieg.

### Neue PLAN-Revision prüfen

Geänderte Objekte im gespeicherten Blick hervorheben. Bei fehlender eindeutiger Zuordnung keine Messung still auf die neue Geometrie legen.

### An PLAN zurückgeben

Standpunkt, markierte Objekte und Maßbelege, keine Modelländerungen.

Der Einstieg bindet modelView an die PLAN-Revision. Die aktive Auswahl (F-21, A-03) ist der Startpunkt der Ansicht. Den inhaltlichen Umfang legt der Fachauftrag fest. Der Quelldatensatz bleibt unverändert. Eine bestätigte Rückgabe erzeugt eine eigene PLAN-Operation.

## Gemeinsame Arbeit mit Astra

> Zeig mir, was sich bei F-21 seit B geändert hat.

Astra löst F-21 über die ausgewählte Revision auf. Erst die eindeutige Objektidentität erlaubt den Vergleich. Merkmale wie Typ, Lage und Größe dienen bei geänderter Kennung als Vorschlag. Astra stellt Kamera und Schnitt ein, markiert die veränderte Eigenschaft und speichert eine eigene Ansicht.

### Korrektur im laufenden Auftrag

Eine manuell verstellte Kamera bleibt nach einem verspäteten Auftrag erhalten. Der neue Blick wird separat angeboten. Wer F-21 einer anderen Kennung zuordnet, kann nur diese Zuordnung und davon abhängige Vergleiche zurücknehmen.

### Arbeitsstände und Entscheidungsrechte

Eingelesen → interpretierbar oder unvollständig → Objekt zugeordnet → Standpunkt gespeichert → optional geteilt. Ein Standpunkt bleibt auf die ursprünglichen Dateihashes gebunden.

Auswahl und Vorschau funktionieren auch per Tastatur und ohne Sprachdienst. Astra meldet den Abschluss erst nach Rückgabe des Fachwerkzeugs. Abbruch, Konflikt, Fehler und gesperrte Ausgabe sind getrennte Zustände. Für Rechte, Freigaben, Rücknahme und Modellwechsel gilt der [gemeinsame Vertrag](Anbindung.md).

## Fachobjekte und Schnittstellen

| Objekt | Vorgeschlagene Felder |
|---|---|
| Source | hash, format, schema, units, origin, revision, warnings |
| ElementRef | sourceHash, globalId, class, placement, propertyPaths |
| Viewpoint | id, sources, camera, cutPlanes, visible, selected, clippingUnits |
| Measurement | ref, anchorA, anchorB, result, unit, calibration, precision |

compareElement(oldHash, newHash, ref, fields) → matches, values, evidence. saveViewpoint erzeugt einen lokalen Datensatz. Freigabe über CDE übermittelt nur Verweise und die Ansicht. Beim Empfänger braucht jede Quelle eine eigene Zugriffsprüfung.

## Umsetzungsreihenfolge und Abnahme

### VIEW-01 · Dateien und Koordinaten

IFC-Struktur und PDF-Katalog im Hintergrund lesen. Einheiten, Weltursprung und lokale Darstellungsverschiebung speichern.

**Abnahmetest**

Eine Testkante von 3 m misst bei Eingabe in Metern und Millimetern jeweils 3 m. Ein nicht unterstützter Körper erscheint in der Warnliste.

### VIEW-02 · Objekt und Schnitt

Auswahl über Objektkennung und Modellbaum koppeln. Kamera, Geschoss, Schnittebenen und verdeckte Bauteile sichern.

**Abnahmetest**

Nach Schließen und Öffnen erscheint F-21 im selben Schnitt. Eine Datei mit gleichem Namen und anderem Hash verhindert das stille Wiederherstellen.

### VIEW-03 · Maß und Kalibrierung

An Modellkanten einrasten. Bei PDF pro Seite die bekannte Referenzstrecke inklusive Drehung ablegen.

**Abnahmetest**

Ohne Kalibrierung gibt es kein metrisches PDF-Maß. Nach Kalibrierung einer 4-m-Strecke misst deren Hälfte 2 m.

### VIEW-04 · Astra-Vergleich

Alte und neue Breite aus derselben fachlichen Eigenschaft lesen. Brüstung und Höhe getrennt vergleichen.

**Abnahmetest**

1,20 auf 1,50 m bei 2,00 m Höhe ergibt +0,60 m² rechteckige Öffnungsfläche. Zwei passende Kandidaten stoppen die Zuordnung.

### VIEW-05 · Weitergabe

Lokales Ansichtspaket ohne automatische Modellduplikate erzeugen und mit identischen Quelldateien neu laden.

**Abnahmetest**

Ein zweiter Rechner zeigt den gespeicherten Blick. Ohne Quelle ist deren Zuordnung erforderlich. Die Originaldateien bleiben bytegleich.

## Ansichten und Agentenaufträge

Die Bilder sind Zielbilder. Der erste Lieferumfang ist oben abgegrenzt. Auch spätere Funktionen sind hier visualisiert.

### [Schnitt im IFC-Modell](Bilder/KIONOV.view.webp)

**Fenster F-21** · 1. OG · Südfassade · Ausgewählt

> Zeig mir, was sich bei F-21 seit B geändert hat.

Ich habe beide Stände überlagert und den Blick auf F-21 gespeichert. Die Öffnung ist 30 cm breiter. Die Brüstung liegt auf gleicher Höhe.

Nächste Handlung im Entwurf ist „Vergleich öffnen“.

### [Im PDF messen](Bilder/KIONOV.view-plan.webp)

**Messung M-07** · Raum 0.02 · Breite · Kalibriert

> Kalibriere den Plan an der 6-Meter-Achse und miss die Breite von Raum 0.02.

Ich habe die bestätigte Referenz auf Seite 1 verwendet. Zwischen den gewählten Innenkanten messe ich 4,20 m. Die anderen Seiten sind noch unkalibriert.

Nächste Handlung im Entwurf ist „Referenz kontrollieren“.

## Pilot und Ausbau

**Im Pilot messen**

Zeit bis zum auffindbaren Fenster und Anteil wiederherstellbarer Ansichten. Vor dem Pilot mit mindestens einem fremden IFC-Export und einem gedrehten PDF prüfen.

**Grenzen**

Keine Geometrieänderung am Ursprungsmodell, keine ungeprüfte Gleichsetzung ähnlicher Fenster und keine Maße aus unkalibrierten Plänen.

**Weitere Entwicklung**

Große Modelle abschnittsweise laden, BCF-Standpunkte mit COORDINATE austauschen und den Viewer in CDE und SITE einbetten. Freigegebene Formatprofile und Leistungsgrenzen je Plattform dokumentieren.
