# KIONOV.plan und Astra in KIONOV.view

## Im aktuellen Programm

Der lokale Leser öffnet einen gespeicherten Stand im SQLite-Format 2. Die Verbindung ist schreibgeschützt. Header, Schema, Revision und SHA-256-Prüfwerte der Daten werden geprüft. Die Objektverweise müssen mit den Ebenen und den zugehörigen Wänden übereinstimmen. Ein fremdes Format, eine unvollständige Zuordnung oder beschädigte Prüfdaten führen zu einer Fehlermeldung. Der bisher geöffnete Stand bleibt verfügbar.

Je Ebene zeigt die Fachansicht „Modellinhalt nach Geschoss“. Grundlage sind die übernommenen Zeichenobjekte. Grundriss mit den gelesenen Zeichenobjekten. Die Anzeige macht keine Annahmen zu unbekannten fachlichen Eigenschaften.

Der Arbeitsentwurf im Format `kionov.fach/1` enthält Modul, Projekt, Revision, Prüfwert und Bearbeitungszustand. Ein anderer Quellstand wird beim Laden abgewiesen. Speichern verwendet einen neuen Namen und prüft das Ergebnis durch Wiederlesen. Die Quelle bleibt unverändert. Zwischenstände sind lokal. Eine Serververbindung ist nicht erforderlich.

## Vorgeschlagene Übergabe

Die beiden eingecheckten JSON-Dateien enthalten ein synthetisches Modell und die erwartete Übergabe für dieses Modul. Sie sind Entwicklungsbeispiele und keine direkt in PLAN zu öffnenden Projektdateien.

- [Synthetischer Quellstand P27](../beispiele/PLAN-P27.json)
- [Auftrag und erwartetes Ergebnis](../beispiele/uebergabe.json)
- Modulkennung view im Vertrag kionov.plan-handoff/1
- Fachaktion compareElement mit Fokus auf F-21, A-03

### Daten aus PLAN

3D-Geometrie, Schnitte, Pläne, Räume, Bauteilkennungen, Eigenschaften und Vergleichsrevisionen.

### Fachdaten ergänzen

VIEW ergänzt lesende Ansichten und lokale Messungen. Für externe Partner bleiben freigegebene PLAN-Ausgaben als PDF und IFC ein zweiter Einstieg.

### Bei neuer Revision

Geänderte Objekte im gespeicherten Blick hervorheben. Bei fehlender eindeutiger Zuordnung keine Messung still auf die neue Geometrie legen.

### Rückgabe an PLAN

Standpunkt, markierte Objekte und Maßbelege, keine Modelländerungen.

## Astra anbinden

1. Für den gewählten Bereich nur zulässige Daten aus dem bestätigten Quellstand lesen. Den Umfang und fehlende Werte sichtbar machen.
2. Einen typisierten Auftrag mit Projekt, Revision, Prüfwert und eindeutiger Vorgangskennung erstellen. Den Auftrag fachlich validieren, bevor ein Werkzeug läuft.
3. Das Werkzeug erzeugt einen Entwurf mit Quellen und Annahmen. Änderungen am Quellstand während des Laufs führen zu einem sichtbaren Konflikt.
4. Betroffene Objekte markieren, die vorgeschlagene Änderung erklären und Korrekturen zulassen. Übernehmen und Rücknahme protokollieren.
5. Nur eine berechtigte Person entscheidet über die Weitergabe. Das Ergebnis muss erneut gegen den Ausgangsstand geprüft werden. Einen identischen Auftrag höchstens einmal anwenden.

Der aktuelle Astra-Bereich verwendet lokale Regeln aus [fach.rs](../src/fach.rs). Modellzugriff, KI-Dienst, Werkzeugberechtigungen und sicherer Rückkanal sind getrennte Entwicklungsaufgaben.

## Lokaler Vergleich und Ansichtspaket

Der Bereich **Modelle und Pläne** führt eine eigene Quellenauswahl. Er lädt keine Daten aus dem Startbeispiel. A und B werden je Projekt über PLAN-Token oder IFC-GlobalId verglichen. Gleiche Kennungen mit anderer Art erlauben keinen automatischen Maßvergleich. Die Statusfilter zeigen den ursprünglichen Kennungsvergleich. Eine manuelle Paarung gilt für den Astra-Vergleich. PLAN vergleicht auch die gespeicherten Objektbytes. Rein redaktionelle Änderungen der Serialisierung können deshalb als Änderung erscheinen. IFC vergleicht nur die übernommenen Eigenschaften und Kanten.

- PLAN-Format 2 liefert zweidimensionale Zeichenstrecken. Ihre Länge ist bei Fenstern und Türen das hier verwendete Öffnungsmaß. Z = 0 bezeichnet die Zeichenebene. Daraus folgt keine reale Geschosshöhe.
- IFC4 STEP unterstützt ein Projekt mit SI-Längeneinheit m oder mm, Geschosse, Wände, Öffnungen und Fenster. Das Kantenmodell verarbeitet IFCBLOCK, IFCPOLYLINE und Extrusionen von Rechtecken oder geschlossenen Polylinien. Die Ansicht zeigt keine gerenderten Flächen. Öffnungen werden separat angezeigt. Boolesche Abzüge, Georeferenzierung über IFCMAPCONVERSION, gemappte Körper und komplexe Profile sind nicht umgesetzt. Hinweise an der Quelle prüfen. Window-Maße stammen aus OverallWidth und OverallHeight. Als Brüstung gilt ausschließlich ein eindeutiges SillHeight als IFCLENGTHMEASURE in Projekteinheiten. Unbekannte Werte bleiben offen.
- Lokale Placements werden verkettet. Punkte und Kanten bleiben in Projektkoordinaten in Metern. Die Kameraverschiebung wirkt erst bei der Projektion. Für den Abgleich mit COORDINATE eine STEP-Nummer wie #12 ins Suchfeld eingeben und die Quelle aufklappen. COORDINATE verwendet Millimeter. Eine gemeinsame Registrierung voneinander abweichender Systeme ist nicht enthalten.
- Poppler liefert Katalog und gerasterte Einzelseite. Die Messpunkte beziehen sich auf die lange Seitenkante. Die Streckenmessung verwendet das Verhältnis zur Referenz. Sie setzt einen einheitlichen Maßstab der Seite voraus. Abbrechen verwirft das Ergebnis eines Hintergrundauftrags. Ein gestarteter Leseprozess kann lokal zu Ende laufen.
- Das Format kionov.view/1 speichert Quellenmerkmale und SHA-256, Auswahl, Kamera, Z-Schnitt, verborgene Objekte, Kantenverweis, manuelle Zuordnungen und PDF-Messpunkte. Für die Wiederherstellung werden die identischen Dateien einschließlich ihrer ursprünglichen Dateistämme benötigt. Das Paket enthält keine Modellkopien. Rückgängig wirkt im laufenden Arbeitsplatz. Bereits exportierte Dateien bleiben bestehen.

## PLAN-Auftrag im Vergleich

**PLAN-Auftrag** liest den direkten Auftrag nach dem [gemeinsamen Schema](plan-handoff-v1.schema.json). Der Auftrag bezieht sich auf B oder bei einem einzelnen Modell auf diesen Stand. Die App verlangt ein passendes Projekt, alle Fokuskennungen sowie explizite modelId, revisionId und snapshotHash im geprüften book.meta. Diese drei optionalen Felder sind eine lokale Vorbereitung für die Abstimmung mit PLAN. Fehlen sie, bleibt der lokale Vergleich möglich. Dateihash und interne Revision ersetzen sie nicht. Die Beispieldatei mit fixtureOnly ist kein produktiver Auftrag.

Bei passender Auswahl erzeugt **PLAN-Entwurf lokal ausgeben** eine neue Datei mit request und result, viewpoint.created, baseRevision, undoRef und dem Ansichtspaket als payload. Die Anwendung prüft die Quelldateien vor der Ausgabe erneut. Eine Rechteprüfung auf einem Server, die verbindliche Übernahme, ein dauerhaftes Vorgangsregister und der Widerruf bereits weitergegebener Dateien benötigen den gemeinsamen Rückkanal. Es gibt keine automatische Veröffentlichung oder Nachricht und keinen externen KI-Aufruf.
