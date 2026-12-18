# VIEW im Browser

Die Zieladresse ist https://view.kionov.com/. DNS allein startet keinen Dienst. Für die Installation sind Zugriff auf den Zielhost, ein eigener OIDC-Client und ein CDE-Projektdienst erforderlich. Die Desktopanwendung bleibt für die rein lokale Arbeit verfügbar.

## Eigener Arbeitsplatz

Node.js 24, das gebaute Programm und Poppler mit pdfinfo und pdftoppm im Suchpfad verwenden. Für den lokalen Windows-Start im Repository nach dem Build in PowerShell ausführen.

```powershell
$env:VIEW_BIN = if ($env:CARGO_TARGET_DIR) { Join-Path $env:CARGO_TARGET_DIR 'debug\kionov-view.exe' } else { (Resolve-Path 'target\debug\kionov-view.exe').Path }
$env:VIEW_LOCAL='1'
node web/server.mjs
```

http://127.0.0.1:8980/ öffnen. Die lokale Variante bindet ausschließlich an Loopback, hat keine Anmeldung und keinen Zugriff auf CDE. Sie darf nicht nach außen weitergeleitet werden. Für Grat lässt sich die Marke mit /?grat ausblenden.

A und B lesen IFC4 oder KPLAN. Im Browser werden gewählte Dateien ausdrücklich an den jeweiligen VIEW-Server übertragen. Dieser schreibt je Import eine temporäre Kopie und entfernt sie nach dem Lesen. Auch beim PDF-Seitenwechsel wird die gewählte Datei erneut gelesen. Das Original bleibt unverändert. Lokale Ansichten als JSON herunterladen und auf dem zweiten Gerät mit den gleichen Originalen in denselben Plätzen wieder öffnen. Die Browserdatei kionov.view-web/1 ist ein eigener Ansichtsstand und kein PLAN-Auftrag. Für den Entwurfsrücklauf in PLAN weiterhin die Desktop-Anbindung verwenden.

Ziehen dreht, Umschalt und Ziehen verschiebt, das Mausrad zoomt. X, Y und Z begrenzen den sichtbaren Bereich in Projektmetern. Ein leeres Feld entfernt den Achsenschnitt. Für eine schräge Ebene **Freier Schnitt** wählen, die drei Komponenten der Normalen und den vorzeichenbehafteten Abstand vom Projektursprung eingeben und **Anwenden** wählen. Die Auswertung nennt die normierte Richtung, die Konturen und bei zwei auswertbaren Ständen die Nettoänderung. Gesperrte Flächen haben keinen Differenzwert. Lokale PLAN-Profile lassen sich unter Auswahl mit **Profil lokal korrigieren** bearbeiten. Nach einer Änderung **Vorschau berechnen** wählen, die markierten Felder korrigieren und den Körper prüfen. **Übernehmen** aktualisiert die Ansicht. Lokale Varianten lassen sich mit der Ansicht herunterladen und über dieselben Quelldateien wieder öffnen. Beim Messen zwei sichtbare Kanten anklicken. Im PDF erst je Seite eine bekannte Referenzstrecke kalibrieren. Die Drehung lässt die Referenzpunkte im Blattbezug. Eine neue Kalibrierung berechnet bestehende Maße auf der Seite neu. Strg+K öffnet die Suche, Esc bricht die Werkzeugwahl ab. Die Rücknahme gilt innerhalb der aktuellen Quellenbelegung.

## Betrieb unter der eigenen Domain

1. Auf einem Linux-Buildhost mit der Rust-Werkzeugkette und den Desktop-Bibliotheken `cargo build --release --locked` ausführen. Die ausführbare Datei kionov-view, web/ und assets/ unter /opt/kionov-view bereitstellen. Auf dem Host Node.js 24, Poppler und für Astra curl installieren. Die Lesefunktion --web benötigt keine grafische Sitzung.
2. Die CDE-Verantwortlichen richten für VIEW eine eigene Instanz ihres persönlichen Gateways mit CDE_DOMAIN=view.kionov.com, CDE_STAGE=production und z. B. CDE_CLIENT_ID=kionov-cde-web-view ein. Exakte Rücksprungadresse https://view.kionov.com/callback registrieren. Die Gateway-Instanz braucht ihren eigenen Netzwerkbereich mit lokalem Zugriff auf den CDE-Projektdienst unter 127.0.0.1:8971 und lauscht auf 127.0.0.1:8972. Falls der CDE-Hauptdienst auf demselben Rechner läuft, Ports über getrennte Dienste bzw. einen lokalen Tunnel zuordnen. VIEW_GATE_PORT wählt den lokalen Port. Auch die Identitätsroute in web/Caddyfile entsprechend setzen. Schlüssel verbleiben beim Gateway. Niemals das Sitzungscookie einer anderen Subdomain kopieren.
3. web/view.service als systemd-Unit installieren, neu laden und starten. VIEW_LOCAL muss im Serverbetrieb fehlen. In /etc/kionov-view/environment optional VIEW_SHARERS als kommagetrennte Liste aus Projektzahl, Doppelpunkt und persönlicher 64-stelliger Kennung eintragen. Das Projektprivileg ist standardmäßig aus. Nach Änderungen den Dienst neu starten. Optional KIONOV_LLM_PORT und KIONOV_LLM_MODEL für einen ausschließlich auf dem Host betriebenen OpenAI-kompatiblen Modellserver mit JSON-Schema setzen. Das Modell erhält erst auf Anforderung die Frage und eine Auswahl aus bis zu 32 Bauteilen samt Gruppen und den letzten vier Gesprächsschritten. Ohne Modell bleiben der lokale Vergleich und manuelle Werkzeuge verfügbar.
4. DNS auf den Reverse Proxy richten, HTTPS bereitstellen und web/Caddyfile einbinden. Nur den Proxy öffentlich zugänglich machen. Nutzdaten, Cookies und OIDC-Callback-Parameter von Protokollen ausschließen. Für Konvertierungen Ressourcen und Laufzeit des Dienstes begrenzen. Eingangsgröße höchstens 100 MB, höchstens drei gleichzeitige Leser und 90 Sekunden je Leseprozess, bis zu 310 Sekunden für eine Modellanfrage. Den Zustandspfad und temporäre Verzeichnisse vor anderen Benutzern schützen. Nach einem Prozessabbruch temporäre Reste prüfen.

## Direkt aus CDE öffnen

Am CDE-Hauptgateway CDE_VIEW_ORIGIN auf https://view.kionov.com setzen. „In VIEW öffnen“ verwendet den mitgelieferten Browseradapter und erwartet einen Aufruf von https://cde.kionov.com mit dem Fragment #cde. Die Fensterkommunikation über postMessage muss erlaubt bleiben. Der Kurzzeitzugang bleibt im Browser und wird ausschließlich an CDE übermittelt. Für die Verarbeitung auf dem VIEW-Server ist zusätzlich die persönliche VIEW-Sitzung erforderlich. Bei Bedarf die Anmeldung im zweiten Tab abschließen und im ersten „Anmeldung prüfen“ wählen.

Im delegierten Fenster ist die Auswahl auf die Schnittmenge der aktuellen Freigaben für Projekt und Zweck und der eigenen VIEW-Rechte beschränkt. Der Browser prüft den Dateihash und übergibt die gewählte Datei an VIEW. Trennen, Entzug, fehlende Bestätigung oder Ablauf nach höchstens 15 Minuten räumen die Arbeitsfläche. Historische Vergleiche und empfangene Ansichten über den regulären Einstieg ohne #cde öffnen.

## Kontrollierter Austausch

Konto zeigt die persönliche Kennung. Mit CDE eine Freigabe und den Zweck auswählen. Nur A darf einen historischen, weiterhin zugänglichen Stand zeigen. B und PDF müssen aktuell sein. Bei reinem CDE-Bezug wird eine benannte Ansicht 30 Tage in SQLite gespeichert. Sie enthält Referenzen und Ansichtsparameter. Für die gezielte Weitergabe eine persönliche Kennung eintragen und separat bestätigen. Das Gegenüber öffnet die Ansicht unter Konto und braucht selbst die Leserechte. Es erfolgt keine Nachricht und keine CDE-Publikation. Der Eigentümer kann den Eintrag widerrufen. Neue Abrufe prüfen den Eintrag und die persönlichen Rechte, offene Browser prüfen bei Fokus und alle 15 Sekunden. Hintergrundtabs können verzögert reagieren. Bereits gesehene oder kopierte Informationen kann ein Widerruf nicht zurückholen. Abgelaufene Einträge sind gesperrt und werden beim nächsten Aufruf der Übersicht gelöscht.

## Grenzen

Der Modellleser verarbeitet das dokumentierte STEP-Profil. Für komplexe Körper wird IFC-Lite 33 mit seinen Geometriegrenzen verwendet. Warnungen vor der Nutzung von Maßen prüfen. Der Browser zeichnet per CPU und vergleicht Objekt- und Netzdaten. Bei Änderungen der Schnittebenen überträgt er die Dreiecksnetze in Gruppen ausschließlich an den eigenen VIEW-Dienst. Dieser verwendet denselben [Schnittkern](../README.md#schnittflächen-messen) wie der Desktop. Je Anfrage gelten 100 MB. Auch ein einzelnes Bauteil muss unter diese Grenze passen. Schnittkonturen sind im Browser als Messkanten verfügbar. Unterschiedliche Tessellierung kann als Änderung erscheinen. Eine abweichende Kartenreferenz wird nicht automatisch umgerechnet. Browser und Desktop tauschen derzeit keine Ansichtsdateien untereinander aus. Der lokale Start prüft keine produktive Identität, DNS-Konfiguration oder TLS-Kette.


## Integrationsprüfung

Mit Playwright und Chromium im lokalen Testumfeld sowie VIEW_BIN auf dem gebauten Programm führt `node web/test/browser.cjs` den Vergleich und den Widerruf in zwei getrennten Browserkontexten aus. Mit gesetztem KIONOV_LLM_PORT fragt der Test zusätzlich das echte lokale Modell zu zwei synthetischen Fensterständen. Der Test nutzt ein isoliertes Gateway mit synthetischen Identitäten und keine externen Dienste. Für den produktiven Anschluss separat die beiden OIDC-Sitzungen, die Übergabe aus CDE und den tatsächlichen Entzug prüfen.
