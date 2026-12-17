# Arbeitspakete für KIONOV.view

Die folgenden Pakete beschreiben den geplanten Ausbau. Ein Paket bleibt offen, bis sein Abnahmekriterium an der integrierten Anwendung geprüft wurde.

## Zuerst umsetzen

Zwei PLAN-Stände über stabile Objektkennungen zusammenführen. Änderungen, entfallene Objekte und neue Bauteile getrennt darstellen. Danach den ersten IFC- und PDF-Öffnungstest ergänzen.

## VIEW-01 · Dateien und Koordinaten

IFC-Struktur und PDF-Katalog im Hintergrund lesen. Einheiten, Weltursprung und lokale Darstellungsverschiebung speichern.

**Abnahme**

Eine Testkante von 3 m misst bei Eingabe in Metern und Millimetern jeweils 3 m. Ein nicht unterstützter Körper erscheint in der Warnliste.

**Datenbezug**

PLAN · modelView

## VIEW-02 · Objekt und Schnitt

Auswahl über Objektkennung und Modellbaum koppeln. Kamera, Geschoss, Schnittebenen und verdeckte Bauteile sichern.

**Abnahme**

Nach Schließen und Öffnen erscheint F-21 im selben Schnitt. Eine Datei mit gleichem Namen und anderem Hash verhindert das stille Wiederherstellen.

**Datenbezug**

PLAN · modelView

## VIEW-03 · Maß und Kalibrierung

An Modellkanten einrasten. Bei PDF pro Seite die bekannte Referenzstrecke inklusive Drehung ablegen.

**Abnahme**

Ohne Kalibrierung gibt es kein metrisches PDF-Maß. Nach Kalibrierung einer 4-m-Strecke misst deren Hälfte 2 m.

**Datenbezug**

PLAN · modelView

## VIEW-04 · Astra-Vergleich

Alte und neue Breite aus derselben fachlichen Eigenschaft lesen. Brüstung und Höhe getrennt vergleichen.

**Abnahme**

1,20 auf 1,50 m bei 2,00 m Höhe ergibt +0,60 m² rechteckige Öffnungsfläche. Zwei passende Kandidaten stoppen die Zuordnung.

**Datenbezug**

PLAN · modelView

## VIEW-05 · Weitergabe

Lokales Ansichtspaket ohne automatische Modellduplikate erzeugen und mit identischen Quelldateien neu laden.

**Abnahme**

Ein zweiter Rechner zeigt den gespeicherten Blick. Ohne Quelle ist deren Zuordnung erforderlich. Die Originaldateien bleiben bytegleich.

**Datenbezug**

PLAN · modelView
