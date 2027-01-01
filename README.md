# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

A companion for Teamfight Tactics that follows the match by itself. One native `.exe` written in Rust: no keys to press, no ads, no Overwolf, no browser engine.

**English** · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Polski](README.pl.md) · [Português](README.pt.md)

![Plan of a comp drawn on the board, shop tips and the panel](docs/plan.png)

![Three views of the panel and the guide of a comp](docs/panels.png)

<sub>Pictures from the automated test, which plays a simulated match on an empty background.</sub>

## Features

- **Plan on the board** - where each champion of your comp stands and what it wears, drawn small enough to see the board. It goes away while you fight and is back right after. The idol of Rock and the instruments of Beach Pop are there too, when the guide places them
- **Augments** - a grade from S to D under each card. One that is about a trait you do not play says so instead
- **Item choices** - grades under the cards of an anvil or a chest, with the champions of your comp that want each item
- **Augments that move champions** - with Twin Guardians, Find Your Center or Strange Duet the plan on the board changes its places
- **Comps** - the main traits with their numbers, items, replacements, emblems, augments, an early game, and what other variants do differently. Pin your favourites with the star
- **Late game** - who joins on level 9 and 10, and who takes whose place
- **Unlocks** - the rule for every locked champion, your progress where the board can tell, and who to field for it. For Smeech that includes whom to swap for one fight
- **Encounter** - what is special in this match, read from the screen. Tocker's Trials has none, so nobody is asked there
- **Team Planner** - the code of your comp is copied when you choose it, ready to paste into the game
- **Double Up** - its own list of comps, sorted by the average place there. During such a match the grades follow it as well
- **Cheat sheets** - shop odds, Twisted Fate hands, loot orbs, hidden tricks and the history of the match, on tabs and with pictures
- **Four views** - three that lie on the game: Full with every reason, Compact with the next three steps and your plan, or a Bar that only names the next step. Wide is a window for a second monitor, with everything side by side. The arrow in the corner folds the panel into the bar and back
- **Updates** - a new version installs itself and starts the next time

English, German, Spanish, French, Italian, Polish and Brazilian Portuguese. Made for Tocker's Trials, Ranked and Double Up.

### Switched off at first

Riot does not allow other programs to advise by the state of the game or to show opponents. These features do that, so they stay off until you switch them on in the settings, at your own risk.

**Tips**

- **What comes first** - the panel sorts its tips by what cannot wait: an open choice, then the shop, the board, items and gold. The first step stands out, and what has time stands below. During a fight the moves on the board wait for its end, and components move up before a carousel
- **Shop** - a label above the cards worth buying, and why: in plan, pair, star up, unlocks another champion
- **Items** - what to build and for whom, a choice of good items when the best one is out of reach, and which component to look for next. Less healing, armor or magic resist is not suggested twice. Items that sit on the wrong champion are pointed out as well, and a remover from your bench comes before selling anybody
- **Artifacts, radiant items and emblems** - who should get what lies on your bench, by how matches ended with it. An emblem can also free a place: the panel says who is not needed any more and who is better
- **Board** - who on the bench or in the shop would make it better: for the next step of a trait, for the plan, or a 5-cost late in the match
- **Gold** - when to level, when to roll and for whom, up to three champions at once, and the chance to hit the next copy and all that are missing
- **Three stars of a 4- or 5-cost** - how many copies are missing, how many others hold and the chance with all of your gold. Against others only once most of the lobby is on level 7 or 8
- **Comps that fit** - by your champions, items, artifacts, emblems and the encounter, with a plan B
- **Augments and item choices** - the best pick for your comp. With Pandora's Items, augments that give items count more, and the panel names the component to hold on to

**Rivals and chance**

- The chance to win against each opponent, what they play with portraits and stars, AD or AP, and who holds your champions
- A warning when somebody is close to three stars on a 4- or 5-cost, and how many copies you have to hold to stop it

**Who is in the lobby**

- Rank, average and last places, favourite carries with portraits, one-tricks and their place with that champion, all at the start of a match, and who is likely to want your champions. For this the names of the other players go to [tactics.tools](https://tactics.tools/), which has their public profiles

## Light on resources

| | One CPU core | |
|---|---|---|
| Waiting for the game | 0.01% | |
| Calm part of a match | 2.0% | |
| Gold and shop change all the time | 3.7% | |
| Everything on the screen flickers | 11% | |
| Memory | | 48 MB |
| Download | | 1.4 MB |

Measured in the automated test on a GitHub machine at 1920x1080. The program looks at a few small parts of the screen and reads one only after it changed. Animations, transparency and transitions can be switched off one by one.

## Getting started

1. Download `TFT-Live.zip` from [Releases](https://github.com/enviGit/tft-live-overlay/releases) and unpack it.
2. Set the game to **Borderless**.
3. Run `TFT Live.exe`. It is not signed, so Windows may warn you. Keep it in a folder of its own: settings, icons and updates go there.
4. Choose a comp in the panel and play. Drag the panel anywhere by its upper part: the program reads the game behind it.

Needs 64-bit Windows 10 or 11; reading behind the panel needs version 2004 or newer. Icons and comps are downloaded on the first start. Updates come from the releases of this repository and can be switched off in the settings.

**F8** hides and shows everything.

The program takes the key that sells from the hotkeys of the game, so it notices sales at once. You can also choose the key in the settings. It looks at this one key only, during a match.

## Status

An early version. It was checked on recorded games and on a simulated match; tests in real matches are only starting. If something is wrong, open an issue with a screenshot. "Visible in screenshots" in the settings makes the panel show up on it.

A `?` means that a value could not be read. Encounters are recognised in English and Polish games only; in other languages choose yours in the list. Hints in the guides stay in the language of their source, which is mostly English.

## How it works

The program reads three files that the TFT client writes by itself, your region from the settings of the Riot Client, and a few small parts of the screen. It does not touch the memory of the game, inject anything, intercept the network or send input to the game. It collects nothing: no reports, no statistics, no accounts. Nothing about a match leaves your computer, except for the names of the others when you switch the lobby on. The details are in [How it works](docs/how-it-works.md).

## Building

Requires Rust and the MSVC build tools.

```sh
cargo build --release
cargo test
```

To add a language, copy a file in [data/lang](data/lang), translate it and add a line to `LANGUAGES` in `src/lang.rs`. `python tools/check_texts.py` lists what is missing.

## License and disclaimer

The code is free to use under the [MIT license](LICENSE). Names, pictures and numbers of the game and the hints of the guides belong to others, and the license does not cover them: see [what belongs to others](THIRD-PARTY.md).

This is an unofficial fan project. It is not affiliated with, endorsed by or sponsored by any of the sources behind the data it uses either.

TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
