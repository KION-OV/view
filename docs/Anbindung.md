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

Die lokalen Regeln des Beispiels stehen in [fach.rs](../src/fach.rs). Die [lokale KI](../src/view/astra.rs) bereitet ausschließlich Ansichtsaktionen vor. Sie kann weder Dateien schreiben noch eine Freigabe erteilen.

## Lokaler Vergleich und Ansichtspaket

Der Bereich **Modelle und Pläne** führt eine eigene Quellenauswahl. Er lädt keine Daten aus dem Startbeispiel. A und B werden je Projekt über PLAN-Token oder IFC-GlobalId verglichen. Gleiche Kennungen mit anderer Art erlauben keinen automatischen Maßvergleich. Die Statusfilter zeigen den ursprünglichen Kennungsvergleich. Eine manuelle Paarung gilt für den Astra-Vergleich. PLAN vergleicht auch die gespeicherten Objektbytes. Rein redaktionelle Änderungen der Serialisierung können deshalb als Änderung erscheinen. IFC vergleicht nur die übernommenen Eigenschaften und Kanten.

- PLAN-Format 2 liefert Zeichenobjekte, Maße und je nach Projekt Geschossdaten. VIEW übernimmt Wanddicke, Höhe, Öffnungslänge, Brüstung, Höhenbezug und Geschossaufbau. Der Geschossabstand folgt aus lichter Höhe und Rohdecke samt Aufbau der nächsten Etage. Bei unvollständigen Körpermaßen erscheint die Zeichenstrecke mit Hinweis. Fenster und Türen sind vereinfachte Volumenkörper. Die detaillierte Rahmengeometrie kommt aus dem IFC-Export.
- IFC4 STEP mit einem Projekt und SI-Längeneinheit m oder mm. Die Geometrie umfasst Blöcke, Polylinien, Extrusionen von Rechtecken und polygonalen Profilen mit Innenringen sowie triangulierte Flächen mit direkten Indizes. Öffnungen in rechteckigen Wänden werden bei achsparallelen, durchgehenden, nicht überlappenden Rechteckausschnitten im lokalen Wandbezug abgezogen. Öffnungskörper werden nur bei Auswahl gezeigt. Komplexe boolesche Operationen, gemappte Körper, beliebige Kurven und allgemeine BReps gehören nicht zum Profil. Hinweise je Quelle prüfen.
- Der Renderer projiziert die Flächen orthografisch und prüft die Tiefe je Bildpunkt. Schnittgrenzen beschneiden Dreiecke und Linien. Die Anschnittflächen sind offen. Die ockerfarbene Überlagerung zeigt die Kanten aus A. Ein Kantenmaß bleibt die volle Länge der Quellkante. Fenstermaße kommen aus OverallWidth und OverallHeight, die Brüstung aus eindeutigem SillHeight mit IFCLENGTHMEASURE. Manuelle Maße wirken nur auf den Vergleich. Sie bleiben im Blick von den Quelldaten unterscheidbar.
- Lokale Placements werden verkettet. Punkte und Kanten bleiben in Projektkoordinaten in Metern. Die Kameraverschiebung wirkt erst bei der Projektion. Für den Abgleich mit COORDINATE eine STEP-Nummer wie #12 ins Suchfeld eingeben und die Quelle aufklappen. COORDINATE verwendet Millimeter. Bei IFCMAPCONVERSION zeigt VIEW zusätzlich die transformierten Koordinaten an. Unterschiedliche Bezugssysteme werden nicht automatisch registriert.
- Poppler liefert Katalog und gerasterte Einzelseite. Die Messpunkte beziehen sich auf die lange Seitenkante. Die Streckenmessung verwendet das Verhältnis zur Referenz. Sie setzt einen einheitlichen Maßstab der Seite voraus. Abbrechen verwirft das Ergebnis eines Hintergrundauftrags. Ein gestarteter Leseprozess kann lokal zu Ende laufen.
- Das Format kionov.view/1 speichert Quellenmerkmale und SHA-256, Auswahl, Kamera, Z-Schnitt, verborgene Objekte, Kantenverweis, manuelle Zuordnungen und PDF-Messpunkte. Für die Wiederherstellung werden die identischen Dateien mit identischen Prüfwerten benötigt. Das Paket enthält keine Modellkopien. Rückgängig wirkt im laufenden Arbeitsplatz. Bereits exportierte Dateien bleiben bestehen.

## PLAN-Auftrag im Vergleich

Der [Registeradapter](../src/planauftrag.rs) liest nur nach ausdrücklicher Auswahl den Auftrag des persönlichen Betriebssystemkontos. Maßgeblich sind Projekt, Revisionsbezeichnung und interner Revisionsprüfwert der erneut geprüften KPLAN-Datei. Der aktive Registereintrag liefert Modell, Vorgang und Fokus. Ein leerer Fokus bei modelView lässt die Bauteilauswahl offen. Eine vorgegebene Auswahl muss sich im aktuellen Modell auflösen lassen. Bei zwei Ständen ist B maßgeblich.

**PLAN-Auftrag** kann auch eine direkte JSON-Anforderung öffnen, wenn sie mit dem Registereintrag oder den expliziten Übergabefeldern in book.meta übereinstimmt. Die synthetische Beispieldatei mit fixtureOnly ist kein produktiver Auftrag. Vor der Ausgabe prüft VIEW die Quelle erneut und gleicht den gebundenen Auftrag mit dem aktuellen Register ab. Änderungen und Widerruf sperren die PLAN-Ausgabe. Lokales Arbeiten bleibt möglich.

**PLAN-Entwurf lokal ausgeben** erzeugt request und result, viewpoint.created, baseRevision, undoRef und ein payload mit Ansicht, Quellenbezügen und Maßbelegen. Die Originaldateien bleiben unverändert. Berechtigungen für eine Übernahme, Freigabe oder Publikation entstehen daraus nicht. Eine CDE-Anmeldung und die verbindliche Übernahme in PLAN sind keine Funktionen des lokalen Viewers.
