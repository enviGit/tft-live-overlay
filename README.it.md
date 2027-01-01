# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Un compagno per Teamfight Tactics che segue la partita da solo. Un unico `.exe` nativo scritto in Rust: nessun tasto da premere, niente pubblicità, niente Overwolf, nessun browser integrato.

[English](README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · **Italiano** · [Polski](README.pl.md) · [Português](README.pt.md)

![Piano di una composizione sulla scacchiera, consigli nel negozio e il pannello](docs/plan.png)

![Tre viste del pannello e la guida di una composizione](docs/panels.png)

<sub>Immagini del test automatico, che gioca una partita simulata su uno sfondo vuoto.</sub>

## Cosa fa

- **Piano sulla scacchiera** - dove sta ogni campione della tua composizione e cosa indossa, in piccolo per lasciar vedere la scacchiera. Sparisce durante lo scontro e torna subito dopo. Ci sono anche l'idolo di Rock e gli strumenti di Beach Pop, se la guida li posiziona
- **Impianti** - un voto da S a D sotto ogni carta. Se riguarda un tratto che non giochi, lo dice al posto del voto
- **Scelta degli oggetti** - voti sotto le carte di un'incudine o di un forziere, con i campioni della tua composizione che vogliono ogni oggetto
- **Impianti che spostano i campioni** - con Twin Guardians, Find Your Center o Strange Duet il piano sulla scacchiera cambia i posti
- **Composizioni** - i tratti principali con il numero di campioni, oggetti, alternative, emblemi, impianti, inizio partita e cosa cambiano le altre varianti. Le preferite si fissano con la stella
- **Fase finale** - chi entra ai livelli 9 e 10 e chi sostituisce chi
- **Sblocchi** - la regola di ogni campione bloccato, i tuoi progressi quando la scacchiera li mostra e chi schierare per riuscirci. Per Smeech anche chi scambiare per uno scontro
- **Encounter** - cosa ha di speciale questa partita, letto dallo schermo. In Tocker's Trials non c'è, quindi lì non viene chiesto
- **Team Planner** - il codice della composizione viene copiato quando la scegli, pronto da incollare nel gioco
- **Double Up** - una lista di composizioni a parte, secondo la posizione media in quella modalità. Durante una partita così anche i voti la seguono
- **Schede rapide** - probabilità del negozio, mani di Twisted Fate, sfere, trucchi nascosti e cronologia della partita, in schede e con immagini
- **Quattro viste** - tre che stanno sopra il gioco: Completa con tutti i motivi, Compatta con i prossimi tre passi e il tuo piano, o una Barra che dice solo il prossimo passo. Larga è una finestra per un secondo monitor, con tutto fianco a fianco. La freccia nell'angolo riduce il pannello a barra e lo riapre
- **Aggiornamenti** - una nuova versione si installa da sola e parte la volta dopo

Inglese, tedesco, spagnolo, francese, italiano, polacco e portoghese brasiliano. Fatto per Tocker's Trials, classificate e Double Up.

### Spento all'inizio

Riot non permette ad altri programmi di dare consigli in base allo stato della partita né di mostrare gli avversari. Queste funzioni lo fanno, quindi restano spente finché non le accendi nelle impostazioni, a tuo rischio.

**Consigli**

- **Cosa viene prima** - il pannello ordina i consigli in base a ciò che non può aspettare: una scelta aperta, poi negozio, scacchiera, oggetti e oro. Il primo passo è in risalto, ciò che ha tempo sta sotto. Durante uno scontro i cambi sulla scacchiera aspettano la fine, e prima di un carosello salgono i componenti
- **Negozio** - un'etichetta sopra le carte che vale la pena comprare, con il motivo: nel piano, coppia, stella, sblocca qualcuno
- **Oggetti** - cosa costruire e per chi, più oggetti validi se il migliore non è possibile e quale componente cercare. Riduzione di cure, armatura o resistenza magica non viene consigliata due volte. Segnala anche gli oggetti sul campione sbagliato, e una rimozione oggetti in panchina viene prima della vendita
- **Artefatti, oggetti radiosi ed emblemi** - a chi dare ciò che hai in panchina, in base a come sono finite le partite con quegli oggetti. Un emblema può anche liberare un posto: il pannello dice chi non serve più e chi è meglio
- **Scacchiera** - chi dalla panchina o dal negozio la migliorerebbe: per il livello successivo di un tratto, per il piano o come campione da 5 a fine partita
- **Oro** - quando salire di livello, quando e per chi cercare, fino a tre campioni insieme, e la probabilità della prossima copia e di tutte quelle che mancano
- **Tre stelle di un campione da 4 o 5** - quante copie mancano, quante ne hanno gli altri e la probabilità con tutto il tuo oro. Contro altri solo quando quasi tutta la lobby è al livello 7 o 8
- **Composizioni adatte** - in base a campioni, oggetti, artefatti, emblemi ed encounter, con un piano B
- **Impianti e scelta degli oggetti** - la scelta migliore per la tua composizione. Con Pandora's Items contano di più gli impianti che danno oggetti, e il pannello dice quale componente tenere

**Avversari e probabilità**

- La probabilità di battere ogni avversario, cosa gioca, con ritratti e stelle, AD o AP, e chi ha i tuoi campioni
- Un avviso quando qualcuno è vicino alle tre stelle su un campione da 4 o 5, e quante copie devi tenere per impedirlo

**Chi c'è nella lobby**

- Rango, posizione media e ultime posizioni, carry preferiti con ritratti, one-trick e la loro posizione con quel campione, tutto all'inizio della partita, e chi vorrà probabilmente i tuoi campioni. Per questo i nomi degli altri giocatori vanno a [tactics.tools](https://tactics.tools/), che ha i loro profili pubblici

## Leggero

| | Un core della CPU | |
|---|---|---|
| In attesa del gioco | 0,01% | |
| Momento tranquillo di una partita | 2,3% | |
| Oro e negozio cambiano di continuo | 3,7% | |
| Tutto lo schermo lampeggia | 11% | |
| Memoria | | 48 MB |
| Download | | 1,4 MB |

Misurato nel test automatico su una macchina di GitHub, a 1920x1080. Il programma guarda poche piccole parti dello schermo e ne legge una solo dopo che è cambiata. Animazioni, trasparenza e transizioni si spengono una per una.

## Per iniziare

1. Scarica `TFT-Live.zip` da [Releases](https://github.com/enviGit/tft-live-overlay/releases) ed estrailo.
2. Imposta il gioco su **finestra senza bordi**.
3. Avvia `TFT Live.exe`. Non è firmato, quindi Windows potrebbe avvisarti. Tienilo in una cartella tutta sua: lì finiscono impostazioni, immagini e aggiornamenti.
4. Scegli una composizione nel pannello e gioca. Trascina il pannello dalla parte superiore dove vuoi: il programma legge il gioco che c'è dietro.

Richiede Windows 10 o 11 a 64 bit; per leggere dietro il pannello serve la versione 2004 o successiva. Immagini e composizioni vengono scaricate al primo avvio. Gli aggiornamenti arrivano da questo repository e si possono disattivare. L'italiano si sceglie nelle impostazioni.

**F8** nasconde e mostra tutto.

Il programma prende il tasto di vendita dalle scorciatoie del gioco, quindi nota subito le vendite. Puoi anche sceglierlo nelle impostazioni. Guarda solo questo tasto, durante la partita.

## Stato

È una versione iniziale. È stata provata su partite registrate e su una partita simulata; le prove in partite vere sono appena cominciate. Se qualcosa non va, apri una issue con uno screenshot. Con «Visibile negli screenshot» nelle impostazioni si vedrà anche il pannello.

Un `?` significa che un valore non è stato letto. Gli encounter vengono riconosciuti solo con il gioco in inglese o in polacco; nelle altre lingue scegli il tuo dall'elenco. I suggerimenti delle guide restano nella lingua della fonte, quasi sempre l'inglese.

## Come funziona

Il programma legge tre file che il client di TFT scrive da solo, la tua regione dalle impostazioni del client Riot e poche piccole parti dello schermo. Non tocca la memoria del gioco, non inietta nulla, non intercetta la rete e non invia comandi al gioco. Non raccoglie niente: né rapporti, né statistiche, né account. Niente di una partita lascia il tuo computer, tranne i nomi degli altri se attivi la lobby. I dettagli, in inglese: [How it works](docs/how-it-works.md).

## Compilare

Servono Rust e gli strumenti di compilazione MSVC.

```sh
cargo build --release
cargo test
```

Per aggiungere una lingua, copia un file di [data/lang](data/lang), traducilo e aggiungi una riga a `LANGUAGES` in `src/lang.rs`. `python tools/check_texts.py` mostra cosa manca.

## Licenza e avvertenza

Il codice è sotto [licenza MIT](LICENSE). Nomi, immagini e numeri del gioco e i consigli delle guide sono di altri e la licenza non li comprende: [che cosa è di altri](THIRD-PARTY.md) (in inglese).

Progetto amatoriale non ufficiale. Non è affiliato, approvato o sponsorizzato nemmeno dalle fonti dei suoi dati.

TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
