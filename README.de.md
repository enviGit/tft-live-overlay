# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Ein Begleiter für Teamfight Tactics, der dem Match von selbst folgt. Eine native `.exe` in Rust: keine Tasten, keine Werbung, kein Overwolf, kein eingebauter Browser.

[English](README.md) · **Deutsch** · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Polski](README.pl.md) · [Português](README.pt.md)

![Plan einer Aufstellung auf dem Feld, Tipps im Shop und das Fenster](docs/plan.png)

![Drei Ansichten des Fensters und der Guide einer Aufstellung](docs/panels.png)

<sub>Bilder aus dem automatischen Test, der ein simuliertes Match auf leerem Hintergrund spielt.</sub>

## Funktionen

- **Plan auf dem Feld** - wo jeder Champion deiner Aufstellung steht und was er trägt, klein genug, um das Feld zu sehen. Im Kampf verschwindet er, danach ist er sofort wieder da. Auch das Idol von Rock und die Instrumente von Beach Pop stehen dort, wenn der Guide sie platziert
- **Augmentierungen** - eine Note von S bis D unter jeder Karte. Gehört die Augmentierung zu einem Attribut, das du nicht spielst, steht das stattdessen dort
- **Itemauswahl** - Noten unter den Karten eines Ambosses oder einer Truhe, mit den Champions deiner Aufstellung, die das Item wollen
- **Augmentierungen, die Champions versetzen** - mit Twin Guardians, Find Your Center oder Strange Duet ändert der Plan auf dem Feld die Plätze
- **Aufstellungen** - die wichtigsten Attribute mit Anzahl, Items, Ersatz, Embleme, Augmentierungen, frühes Spiel und was andere Varianten anders machen. Favoriten heftest du mit dem Stern an
- **Spätes Spiel** - wer auf Level 9 und 10 dazukommt und wer wen ersetzt
- **Freischalten** - die Regel für jeden gesperrten Champion, dein Fortschritt, soweit das Feld ihn zeigt, und wen du dafür aufstellst. Bei Smeech auch, wen du für einen Kampf tauschst
- **Encounter** - was in diesem Match besonders ist, vom Bildschirm gelesen. In Tocker's Trials gibt es keinen, dort fragt das Programm nicht danach
- **Team Planner** - der Code deiner Aufstellung wird bei der Wahl kopiert, du fügst ihn nur noch im Spiel ein
- **Double Up** - eine eigene Liste der Aufstellungen, nach dem durchschnittlichen Platz dort. In so einem Spiel richten sich auch die Noten danach
- **Spickzettel** - Chancen im Shop, Hände von Twisted Fate, Beutekugeln, Geheimnisse und der Verlauf des Matches, in Tabs und mit Bildern
- **Vier Ansichten** - drei, die auf dem Spiel liegen: Voll mit allen Gründen, Kompakt mit den nächsten drei Schritten und deinem Plan oder eine Leiste, die nur den nächsten Schritt nennt. Breit ist ein Fenster für einen zweiten Monitor, mit allem nebeneinander. Der Pfeil in der Ecke klappt das Fenster zur Leiste ein und wieder auf
- **Updates** - eine neue Version installiert sich selbst und startet beim nächsten Mal

Englisch, Deutsch, Spanisch, Französisch, Italienisch, Polnisch und brasilianisches Portugiesisch. Gemacht für Tocker's Trials, Rangspiele und Double Up.

### Anfangs ausgeschaltet

Riot erlaubt anderen Programmen nicht, nach dem Stand des Spiels zu beraten oder Gegner zu zeigen. Diese Funktionen tun das. Sie bleiben aus, bis du sie in den Einstellungen einschaltest, auf eigenes Risiko.

**Tipps**

- **Was zuerst kommt** - das Fenster sortiert seine Tipps danach, was nicht warten kann: eine offene Auswahl, dann Shop, Feld, Items und Gold. Der erste Schritt ist hervorgehoben, was Zeit hat, steht weiter unten. Im Kampf warten Wechsel auf dem Feld bis zu dessen Ende, und vor einem Karussell rücken Komponenten nach oben
- **Shop** - ein Schild über den Karten, die sich lohnen, mit Grund: im Plan, Paar, Stern, schaltet jemanden frei
- **Items** - was du für wen baust, mehrere gute Items, wenn das beste nicht möglich ist, und welche Komponente du als nächste suchst. Weniger Heilung, Rüstung oder Magieresistenz wird nicht doppelt empfohlen. Auch Items am falschen Champion werden gezeigt, und ein Gegenstandsentferner von deiner Bank kommt vor dem Verkauf
- **Artefakte, strahlende Items und Embleme** - wer bekommen soll, was auf deiner Bank liegt, danach, wie Spiele damit ausgingen. Ein Emblem kann auch einen Platz frei machen: Das Fenster zeigt, wer nicht mehr gebraucht wird und wer besser ist
- **Feld** - wer von der Bank oder aus dem Shop es besser macht: für die nächste Stufe eines Attributs, für den Plan oder als 5er spät im Match
- **Gold** - wann du levelst, wann und für wen du rollst, für bis zu drei Champions zugleich, und die Chance auf die nächste Kopie und auf alle, die fehlen
- **Drei Sterne bei 4 oder 5 Gold** - wie viele Kopien fehlen, wie viele andere halten und die Chance mit deinem ganzen Gold. Gegen andere erst, wenn die meisten in der Lobby Stufe 7 oder 8 haben
- **Passende Aufstellungen** - nach Champions, Items, Artefakten, Emblemen und Encounter, mit Plan B
- **Augmentierungen und Itemauswahl** - die beste Wahl für deine Aufstellung. Mit Pandora's Items zählen Augmentierungen, die Items geben, mehr, und das Fenster nennt die Komponente, die du behalten solltest

**Gegner und Chance**

- Die Chance gegen jeden Gegner, was er spielt, mit Porträts und Sternen, AD oder AP, und wer deine Champions hält
- Eine Warnung, wenn jemand bei einem Champion für 4 oder 5 Gold kurz vor drei Sternen steht, und wie viele Kopien du halten musst, um es zu verhindern

**Wer in der Lobby ist**

- Rang, durchschnittlicher Platz und letzte Plätze, liebste Carrys mit Porträts, One-Tricks und ihr Platz mit diesem Champion, alles am Anfang eines Spiels, und wer wohl deine Champions will. Dafür gehen die Namen der anderen Spieler an [tactics.tools](https://tactics.tools/), wo ihre öffentlichen Profile stehen

## Schont den PC

| | Ein CPU-Kern | |
|---|---|---|
| Warten auf das Spiel | 0,01 % | |
| Ruhiger Teil eines Matches | 2,0 % | |
| Gold und Shop ändern sich ständig | 3,7 % | |
| Der ganze Bildschirm flackert | 11 % | |
| Arbeitsspeicher | | 48 MB |
| Download | | 1,4 MB |

Gemessen im automatischen Test auf einem Rechner von GitHub, bei 1920x1080. Das Programm sieht sich wenige kleine Teile des Bildschirms an und liest einen erst, wenn er sich geändert hat. Animationen, Transparenz und Übergänge lassen sich einzeln ausschalten.

## Loslegen

1. Lade `TFT-Live.zip` von [Releases](https://github.com/enviGit/tft-live-overlay/releases) und entpacke sie.
2. Stelle das Spiel auf **Randlos**.
3. Starte `TFT Live.exe`. Die Datei ist nicht signiert, Windows warnt also vielleicht. Gib ihr einen eigenen Ordner: Einstellungen, Bilder und Updates landen dort.
4. Wähle eine Aufstellung im Fenster und spiel. Zieh das Fenster am oberen Teil, wohin du willst: Das Programm liest das Spiel dahinter.

Braucht 64-Bit-Windows 10 oder 11, zum Lesen hinter dem Fenster mindestens Version 2004. Bilder und Aufstellungen werden beim ersten Start geladen. Updates kommen aus den Releases dieses Repositorys und lassen sich ausschalten. Deutsch wählst du in den Einstellungen.

**F8** versteckt und zeigt alles.

Die Taste zum Verkaufen übernimmt das Programm aus den Tastenbelegungen des Spiels, so bemerkt es Verkäufe sofort. Du kannst sie auch in den Einstellungen wählen. Es achtet nur auf diese eine Taste, während eines Matches.

## Stand

Eine frühe Version. Geprüft an aufgezeichneten Spielen und einem simulierten Match, Tests in echten Matches haben gerade erst begonnen. Stimmt etwas nicht, öffne ein Issue mit einem Screenshot. Mit „In Screenshots sichtbar“ in den Einstellungen ist das Fenster darauf zu sehen.

Ein `?` heißt, dass ein Wert nicht gelesen werden konnte. Encounter werden nur im englischen und polnischen Spiel erkannt, sonst wählst du deinen in der Liste. Hinweise in den Guides bleiben in der Sprache ihrer Quelle, meist Englisch.

## So funktioniert es

Das Programm liest drei Dateien, die der TFT-Client selbst schreibt, deine Region aus den Einstellungen des Riot Clients und wenige kleine Teile des Bildschirms. Es greift nicht auf den Speicher des Spiels zu, schleust nichts ein, hört das Netzwerk nicht ab und schickt dem Spiel keine Eingaben. Es sammelt nichts: keine Berichte, keine Statistik, keine Konten. Nichts über ein Spiel verlässt deinen Computer, außer den Namen der anderen, wenn du die Lobby einschaltest. Einzelheiten auf Englisch: [How it works](docs/how-it-works.md).

## Bauen

Braucht Rust und die MSVC-Buildtools.

```sh
cargo build --release
cargo test
```

Für eine neue Sprache kopierst du eine Datei in [data/lang](data/lang), übersetzt sie und ergänzt eine Zeile in `LANGUAGES` in `src/lang.rs`. `python tools/check_texts.py` zeigt, was fehlt.

## Lizenz und Hinweis

Der Code steht unter der [MIT-Lizenz](LICENSE). Namen, Bilder und Zahlen des Spiels und die Hinweise aus den Guides gehören anderen und fallen nicht darunter: [was anderen gehört](THIRD-PARTY.md) (auf Englisch).

Ein inoffizielles Fanprojekt. Es ist auch mit keiner der Datenquellen verbunden, von ihnen gebilligt oder gesponsert.

TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
