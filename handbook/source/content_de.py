"""Das FluxOS-Handbuch auf Deutsch. Die Blöcke stehen in allen Sprachen in derselben Reihenfolge (siehe make_handbook.py)."""

M = lambda s: f"<font face='Mono'>{s}</font>"  # noqa: E731
NB = " "  # geschütztes Leerzeichen (60 %, 4 GB)

META = {
    "lang": "de-DE",
    "file": "FluxOS-Handbuch-de.pdf",
    "title": "FluxOS-Handbuch",
    "subtitle": "Benutzerhandbuch",
    "tagline": "Ein Betriebssystem für die Hosentasche, das aus einem Ordner im Browser läuft",
    "status": "Stand: 15. Dezember 2026 · Office-Apps, PDF-Export, vier Sprachen, Download, Sicherung, Suche, verschlüsselter Tresor, Aufgaben, ZIP-Archive, Musik, E-Books, Passwörter, Nachrichten",
    "footer": "FluxOS — Benutzerhandbuch",
    "contents": "Inhalt",
    "figure": "Abbildung {n}: {text}",
}

DOC = [
    ("cover",),
    ("toc",),

    # --- 1. Einführung
    ("h1", "1. Was ist FluxOS?"),
    ("p", "FluxOS ist eine kleine, mobile Arbeitsumgebung: ein Ordner, den Sie auf einem USB-Stick, einer externen Festplatte "
          "oder der Festplatte eines beliebigen Computers aufbewahren und im Browser starten. FluxOS hat einen eigenen Desktop, "
          "eigene Fenster und Apps: eine Dateiverwaltung, einen Notizblock, einen Kalender, eine Bildbearbeitung, einen "
          "Rechner, eine Tabellenkalkulation, eine Textverarbeitung, eine Suche, eine Aufgabenliste, eine Archivverwaltung, einen Musikplayer, einen E-Book-Reader, einen Passwort-Manager und einen Nachrichtenleser. Es muss nichts installiert werden, und Ihre Arbeit "
          "bleibt im Ordner: Nehmen Sie den USB-Stick an einen anderen Computer mit und machen Sie dort weiter, wo Sie "
          "aufgehört haben."),
    ("p", "Die Apps laufen voneinander abgeschirmt: Sie erreichen nur das, wofür Sie ihnen eine Berechtigung gegeben haben, "
          "und Dateien gelangen nur dann auf Ihren Computer, wenn Sie es möchten (Download, Drucken)."),
    ("h2", "Was wird benötigt?"),
    ("bullets", [
        "<b>Chrome, Edge, Chromium</b> oder ein anderer Chromium-basierter Browser auf einem Desktop-PC oder Laptop. Diese "
        "Browser können einen Ordner zum Schreiben öffnen. In Brave muss das erst über eine experimentelle Einstellung "
        "eingeschaltet werden; in Firefox und Safari läuft FluxOS schreibgeschützt, Änderungen werden also nicht gespeichert.",
        f"Der <b>FluxOS-Ordner</b> selbst, mit der Datei {M('index.html')} darin.",
        "Eine Internetverbindung ist nicht nötig: FluxOS läuft vollständig aus dem Ordner.",
    ]),
    ("h2", "Was steht im Ordner?"),
    ("p", "Den Aufbau des Ordners müssen Sie normalerweise nicht kennen, aber es ist gut zu wissen, wo Ihre Dokumente liegen:"),
    ("keys", [
        ("files/", "Ihre <b>Dokumente</b>. In der App Dateien sehen Sie sie unter „Dokumente“. Hier liegen zum Beispiel die "
                   "Ordner <i>Jegyzetek</i> (Notizen) und <i>Képek</i> (Bilder) sowie <i>.lomtar</i> (der Papierkorb). "
                   "Diese Ordnernamen sind in allen Sprachen gleich."),
        ("data/", "Die eigenen Daten der Apps: die Termine des Kalenders, der Verlauf des Rechners usw."),
        ("apps/", "Die Apps. Eine neue App installieren Sie, indem Sie ihren Ordner hierher kopieren."),
        ("system/", "Systemdateien: Schriftarten, Ihre Einstellungen (Sprache, Größe der Oberfläche) und die erteilten "
                    "Berechtigungen."),
        ('vault/', 'Der verschlüsselte <b>Tresor</b> (falls Sie einen angelegt haben): Seine Dateien und ihre Namen sind verschlüsselt und ohne das Passwort nicht lesbar.'),
        ("index.html", "Damit wird FluxOS gestartet."),
    ]),
    ("note", "Für eine Sicherungskopie genügt es, den gesamten FluxOS-Ordner zu kopieren oder die Seite <b>Sicherung</b> der "
             "App Einstellungen zu verwenden (siehe Kapitel 6)."),
    ("pb",),

    # --- 2. Erste Schritte
    ("h1", "2. Erste Schritte"),
    ("p", f"1. Öffnen Sie die Datei {M('index.html')} im FluxOS-Ordner in Chrome, Edge oder Chromium (ziehen Sie sie zum "
          "Beispiel in das Browserfenster, oder doppelklicken Sie darauf, wenn dies Ihr Standardbrowser ist)."),
    ("p", f"2. Klicken Sie auf <b>Ordner öffnen</b> und wählen Sie den FluxOS-Ordner aus (den, der die {M('index.html')} enthält)."),
    ("p", "3. Der Browser fragt, ob FluxOS die Dateien im Ordner bearbeiten darf. Erlauben Sie es, sonst wird Ihre Arbeit "
          "nicht gespeichert."),
    ("shot", "host:start.png", "Der Startbildschirm", {"width": 10}),
    ("p", "Der Browser merkt sich den Ordner: Beim nächsten Start erscheint die Schaltfläche <b>Fortfahren: &lt;Ordnername&gt;</b>, "
          "sodass Sie ihn nicht erneut suchen müssen. Auf einem anderen Computer oder in einem anderen Browser müssen Sie ihn "
          "beim ersten Mal erneut auswählen."),
    ("note", "Mit <b>Schreibgeschützt öffnen</b> können Sie sich den Ordner ansehen, ohne etwas zu verändern. Die Taskleiste "
             "zeigt dann „Schreibgeschützt“ an, damit Sie wissen, dass Änderungen nicht auf die Festplatte geschrieben werden."),
    ("note", "<b>Unter Linux:</b> Unter Ubuntu wird Chromium meist als Snap-Paket installiert, das USB-Sticks standardmäßig "
             "nicht sieht. Wenn Ihr USB-Stick in der Ordnerauswahl nicht erscheint, führen Sie in einem Terminal diesen Befehl "
             f"aus: {M('sudo snap connect chromium:removable-media')}"),
    ("pb",),

    # --- 3. Desktop
    ("h1", "3. Desktop und Fenster"),
    ("shot", "host:desktop.png", "Der Desktop mit den Apps, unten die Taskleiste"),
    ("p", "Auf dem Desktop sehen Sie die Symbole der Apps, in Gruppen geordnet: Büro, Organisation, Dateien, Lesen und Medien, System. Eine App starten Sie mit einem <b>Doppelklick</b>. Jede App läuft "
          "in einem eigenen Fenster:"),
    ("bullets", [
        "Ein Fenster verschieben Sie an seiner <b>Titelleiste</b>; mit der <b>rechten unteren Ecke</b> ändern Sie seine Größe.",
        "Die Schaltfläche <b>–</b> in der Titelleiste blendet das Fenster aus (die App bleibt in der Taskleiste); <b>×</b> "
        "schließt es.",
        "In der <b>Taskleiste</b> hat jede laufende App eine Schaltfläche: Ein Klick holt das Fenster in den Vordergrund oder "
        "blendet es wieder ein, wenn es ausgeblendet war. Die FluxOS-Schaltfläche ganz links zeigt den Desktop.",
        "Rechts in der Taskleiste sehen Sie den <b>Speicherstatus</b> (zum Beispiel „Gespeichert“) und die <b>Uhr</b>.",
        "<b>Benachrichtigungen</b> der Apps (zum Beispiel eine Kalendererinnerung) erscheinen unten rechts; ein Klick darauf "
        "holt das Fenster der App hervor.",
    ]),
    ("h2", "Wenn eine App nicht reagiert"),
    ("p", "Wenn eine App hängt, bemerkt FluxOS das und fragt in ihrem Fenster, was geschehen soll: <b>Warten</b> oder "
          "<b>Schließen</b>. Die anderen Apps laufen ungestört weiter, denn jede läuft für sich."),
    ("h2", "Berechtigungen"),
    ("p", "Wenn eine App zum ersten Mal auf Ihre Dokumente oder Ihren Computer zugreifen will, bittet FluxOS Sie um Erlaubnis:"),
    ("shot", "host:permission.png", "Eine Berechtigungsanfrage beim ersten Start", {"width": 11}),
    ("keys", [
        ("Erlauben", "Die App erhält die Berechtigung, und FluxOS merkt sich das (es fragt nicht noch einmal)."),
        ("Nur dieses Mal", "Die App erhält sie nur für diese Sitzung."),
        ("Nein", "Die App erhält sie nicht. Sie startet trotzdem, kann aber nicht tun, wofür die Berechtigung nötig wäre."),
    ]),
    ("p", "Es gibt folgende Berechtigungen: Dokumente <i>lesen</i>, <i>lesen und ändern</i>, <i>verwalten</i> (einschließlich "
          "des Papierkorbs), <i>Einstellungen ändern</i> und <i>Sicherung</i> (beides fragt die App Einstellungen an) sowie "
          "<i>Dateien an den Computer übergeben</i> (Herunterladen, Öffnen und Drucken im Browser). Eine App, die das Internet "
          "nutzt (Nachrichten), fragt nicht beim Start, sondern für jede Website vor dem ersten Download."),
    ("h2", "Öffnen und Speichern, „Öffnen mit“"),
    ("p", "Die Apps verwenden die eigenen Öffnen- und Speichern-Dialoge von FluxOS, die den Ordner Dokumente zeigen. Wenn Sie "
          "in der App Dateien auf eine Datei doppelklicken, öffnet sie die zugehörige App; können mehrere Apps sie öffnen, fragt "
          "FluxOS, mit welcher, und merkt sich auf Wunsch Ihre Wahl."),
    ("cpb", 12),

    # --- 4. Apps
    ("h1", "4. Die Apps"),
    ("p", "Alle Apps sind ähnlich aufgebaut: oben die Werkzeugleiste, in der Mitte der Arbeitsbereich, unten eine Statusleiste, "
          "die meldet, was geschehen ist (zum Beispiel „Gespeichert: …“). Wenn Sie den Mauszeiger über eine Schaltfläche halten, "
          "erscheint eine kurze Erklärung. Die Tastenkürzel verwenden die <b>Strg</b>-Taste (in den Apps als „Ctrl“ "
          "angezeigt); auf dem Mac nehmen Sie stattdessen die <b>Befehlstaste</b> (Cmd)."),

    ("app", "Dateien", "Ihre Dokumente durchsuchen und ordnen: Ordner, Kopieren, Verschieben, Papierkorb, Vorschau."),
    ("shot", "app:files-preview.png", "Dateien: Listenansicht, rechts die Vorschau der ausgewählten Textdatei"),
    ("bullets", [
        "Links stehen die <b>Orte</b>: Dokumente und Papierkorb. Oben sehen Sie den Pfad des Ordners; <b>◀</b> geht zurück, "
        "<b>↑</b> eine Ebene nach oben.",
        "Ansicht <b>Liste</b> oder <b>Symbole</b>. In der Listenansicht sortieren Sie mit einem Klick auf die Spaltenüberschrift "
        "(Name, Größe, Änderungsdatum).",
        "Ein Element wählen Sie mit einem Klick aus, mehrere mit Strg+Klick. Ein Rechtsklick öffnet das Kontextmenü.",
        "<b>Neuer Ordner</b>, <b>Umbenennen</b>, <b>Kopieren</b> / <b>Ausschneiden</b> / <b>Einfügen</b>, "
        "<b>In den Papierkorb</b>.",
        "Gelöschte Elemente kommen in den <b>Papierkorb</b>; dort holt <b>Wiederherstellen</b> sie zurück, und "
        "<b>Papierkorb leeren…</b> löscht sie endgültig.",
        "<b>Dateien vom Computer hineinziehen:</b> Ziehen Sie Dateien und Ordner aus der Dateiverwaltung Ihres Computers in das "
        "Fenster; sie werden in den geöffneten Ordner kopiert. Gibt es bereits ein Element mit demselben Namen, erhält die "
        "Kopie den Zusatz „(2)“.",
        "<b>Vorschau:</b> Bei Texten und Bildern sehen Sie den Inhalt sofort rechts.",
        "<b>Herunterladen:</b> Der Browser speichert die ausgewählte Datei als Download auf dem Computer (meist im Ordner "
        "Downloads). Ein Ordner oder mehrere Elemente kommen als eine ZIP-Datei an.",
        "<b>Im Browser öffnen:</b> Eine PDF-, Bild- oder Textdatei öffnet sich in einem neuen Browser-Tab, wo Sie sie auch "
        "drucken können.",
        '<b>Als ZIP komprimieren</b> (Rechtsklick): packt die ausgewählten Dateien und Ordner in eine neue ZIP-Datei im selben Ordner. Ein Doppelklick auf eine ZIP-Datei öffnet sie in Archive.',
        '<b>Suchen:</b> Geben Sie oben rechts Wörter in das Suchfeld ein und drücken Sie die Eingabetaste; dann öffnet sich die App Suche (siehe unten).',
    ]),
    ("h3", "Der Download-Ordner des Computers"),
    ("p", "Unter den Orten finden Sie bei „Auf dem Computer“ den Eintrag <b>Downloads</b>: den Download-Ordner des Computers, "
          "in dem der Browser die aus dem Internet heruntergeladenen Dateien ablegt. Beim ersten Mal verbinden Sie ihn mit "
          "<b>Verbinden…</b>: FluxOS erklärt, was als Nächstes geschieht, und dann wählen Sie in der Ordnerauswahl des Browsers "
          "den Download-Ordner aus."),
    ("shot", "app:files-downloads.png", "Der verbundene Download-Ordner: Öffnen, Vorschau, Kopieren in die Dokumente"),
    ("bullets", [
        "Der Ordner ist <b>schreibgeschützt</b>: Sie können seine Dateien öffnen und ansehen und sie mit <b>Kopieren</b> "
        "(Strg+C) und anschließendem Einfügen (Strg+V) in einem Ordner unter Dokumente übernehmen. Löschen, Umbenennen oder "
        "Speichern ist darin nicht möglich.",
        "Er erscheint auch in den Öffnen-Dialogen der anderen Apps als zweiter Ort, sodass Sie zum Beispiel eine "
        "heruntergeladene .docx-Datei direkt in Dokument öffnen können.",
        "Mit <b>Trennen</b> vergisst FluxOS den Ordner; im Ordner selbst ändert sich nichts.",
        "Der Browser merkt sich den Ordner auf jedem Computer einzeln: Auf einem anderen Computer müssen Sie ihn erneut "
        "verbinden, und manchmal fragt der Browser auch auf demselben Computer noch einmal nach der Berechtigung.",
    ]),
    ("keys", [
        ("Eingabetaste / Doppelklick", "Öffnen (in einen Ordner wechseln oder eine Datei in der zugehörigen App öffnen)"),
        ("Rücktaste", "Eine Ebene nach oben"),
        ("Entf", "In den Papierkorb"),
        ("Strg+C / Strg+X / Strg+V", "Kopieren / Ausschneiden / Einfügen"),
        ("Strg+A", "Alles auswählen"),
    ]),

    ("h3", 'Der Tresor'),
    ("p", 'Am Ort <b>Tresor</b> können Sie vertrauliche Dateien verschlüsselt aufbewahren: sowohl ihren Inhalt als auch ihre Namen. Geht der USB-Stick verloren, ist der Tresor ohne das Passwort nicht lesbar. Legen Sie ihn zuerst mit <b>Tresor anlegen…</b> an: FluxOS fragt zweimal nach dem Passwort (mindestens 10 Zeichen; am besten ein Satz, den Sie sich gut merken können) und zeigt dann einen <b>Wiederherstellungscode</b> an. Schreiben Sie ihn auf oder drucken Sie ihn aus, und bewahren Sie ihn getrennt vom USB-Stick auf.'),
    ("shot", "app:files-vault.png", 'Der geöffnete Tresor in Dateien'),
    ("bullets", [
        '<b>Öffnen…</b>: Sie geben das Passwort im eigenen Fenster von FluxOS ein; Apps bekommen es nie zu sehen. Mit <b>Passwort vergessen…</b> öffnen Sie den Tresor mit dem Wiederherstellungscode und legen ein neues Passwort fest.',
        'Im geöffneten Tresor arbeiten Sie wie in den Dokumenten: Ordner, Umbenennen, Hinein- und Herauskopieren, Dateien vom Computer hineinziehen. Was Sie aus dem Tresor in die Dokumente kopieren, ist dort nicht mehr verschlüsselt.',
        '<b>Löschen…</b> ist im Tresor endgültig (nach einer Rückfrage): Der Tresor hat keinen Papierkorb, weil eine Kopie dort nicht verschlüsselt wäre.',
        'Andere Apps erreichen nur die Tresordatei, die Sie aus Dateien öffnen oder im Öffnen- bzw. Speichern-Dialog am Ort <b>Tresor</b> auswählen. Will eine App eine Datei im gesperrten Tresor verwenden, fragt FluxOS nach dem Passwort.',
        'Der Tresor wird gesperrt mit <b>Sperren</b>, über das Schloss in der Taskleiste, beim Schließen des FluxOS-Tabs und von selbst nach einer Weile ohne Nutzung (5, 10 oder 30 Minuten, auf der Seite <b>Tresor</b> der Einstellungen).',
        'Die Suche durchsucht den Tresor nicht.',
    ]),
    ("note", 'Der Tresor schützt seinen Inhalt vor jedem, der den USB-Stick findet oder kopiert. Er schützt nicht vor Schadsoftware, die auf dem Computer läuft, solange der Tresor geöffnet ist; lassen Sie ihn auf fremden Computern daher nur so lange offen wie nötig. Gehen Passwort und Wiederherstellungscode verloren, ist der Inhalt des Tresors endgültig verloren.'),

    ("app", 'Suche', 'Alle Dokumente durchsuchen, in ihren Namen und in ihrem Text. Lässt sich auch über das Suchfeld in Dateien starten.'),
    ("shot", "app:search.png", 'Suche: Treffer mit hervorgehobenem Text; Treffer im Namen zuerst'),
    ("bullets", [
        'Geben Sie die gesuchten Wörter ein; die Treffer werden schon während der Eingabe aktualisiert. Bei mehreren Wörtern muss jedes im Namen oder im Text der Datei vorkommen.',
        'Groß-/Kleinschreibung und Akzente spielen standardmäßig keine Rolle: „konyv“ findet auch „Könyvtári“. Mit <b>Genaue Übereinstimmung</b> werden beide beachtet.',
        'Text wird in .txt-, .md-, .csv-, .docx-, .odt-, .xlsx- und .ods-Dateien gefunden, andere Dateien (zum Beispiel Bilder und PDFs) nach dem Namen.',
        'Ein Klick auf einen Treffer öffnet die Datei in der zugehörigen App.',
        'Beim ersten Start geht die Suche alle Dokumente durch und legt einen Index an; danach liest sie nur geänderte Dateien neu ein. Den Papierkorb durchsucht sie nicht, den Download-Ordner des Computers nur, wenn Sie <b>Auch im Download-Ordner</b> einschalten.',
        'Die Suche bittet um die Berechtigung, Ihre Dokumente zu lesen.',
    ]),

    ("app", "Notizen", "Ein einfacher Texteditor für .txt- und .md-Dateien, mit Tabs. Die Notizen liegen im Ordner "
                       "Dokumente/Jegyzetek."),
    ("shot", "app:editor-find.png", "Notizen: links die Liste der Notizen, oben die Tabs und die Suchleiste"),
    ("bullets", [
        "Links steht der Inhalt des Ordners Jegyzetek; ein Klick auf eine Notiz öffnet sie in einem neuen Tab. Ein Punkt (•) "
        "auf einem Tab zeigt ungespeicherte Änderungen an.",
        "<b>Suchen</b> und <b>Ersetzen</b> (auf Wunsch mit <b>Groß-/Kleinschreibung beachten</b>), <b>Zeilenumbruch</b> ein "
        "und aus.",
        "Jeder Tab hat seinen eigenen Rückgängig-Verlauf; beim Wechsel des Tabs wird der vorige gespeichert.",
        "Ältere Textdateien in der Kodierung Windows-1250 (für mitteleuropäische Sprachen) werden ebenfalls richtig gelesen; "
        "gespeichert werden sie als UTF-8.",
    ]),
    ("keys", [
        ("Strg+N", "Neue Notiz"),
        ("Strg+O / Strg+S", "Öffnen / Speichern"),
        ("Strg+F", "Suchen"),
        ("Alt+Bild auf / Alt+Bild ab", "Vorheriger / nächster Tab"),
        ("Alt+W", "Tab schließen"),
    ]),

    ("app", "Kalender", "Monats-, Wochen- und Tagesansicht, wiederkehrende Termine, Erinnerungen, ungarische Feiertage, Import "
                        "und Export von .ics-Dateien."),
    ("shot", "app:calendar.png", "Der Kalender in der Monatsansicht; rechts die Termine des ausgewählten Tages"),
    ("bullets", [
        "Ansicht <b>Monat</b> / <b>Woche</b> / <b>Tag</b>; mit <b>◀ ▶</b> blättern Sie, <b>Heute</b> springt zum heutigen Tag "
        "zurück.",
        "<b>Schnelleingabe:</b> Tippen Sie zum Beispiel „8:30 Zahnarzt“ in das Feld rechts und drücken Sie die Eingabetaste; "
        "der Termin wird am ausgewählten Tag eingetragen.",
        "<b>Details…</b>: Bezeichnung, Datum, Uhrzeit oder ganztägig, <b>Wiederholung</b> (täglich, wöchentlich, monatlich, "
        "jährlich, „jede 2. Woche“, mit Enddatum) und <b>Erinnerung</b>.",
        "Bei einem wiederkehrenden Termin können Sie nur diesen einen Termin oder die ganze Serie löschen.",
        "Die ungarischen gesetzlichen Feiertage und weitere besondere Tage erscheinen automatisch, unabhängig von der Sprache.",
        "<b>Import…</b> / <b>Export…</b>: .ics-Dateien, die auch Google Kalender, Outlook und die Kalender von Mobiltelefonen "
        "verstehen.",
        "Erinnerungen erscheinen als Benachrichtigung auf dem FluxOS-Desktop, auch wenn der Kalender nicht geöffnet ist; ein Klick darauf öffnet den Kalender. War der FluxOS-Tab geschlossen, sehen Sie die verpassten Erinnerungen beim nächsten Start gesammelt (bis zu einem Tag zurück).",
    ]),
    ("shot", "app:calendar-edit.png", "Einen Termin in der Wochenansicht bearbeiten: Wiederholung und Erinnerung", {"max_h": 9}),
    ("keys", [
        ("Bild auf / Bild ab", "Vorheriger / nächster Monat, vorherige / nächste Woche bzw. vorheriger / nächster Tag"),
        ("Alt+Pfeiltasten", "Den ausgewählten Tag verschieben"),
    ]),

    ('app', 'Aufgaben', 'Eine Aufgabenliste mit Fälligkeitsdaten und Erinnerungen, in eigene Listen geordnet.'),
    ('shot', 'app:todo.png', 'Aufgaben: links die Ansichten und Listen, in der Mitte die Aufgaben, rechts die Angaben zur ausgewählten Aufgabe'),
    ("bullets", [
        'Geben Sie eine Aufgabe in das obere Feld ein und drücken Sie die Eingabetaste. In der Ansicht <b>Heute</b> ist sie heute fällig, in <b>Demnächst</b> morgen; in einer Liste eingegeben, landet sie in dieser Liste.',
        '<b>Heute</b> zeigt die Aufgaben, die heute oder früher fällig sind (ein überschrittenes Datum ist rot), <b>Demnächst</b> die der nächsten sieben Tage und <b>Erledigt</b> die abgeschlossenen. Ein Klick auf das Kästchen hakt eine Aufgabe ab, ein weiterer Klick macht das rückgängig.',
        'Wenn Sie auf eine Aufgabe klicken, können Sie rechts Notiz, Liste, Fälligkeit (den Tag und bei Bedarf die Uhrzeit) und Erinnerung festlegen. <b>Wichtige</b> Aufgaben erhalten ein Ausrufezeichen und stehen bei gleicher Fälligkeit vorn.',
        'Wie beim Kalender erscheinen die Erinnerungen auch dann, wenn Aufgaben nicht geöffnet ist; ein Klick darauf öffnet die App.',
        'Eine neue Liste legen Sie mit <b>+ Neue Liste…</b> an. Mit einem Rechtsklick auf eine Liste können Sie sie umbenennen, löschen oder mit <b>In den Dokumenten speichern…</b> als .md- oder .txt-Datei speichern.',
    ]),

    ('app', 'Archive', 'Den Inhalt von ZIP-Dateien durchsehen und entpacken.'),
    ('shot', 'app:archive.png', 'Archive: ein Ordner in einer ZIP-Datei, zwei Elemente ausgewählt'),
    ("bullets", [
        'Eine ZIP-Datei öffnen Sie mit einem Doppelklick in Dateien oder in der App mit <b>Öffnen…</b>. Mit einem Doppelklick auf einen Ordner wechseln Sie hinein; mit einem Klick auf die Ordnernamen oben gelangen Sie zurück.',
        '<b>Alles entpacken:</b> Der gesamte Inhalt landet in einem neuen Ordner neben der ZIP-Datei, der nach ihr benannt wird. <b>Auswahl entpacken:</b> nur die ausgewählten Dateien und Ordner (mehrere Elemente wählen Sie mit Strg+Klick aus); wählen Sie einen einzelnen Ordner, erhält der neue Ordner dessen Namen.',
        'Beim Entpacken wird nie etwas überschrieben: Gibt es bereits einen Ordner dieses Namens, erhält der neue den Zusatz „(2)“, „(3)“ usw. Der Inhalt einer ZIP-Datei aus dem Download-Ordner oder dem Tresor landet in den Dokumenten; vor dem Entpacken aus dem Tresor fragt die App nach, weil die Dateien unverschlüsselt herauskommen.',
        'FluxOS lässt Elemente aus, die aus dem Zielordner hinauszeigen würden, ebenso symbolische Verknüpfungen, und entpackt kein Element auf mehr als die Größe, die die ZIP-Datei angibt (Schutz vor „ZIP-Bomben“). Es lassen sich höchstens 2 GB auf einmal entpacken. <b>Ausgelassen</b> listet die übersprungenen Elemente auf.',
        'Unterstützt wird nur das ZIP-Format: Passwortgeschützte ZIP-Dateien, solche über 4 GB (ZIP64) sowie RAR- und 7z-Archive lassen sich nicht öffnen.',
    ]),

    ('app', 'Musik', 'Musik aus dem Ordner Dokumente/Zene hören, mit einer Warteschlange.'),
    ('shot', 'app:music.png', 'Musik: links die Bibliothek, rechts das Cover und die Warteschlange, unten die Bedienelemente'),
    ("bullets", [
        'Die Bibliothek umfasst alle Audiodateien im Ordner <b>Dokumente/Zene</b> samt Unterordnern (mp3, m4a, ogg, opus, flac, wav). Die App legt den Ordner beim ersten Start an: Kopieren Sie Ihre Musik hinein. Titel, Interpret, Album und Cover stammen aus den Tags der Dateien; ohne Tags wird der Dateiname zum Titel.',
        'Ein Doppelklick auf einen Titel übernimmt die Bibliothek (nach der Suche gefiltert) ab dieser Stelle in die Warteschlange und startet die Wiedergabe. Mit einem Rechtsklick und <b>Zur Warteschlange hinzufügen</b> kommt ein Titel ans Ende der Warteschlange. Auch eine in „Dateien“ per Doppelklick geöffnete Audiodatei landet in der Warteschlange, selbst wenn sie nicht im Ordner Zene liegt.',
        'Unten: vorheriger Titel, Wiedergabe/Pause, nächster Titel, mit dem Schieberegler springen Sie innerhalb des Titels; <b>Zufall</b>, <b>Wiederholen</b> (aus / alle / einen Titel) und die Lautstärke. Auch die Leertaste startet und stoppt die Wiedergabe.',
        'Die Musik spielt weiter, wenn Sie das Fenster minimieren oder zu einem anderen Browser-Tab wechseln; die Medientasten der Tastatur und das Medienfeld des Systems steuern sie ebenfalls. Beim Schließen des Fensters endet die Wiedergabe. Warteschlange, Titel, Position und Lautstärke bleiben erhalten: Beim nächsten Mal geht es pausiert dort weiter, wo Sie aufgehört haben.',
        'Die Tags von M4A- und WAV-Dateien werden nicht gelesen; bei ihnen ist der Dateiname der Titel. Musik aus dem Tresor stoppt, wenn der Tresor gesperrt wird.',
    ]),

    ('app', 'Bücher', 'EPUB-Bücher lesen, mit einem Bücherregal.'),
    ('shot', 'app:books-shelf.png', 'Das Bücherregal: das zuletzt gelesene Buch vorn, darunter der Lesefortschritt', {'max_h': 7.5}),
    ('shot', 'app:books.png', 'Lesen auf Sepia-Papier, links das Inhaltsverzeichnis'),
    ("bullets", [
        'Im Bücherregal stehen die EPUB-Bücher aus dem Ordner <b>Dokumente/Könyvek</b> (samt Unterordnern) mit ihren Covern. Die App legt den Ordner beim ersten Start an. Ein Buch an einem anderen Ort öffnen Sie mit <b>Öffnen…</b> oder per Doppelklick in „Dateien“; es kommt ebenfalls ins Regal.',
        'Vorwärts blättern Sie mit dem Pfeil nach rechts, Bild ab oder der Leertaste, zurück mit dem Pfeil nach links oder Bild auf. Mit der Maus: ein Klick auf die rechten zwei Drittel der Seite blättert vor, auf das linke Drittel zurück; auch das Mausrad blättert. Am Ende eines Kapitels folgt das nächste. Unten sehen Sie den Kapiteltitel, die Seitenzahl und wie viel des Buches Sie gelesen haben.',
        '<b>Inhalt</b>: das Inhaltsverzeichnis des Buches; ein Klick auf einen Titel springt dorthin. <b>+ Lesezeichen</b> markiert die Seite, die Sie gerade lesen, und über die Liste <b>Lesezeichen</b> kehren Sie dorthin zurück.',
        '<b>Darstellung</b>: Schriftgröße, Schrift mit oder ohne Serifen, Zeilenabstand sowie helles, Sepia- oder dunkles Papier. Die Einstellungen gelten für alle Bücher, und wenn Sie sie ändern, bleiben Sie an derselben Stelle im Text.',
        'Ein Klick auf einen Verweis zu einer Fußnote zeigt die Anmerkung in einem kleinen Fenster; ein Verweis auf eine andere Stelle des Buches springt dorthin. Internetadressen werden nicht geöffnet.',
        'Die Lesestelle wird für jedes Buch gespeichert: Wenn Sie es aus dem Regal öffnen, lesen Sie dort weiter, wo Sie aufgehört haben.',
        'Kopiergeschützte Bücher (DRM) lassen sich nicht öffnen. Die eigenen Schriften und Formatierungen (CSS) des Buches werden nicht verwendet: Der Text erscheint vereinfacht in der gewählten Schrift. Von den Bildern werden JPEG und PNG angezeigt, bei den übrigen steht ihre Beschreibung.',
    ]),

    ('app', 'Passwörter', 'Passwörter im verschlüsselten Tresor aufbewahren, mit Passwortgenerator.'),
    ('shot', 'app:passwords.png', 'Passwörter: links die Ordner, in der Mitte die Einträge, rechts die Angaben zum ausgewählten Eintrag'),
    ('shot', 'app:passwords-edit.png', 'Beim Bearbeiten: der Passwortgenerator', {'max_h': 8.5}),
    ("bullets", [
        'Die Passwörter liegen im <b>Tresor</b>: Keine andere App sieht sie, auch „Dateien“ nicht. Dafür bittet „Passwörter“ beim ersten Start um eine Berechtigung. Gibt es noch keinen Tresor, legen Sie ihn in „Dateien“ an (siehe oben: Der Tresor); ist er gesperrt, bietet „Passwörter“ an, ihn zu öffnen.',
        'Wird der Tresor gesperrt (mit <b>Sperren</b>, mit dem Schloss in der Taskleiste oder von selbst nach der eingestellten Zeit), verschwinden die Passwörter vom Bildschirm und aus dem Speicher.',
        '<b>Kopieren</b>: Das Passwort kommt in die Zwischenablage, und FluxOS löscht es dort nach 30 Sekunden. Ein Doppelklick auf einen Eintrag kopiert ebenfalls das Passwort. Benutzername und Webadresse werden nicht gelöscht.',
        '<b>+ Neuer Eintrag</b> und <b>Bearbeiten</b>: Bezeichnung, Benutzername, Passwort, Webadresse, Ordner und Notiz. <b>Passwort erzeugen…</b> erstellt ein zufälliges Passwort mit der gewählten Länge und den gewählten Zeichenarten; der farbige Balken zeigt die geschätzte Stärke des Passworts.',
        '<b>Importieren…</b>: eine CSV-Datei aus dem Export von Chrome, Edge, Firefox, Bitwarden oder KeePass; bereits vorhandene Einträge werden nicht noch einmal übernommen. <b>Exportieren…</b>: alle Passwörter nach einer Warnung in eine CSV-Datei. Beide CSV-Dateien sind unverschlüsselt: Löschen Sie sie nach Gebrauch.',
        'Der Browser erlaubt FluxOS nicht, Anmeldefelder auf Webseiten auszufüllen: Übertragen Sie das Passwort durch Kopieren.',
    ]),

    ('app', 'Nachrichten', 'Nachrichten aus RSS- und Atom-Feeds, in Ordnern geordnet.'),
    ('shot', 'app:news.png', 'Nachrichten: links die Quellen und Ordner, in der Mitte die Artikel, rechts der geöffnete Artikel'),
    ("bullets", [
        'Beim ersten Start stehen vier ungarische Nachrichtenquellen in der Liste: Telex, Válasz Online, 24.hu und Hang.hu. Sie können jede davon löschen und mit <b>Hinzufügen…</b> neue hinzufügen. Die Adresse der Website genügt (zum Beispiel telex.hu): Die App sucht ihren Feed.',
        'Nachrichten erreicht das Internet nur über FluxOS. Vor dem ersten Download von einer Website fragt FluxOS, ob Sie sie erlauben (<b>Erlauben</b>, <b>Nur dieses Mal</b>, <b>Nein</b>). Diese Erlaubnisse können Sie auf der Seite <b>Internet</b> der Einstellungen widerrufen. Die Websites erhalten nur die für den Download nötige Anfrage, ohne Cookies.',
        'Viele Nachrichtenseiten lassen sich von einer Seite, die aus einem Ordner läuft, nicht direkt lesen. Dann steht neben der Quelle ein orangefarbener Punkt, und oben erscheint ein Hinweis. Hier hilft ein <b>Proxy</b>: ein eigener Server, der die angefragte Seite herunterlädt und weitergibt. Seine Adresse geben Sie auf der Seite Internet der Einstellungen an; nehmen Sie nur einen, dem Sie vertrauen, denn er sieht jede heruntergeladene Adresse.',
        'Die Nachrichten werden beim Öffnen der App aktualisiert, danach jede halbe Stunde und jederzeit mit <b>Aktualisieren</b>. Die Zahlen links sind die ungelesenen Artikel. <b>Nur ungelesene</b> blendet bereits gelesene aus; <b>Alle gelesen</b> markiert die Artikel der Liste als gelesen.',
        'Ein Klick auf einen Artikel zeigt rechts seinen Text, sofern die Quelle ihn liefert. <b>Originalartikel</b> öffnet ihn auf der Website in einem neuen Browser-Tab; Links im Text öffnen sich genauso. <b>Mit Stern markieren</b> setzt den Artikel auf die Liste „Mit Stern“ (ebenso der Stern am rechten Rand des Artikels in der Liste).',
        'Bilder sind anfangs ausgeschaltet. Mit <b>Bilder bei dieser Quelle</b> schalten Sie sie je Quelle ein; dann werden die Bilder ebenfalls geladen, und die Website sieht, dass Sie den Artikel geöffnet haben. Angezeigt werden PNG, JPEG, WebP und GIF.',
        'Rechtsklick auf eine Quelle: aktualisieren, Bilder ein/aus, umbenennen, in einen Ordner legen, löschen. Im Menü <b>OPML</b> übernehmen Sie die Quellenliste aus einem anderen Nachrichtenleser oder speichern sie; eine .opml-Datei lässt sich auch in der Dateiverwaltung mit Nachrichten öffnen.',
        'Artikel bleiben 30 Tage erhalten, höchstens 500 je Quelle; Artikel mit Stern, bis Sie die Quelle löschen.',
    ]),
    ('shot', 'app:settings-internet.png', 'Einstellungen › Internet: die für Nachrichten erlaubten Websites und der Proxy', {'width': 10.5}),

    ("app", "Foto", "Bilder ansehen und einfach bearbeiten (PNG, JPEG). Die Bilder liegen im Ordner Dokumente/Képek."),
    ("shot", "app:photo-edited.png", "Foto: beim Zuschneiden; rechts Korrektur und Größe"),
    ("bullets", [
        "Werkzeuge: <b>Graustufen</b>, <b>Negativ</b>, <b>Drehen</b>, <b>Spiegeln</b>, <b>Zuschneiden</b> (ziehen Sie ein "
        "Rechteck auf dem Bild auf).",
        "<b>Korrektur:</b> Helligkeit und Kontrast mit Schiebereglern und Live-Vorschau; <b>Anwenden</b> oder <b>Abbrechen</b>.",
        "<b>Größe:</b> Größe in Pixeln ändern, mit beibehaltenem Seitenverhältnis.",
        "<b>Speichern</b> überschreibt nie das Original: Das bearbeitete Bild wird daneben unter einem Namen gespeichert, der "
        "auf <i>-szerk.png</i> endet („szerk“ ist die ungarische Abkürzung für „bearbeitet“). <b>Speichern unter…</b> schreibt "
        "PNG oder JPEG.",
        "Mit dem Handy aufgenommene Fotos werden anhand ihrer EXIF-Daten richtig gedreht.",
    ]),
    ("keys", [
        ("Strg+O / Strg+S", "Öffnen / Speichern"),
        ("Strg+Z", "Rückgängig"),
    ]),

    ("app", "Rechner", "Berechnet Ausdrücke, mit wissenschaftlichem Modus und Verlauf."),
    ("pair", ["app:calc-basic.png", "app:calc-sci.png"], "Der Rechner im Standard- und im wissenschaftlichen Modus"),
    ("bullets", [
        f"Geben Sie einen Ausdruck ein (zum Beispiel {M('2×cos(60)')}) oder verwenden Sie die Tasten, und drücken Sie die "
        "Eingabetaste.",
        f"Das Ergebnis sehen Sie schon während der Eingabe. {M('ans')} steht für das vorige Ergebnis.",
        "<b>Wissenschaftlich</b>: Winkelfunktionen (DEG oder RAD), Logarithmus, Wurzel, Potenz, π, e, Fakultät.",
        "Der Verlauf bleibt erhalten; ein Klick auf ein früheres Ergebnis übernimmt es in das Eingabefeld. <b>Kopieren</b> "
        "legt das Ergebnis in die Zwischenablage.",
        "Das Dezimalzeichen richtet sich nach der Sprache der Oberfläche (auf Deutsch das Komma), der Rechner versteht aber "
        "immer sowohl Komma als auch Punkt.",
    ]),

    ("app", "Tabelle", "Tabellenkalkulation mit Formeln. Öffnet .xlsx-, .ods- und .csv-Dateien; speichert als .xlsx und .csv."),
    ("shot", "app:sheet.png", "Tabelle: Bearbeitungsleiste, Formatierung, unten die Tabellenblätter und die Summe der Auswahl"),
    ("bullets", [
        f"<b>Formeln</b> beginnen mit einem Gleichheitszeichen: {M('=SUMME(B2:B4)')}, "
        f"{M('=WENN(B2&gt;10000;&quot;teuer&quot;;&quot;günstig&quot;)')}. Auf Deutsch folgen die Funktionsnamen und das "
        "Semikolon als Trennzeichen dem deutschen Excel; die englischen Namen (SUM, IF …) funktionieren ebenfalls. Rund 40 "
        "Funktionen stehen zur Verfügung: SUMME, MITTELWERT, MIN, MAX, ANZAHL, ZÄHLENWENN, SUMMEWENN, WENN, UND, ODER, "
        "WENNFEHLER, SVERWEIS, RUNDEN, LINKS, RECHTS, TEIL, VERKETTEN, HEUTE, JETZT, DATUM usw.",
        f"Bezug auf ein anderes Tabellenblatt: {M('=Ausgaben!B5')}. Bei einem Zirkelbezug steht #ZIRKEL! in der Zelle.",
        "<b>Formatierung:</b> fett, kursiv, Ausrichtung, Füllfarbe, Zahlenformate (Zahl, Tausendertrennzeichen, Prozent, "
        "Währung in Forint, Datum).",
        "<b>Sortieren</b> in aufsteigender oder absteigender Reihenfolge. <b>Fixieren</b>: Die Zeilen oberhalb und die Spalten "
        "links der ausgewählten Zelle bleiben beim Blättern stehen.",
        "<b>AutoAusfüllen:</b> Ziehen Sie die rechte untere Ecke der Auswahl, um Zahlenreihen, Datumsangaben oder Texte wie "
        "„Posten 1, Posten 2 …“ fortzusetzen.",
        "Tabellenblätter: unten die Register; <b>+</b> fügt ein neues Blatt hinzu, mit einem Rechtsklick benennen Sie ein "
        "Blatt um oder löschen es.",
        "<b>Summe, Mittelwert und Anzahl</b> der ausgewählten Zellen stehen in der Statusleiste.",
        "Telefonnummern (+36 30 …) und Codes mit führenden Nullen (0042) bleiben Text und werden nicht in Zahlen umgewandelt.",
        "Enthält die geöffnete Datei etwas, das Tabelle nicht unterstützt (zum Beispiel ein Diagramm oder ein Makro), weist "
        "eine Leiste darauf hin, und die Datei wird unter einem neuen Namen gespeichert, damit das Original unversehrt bleibt.",
    ]),
    ("keys", [
        ("Eingabetaste / Tab", "Nach unten / nach rechts (mit Umschalt zurück)"),
        ("F2", "Zelle bearbeiten"),
        ("Entf", "Inhalt der ausgewählten Zellen löschen"),
        ("Strg+B / Strg+I", "Fett / kursiv"),
        ("Strg+D / Strg+R", "Nach unten / nach rechts ausfüllen"),
        ("Strg+Z / Strg+Y", "Rückgängig / Wiederholen"),
        ("Strg+Pos1", "Zur Zelle A1 springen"),
        ("Strg+O / Strg+S", "Öffnen / Speichern"),
    ]),

    ("app", "Dokument", "Textverarbeitung mit echten Seiten. Öffnet .docx- und .odt-Dateien, speichert als .docx und erstellt PDFs."),
    ("shot", "app:writer.png", "Dokument: Formatvorlagen, ein Bild, Listen, ein Absatz im Blocksatz"),
    ("bullets", [
        "<b>Formatvorlagen:</b> Standard, Titel, Überschrift 1–3, Aufzählung, Nummerierte Liste (die Tabulatortaste rückt ein "
        "Listenelement ein).",
        "<b>Zeichenformatierung:</b> fett, kursiv, unterstrichen, durchgestrichen, Schriftgröße, Farbe; <b>Ausrichtung:</b> "
        "links, zentriert, rechts, Blocksatz.",
        "Eine <b>Tabelle</b> mit der gewünschten Zeilen- und Spaltenzahl einfügen; Zeilen und Spalten einfügen und löschen.",
        "<b>Bild…</b>: ein PNG- oder JPEG-Bild an der Cursorposition einfügen.",
        "Echte <b>Seiten</b> im A4-Format; ein manueller Seitenumbruch ist Strg+Eingabetaste. Die Statusleiste zeigt die "
        "Seitenzahl sowie die Anzahl der Wörter und Zeichen.",
        "<b>Suchen</b> und <b>Ersetzen</b> (Strg+F, Strg+H).",
        "Die Buchstaben der Liberation-Schriften sind genauso breit wie die von Arial, Times New Roman und Courier New; deshalb "
        "brechen Dokumente aus Word an denselben Stellen um.",
    ]),
    ("keys", [
        ("Strg+B / I / U", "Fett / kursiv / unterstrichen"),
        ("Strg+L / E / R / J", "Linksbündig / zentriert / rechtsbündig / Blocksatz"),
        ("Strg+Alt+1…3, Strg+Alt+0", "Überschrift 1–3, Standard"),
        ("Strg+Umschalt+L", "Aufzählung"),
        ("Umschalt+Eingabetaste", "Zeilenumbruch ohne neuen Absatz"),
        ("Strg+Eingabetaste", "Seitenumbruch"),
        ("Strg+F / Strg+H", "Suchen / Ersetzen"),
        ("Strg+Z / Strg+Y", "Rückgängig / Wiederholen"),
    ]),

    ("app", "Einstellungen", "Die Sprache von FluxOS, die Größe der Oberfläche, Benachrichtigungen, der Tresor, das Internet, die Sicherung und Informationen zu FluxOS."),
    ("shot", "app:settings.png", "Einstellungen: die Sprache der Oberfläche", {"width": 10.5}),
    ("bullets", [
        "<b>Sprache:</b> Ungarisch, Englisch (britisch), Deutsch oder Französisch. Die Änderung gilt sofort, auch in bereits "
        "geöffneten Apps.",
        f"<b>Größe der Oberfläche:</b> 90–150{NB}%, für Bildschirme mit hoher oder niedriger Auflösung.",
        "<b>Benachrichtigungen:</b> Auf Wunsch erscheinen Erinnerungen auch im Benachrichtigungsbereich des Computers, wenn im Browser ein anderer Tab geöffnet ist (beim ersten Mal fragt der Browser nach einer Berechtigung).",
        '<b>Tresor:</b> nach wie vielen Minuten ohne Nutzung sich der Tresor selbst sperrt (5, 10 oder 30).',
        '<b>Internet:</b> welche Apps von welchen Websites herunterladen dürfen (einzeln widerrufbar), und die Adresse eines eigenen Proxys (siehe Nachrichten).',
        "<b>Sicherung:</b> den gesamten FluxOS-Ordner in einer ZIP-Datei auf dem Computer sichern und daraus wiederherstellen "
        "(siehe Kapitel 6).",
        "<b>Info:</b> die Version und die Lizenzen der mitgelieferten Schriftarten.",
        "Ein Sprachwechsel ändert weder den Inhalt Ihrer Dokumente noch die Dateiformate.",
    ]),
    ("pb",),

    # --- 5. Sprachen
    ("h1", "5. Sprachen"),
    ("p", "Die Sprache ändert nicht nur die Beschriftungen, sondern auch, wie Zahlen und Datumsangaben angezeigt und eingegeben "
          "werden:"),
    ("keys", [
        ("Ungarisch", "2026. december 11. · 2026. 12. 11. · 1 234,5 · =SZUM(A1:A3;2)"),
        ("Englisch (britisch)", "11 December 2026 · 11/12/2026 · 1,234.5 · =SUM(A1:A3,2)"),
        ("Deutsch", "11. Dezember 2026 · 11.12.2026 · 1.234,5 · =SUMME(A1:A3;2)"),
        ("Französisch", "11 décembre 2026 · 11/12/2026 · 1 234,5 · =SOMME(A1:A3;2)"),
    ], (3.6, 13)),
    ("p", "Tabelle verwendet in jeder Sprache die Funktionsnamen des Excel in dieser Sprache, und die englischen Namen "
          "funktionieren in allen Sprachen. In der Datei steht immer die englische Standardform, sodass eine auf Ungarisch "
          "erstellte Arbeitsmappe auch auf Deutsch oder in einem anderen Programm richtig rechnet. Ein Datum können Sie in "
          "jeder Sprache als JJJJ-MM-TT (2026-12-11) eingeben."),
    ("note", "Auf Ungarisch folgt die Sortierung dem ungarischen Alphabet (cs, gy, sz usw. sind eigene Buchstaben, ö folgt auf "
             "o); in den anderen Sprachen werden Buchstaben mit Akzent zusammen mit ihrem Grundbuchstaben einsortiert. Die "
             "Woche beginnt überall am Montag. Die ungarischen Feiertage im Kalender und die Währung „Ft“ in Tabelle sind in "
             "allen Sprachen gleich."),
    ("cpb", 10),

    # --- 6. PDF, Drucken, Herunterladen, Sicherung
    ("h1", "6. PDF, Drucken, Herunterladen, Sicherung"),
    ("h2", "PDF aus Dokument und Tabelle"),
    ("p", "Beide Apps haben in der Werkzeugleiste ein Menü <b>PDF ▾</b>:"),
    ("bullets", [
        "<b>Als PDF exportieren…</b>: Geben Sie im Speichern-Dialog den Dateinamen ein und wählen Sie den Speicherort unter "
        "Dokumente.",
        "<b>Drucken…</b>: Der Druckdialog des Browsers öffnet sich sofort (dafür muss keine Datei gespeichert werden).",
    ]),
    ("p", "Eine PDF aus <b>Dokument</b> sieht genauso aus wie auf dem Bildschirm: dieselben Seiten, Zeilenumbrüche, Schriften, "
          "Bilder und Tabellen. Die Schriften werden in die Datei eingebettet, sodass die PDF auf jedem Computer gleich "
          "aussieht und ihr Text durchsucht und kopiert werden kann."),
    ("p", "<b>Tabelle</b> verteilt den ausgefüllten Bereich des aktiven Tabellenblatts auf A4-Seiten:"),
    ("bullets", [
        "im Hochformat, wenn die Spalten passen, sonst im Querformat;",
        f"passen sie auch dann nicht, wird bis auf höchstens 60{NB}% verkleinert, und die übrigen Spalten kommen auf weitere "
        "Seiten;",
        "<b>fixierte</b> Zeilen und Spalten werden auf jeder Seite wiederholt (so ist die Kopfzeile überall zu sehen);",
        "bei mehreren Seiten stehen unten der Name des Tabellenblatts und die Seitenzahl.",
    ]),
    ("h2", "Auf den Computer herunterladen und im Browser öffnen"),
    ("p", "FluxOS bewahrt seine Dateien im FluxOS-Ordner auf. Wenn Sie eine Datei auch auf dem Computer brauchen (zum Beispiel, "
          "um sie an eine E-Mail anzuhängen), wählen Sie sie in <b>Dateien</b> aus und klicken Sie auf <b>Herunterladen</b>: "
          "Der Browser lädt sie wie gewohnt herunter (meist in den Download-Ordner des Computers). Ein Ordner oder mehrere "
          "Elemente kommen als eine einzige ZIP-Datei an."),
    ("p", "Bei einer PDF-, Bild- oder Textdatei zeigt <b>Im Browser öffnen</b> die Datei in einem neuen Tab an; dort können Sie "
          "sie mit den gewohnten Mitteln des Browsers drucken oder speichern."),
    ("note", "Dafür fragen die Apps einmal nach einer Berechtigung („möchte Dateien an den Computer übergeben“). Blockiert der "
             "Browser den neuen Tab, zeigt FluxOS eine Benachrichtigung mit einem Link an; ein Klick darauf öffnet den Tab."),
    ("h2", "Dateien hereinholen"),
    ("p", "Eine Datei holen Sie vom Computer herein, indem Sie sie aus der Dateiverwaltung des Computers in das Fenster der "
          "FluxOS-App <b>Dateien</b> ziehen. Auch Ordner können Sie samt Inhalt hineinziehen. Aus dem Internet heruntergeladene "
          "Dateien können Sie außerdem aus dem verbundenen Ordner <b>Downloads</b> öffnen oder kopieren (siehe Dateien)."),
    ("cpb", 12),
    ("h2", "Sicherung und Wiederherstellung"),
    ("p", "Ein USB-Stick kann verloren gehen oder kaputtgehen; deshalb empfiehlt es sich, von Zeit zu Zeit eine Sicherung zu "
          "erstellen. Auf der Seite <b>Sicherung</b> der App <b>Einstellungen</b> speichert <b>Sichern…</b> alle Ihre "
          "Dokumente (ohne Papierkorb) und die Daten der Apps, etwa die Termine des Kalenders, in einer einzigen ZIP-Datei auf "
          "dem Computer. FluxOS erklärt zuerst, was geschehen wird, und dann wählen Sie im Dialog des Browsers den Speicherort; "
          "der vorgeschlagene Name lautet zum Beispiel <i>FluxOS-Sicherung-2026-12-13.zip</i>."),
    ("shot", "app:settings-backup.png", "Einstellungen: Sicherung und Wiederherstellung", {"width": 12}),
    ("p", "Mit <b>Wiederherstellen…</b> wählen Sie eine solche ZIP-Datei aus. Die Wiederherstellung <b>überschreibt nichts</b>:"),
    ("bullets", [
        "Die gesicherten Dokumente kommen in einen neuen Ordner <i>Wiederhergestellt &lt;Datum&gt;</i> unter Dokumente; von "
        "dort entscheiden Sie selbst, was Sie an seinen Platz zurückkopieren.",
        "Die Daten einer App werden nur dann wiederhergestellt, wenn die App noch keine Daten hat (zum Beispiel auf einem neuen "
        "USB-Stick); die übrigen Apps listet FluxOS auf und lässt ihre Daten unverändert.",
    ]),
    ("note", "Bei der ersten Sicherung fragt die App Einstellungen nach einer Berechtigung („möchte den gesamten FluxOS-Ordner "
             f"sichern“). Eine Sicherung darf höchstens 4{NB}GB groß sein und höchstens 65.535 Dateien enthalten. Abgesehen vom Tresor "
             "ist die Sicherung nicht verschlüsselt: Jeder, der Zugriff auf den Computer hat, kann die ZIP-Datei öffnen. Der Tresor kommt verschlüsselt in die Sicherung; bei der Wiederherstellung kehrt er nur zurück, wenn das Laufwerk noch keinen Tresor hat."),
    ("cpb", 10),

    # --- 7. Tipps und Fragen
    ("h1", "7. Tipps und häufige Fragen"),
    ("qa", [
        ("Wo sind meine Dateien?",
         "Im Ordner <i>files</i> innerhalb des FluxOS-Ordners. Sie erreichen sie auch ohne FluxOS mit der Dateiverwaltung "
         "Ihres Computers."),
        ("Kann meine Arbeit verloren gehen, wenn ich den USB-Stick abziehe?",
         "FluxOS schreibt jedes Speichern sofort in den Ordner; „Gespeichert“ in der Taskleiste zeigt an, dass alles auf dem "
         "Datenträger ist. Schließen Sie vor dem Abziehen den Browser-Tab und verwenden Sie die Funktion „Hardware sicher "
         "entfernen“ bzw. „Auswerfen“ Ihres Computers."),
        ("Auf einem anderen Computer erscheint die Schaltfläche „Fortfahren“ nicht.",
         "Der Browser merkt sich den Ordner auf jedem Computer einzeln. Klicken Sie auf einem neuen Computer auf <b>Ordner "
         "öffnen</b> und wählen Sie den Ordner erneut aus."),
        ("Warum bittet eine App um eine Berechtigung?",
         "Die Apps laufen voneinander abgeschirmt. Die Berechtigung erteilen Sie, und FluxOS speichert sie in der Datei "
         "<i>system/grants.json</i>; wenn Sie diese Datei löschen, fragen die Apps erneut."),
        ("Kann ich Word- und Excel-Dateien öffnen?",
         "Ja: Dokument öffnet .docx- und .odt-Dateien, Tabelle öffnet .xlsx-, .ods- und .csv-Dateien. Enthält eine Datei etwas, "
         "das die Apps nicht unterstützen (zum Beispiel ein Makro, ein Diagramm oder eine Fußnote), weisen sie darauf hin, und "
         "die Datei wird unter einem neuen Namen gespeichert, damit das Original erhalten bleibt."),
        ('Was ist, wenn ich das Passwort des Tresors vergesse?',
         'Im Fenster <b>Öffnen…</b> des gesperrten Tresors öffnet <b>Passwort vergessen…</b> ihn mit dem Wiederherstellungscode, und Sie können ein neues Passwort festlegen. Ist auch der Code verloren, kann niemand den Inhalt des Tresors wiederherstellen.'),
        ("Welchen Browser brauche ich?",
         "Chrome, Edge, Chromium oder einen anderen Chromium-basierten Browser auf einem Desktop-PC oder Laptop (Brave erst nach "
         "dem Einschalten einer Einstellung). In Firefox und Safari läuft FluxOS schreibgeschützt."),
        ("Brauche ich eine Internetverbindung?",
         "Nein. FluxOS lädt alles aus dem Ordner. Nur die App Nachrichten nutzt das Internet, und nur für die Websites, die "
         "Sie erlaubt haben: Diese erhalten nur die für den Download nötige Anfrage, ohne Cookies."),
    ]),
    ("space", 10),
    ("h2", "Was als Nächstes kommt"),
    ("p", "Später, zur Überlegung: Codes für die Zwei-Faktor-Anmeldung (TOTP) in Passwörter."),
]
