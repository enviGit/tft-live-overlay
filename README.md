# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

A companion for Teamfight Tactics that follows the match by itself. One native `.exe` written in Rust: no keys to press, no ads, no Overwolf, no browser engine.

[Polska wersja](README.pl.md)

![Plan of a comp drawn on the board, shop tips and the panel](docs/plan.png)

![The panel during a match, the guide of a comp and the list of locked champions](docs/panels.png)

<sub>Pictures from the automated test, which plays a simulated match on an empty background.</sub>

## Features

- **Plan on the board** - where each champion of your comp stands and what it wears. On a taken hex only the items and stars stay
- **Shop** - a label above the cards worth buying, and why: in plan, pair, star up, unlocks another champion
- **Items** - what to build and for whom, which components to look for, and replacements when the best item is out of reach. It does not suggest a second item for an effect that you already have
- **Augments** - a grade from S to D under each card and the best pick for your comp
- **Gold** - when to level, when to roll, and the chance to hit
- **Comps** - ones that fit what you have, with a plan B, items, augments and an early game
- **Unlocks** - the rule for every locked champion, with your progress where the board can tell
- **Rivals** - the chance to win against each opponent and who holds your champions
- **Team Planner** - the code of your comp is copied when you choose it, ready to paste into the game
- **Cheat sheets** - loot orbs, Twisted Fate hands, shop odds, hidden tricks, and the history of the match
- English and Polish

Made for Tocker's Trials, Ranked and Double Up.

## Light on resources

| | One CPU core | |
|---|---|---|
| Waiting for the game | 0.01% | |
| Calm part of a match | 0.5% | |
| Gold and shop change all the time | 1.5% | |
| Memory | | 57 MB |
| Download | | 0.8 MB |

Measured in the automated test on a GitHub machine at 1920x1080. The program looks at a few small parts of the screen and reads one only after it changed. Animations, transparency and transitions can be switched off one by one.

## Getting started

1. Download the zip from [Releases](https://github.com/enviGit/tft-live-overlay/releases) and unpack it.
2. Set the game to **Borderless**.
3. Run `tft-live-overlay.exe`. It is not signed, so Windows may warn you.
4. Choose a comp in the panel and play. Drag the panel anywhere: the program reads the game behind it.

Needs 64-bit Windows 10 or 11; reading behind the panel needs version 2004 or newer. Icons and comps are downloaded on the first start.

**F8** hides and shows everything.

## Status

An early version. It was checked on recorded games and on a simulated match; tests in real matches are only starting. If a number is wrong, open an issue with `tft-live-report.txt`, which lies next to the program after a match. It holds no names or IDs of players.

A `?` means that a value could not be read.

## How it works

The program reads two files that the TFT client writes by itself, and a few small parts of the screen. It does not touch the memory of the game, inject anything, intercept the network or send input to the game. The details are in [How it works](docs/how-it-works.md).

**Riot's rules.** Riot does not approve of third-party tools that advise by the state of the game or show opponents. Shop and item tips, the chance to win and rivals do that. You use them at your own risk. "Tips" and "Rivals and chance" in the settings switch them off.

## Building

Requires Rust and the MSVC build tools.

```sh
cargo build --release
cargo test
```

## Disclaimer

This is an unofficial fan project. It is not affiliated with, endorsed by or sponsored by Riot Games or any of the sources behind the data it uses.
