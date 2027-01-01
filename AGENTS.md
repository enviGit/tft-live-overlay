# TFT Live Overlay

TFT companion that updates by itself during a match. No ads, no paid features. Read `docs/how-it-works.md` before adding a data source.

## Hard limits

- Written from scratch. No code, graphics, name or API of other companions, and no patched clients.
- No game memory access, no injection, no network interception, no input sent to the game.
- The program asks Windows about one key only: the one that sells in the game, during a match, with the game in front. Which one it is stands in the hotkeys file of the game (`src/hotkeys.rs`, that line only), unless the player chooses it. No keyboard hooks, no other keys. F8 is a registered hotkey.
- Over the game, the place of the mouse pointer is read for one purpose: which augment was taken, only while a choice of augments is open. No mouse buttons of the game.
- Game files are opened read-only and shared, so the client can rename and delete them.
- `TFT.log` also holds sign-in data and chat. Parse known lines only. Never store, print or send a raw line, a Riot ID, a PUUID or a game ID.
- One exception for Riot IDs: "Who is in the lobby" looks up the other players on tactics.tools. It has its own switch, off at first, and the settings say what is sent. Never the own name, never on the disk, and tests use made-up players with `TFT_LIVE_PROFILES`.
- Live data and advice are separate modules. Showing data must work with advice switched off.
- Tips and rivals go beyond Riot's policy for third-party tools. The owner wants them; each keeps its own switch in the settings, and both are off until the player switches them on.
- Nothing is collected: no reports, no logs of matches, no statistics.
- Read the terms of a site before the program downloads from it. A site that forbids automated access is out, however good its data is. What is copied into the repository is listed in `THIRD-PARTY.md`, and so is every library.

## Performance

- Staying light is a feature. Measure the CPU time of every live source and keep the numbers in the README true.
- Only the thread in `src/sight.rs` copies and reads the screen. The thread of the window never waits for it.
- The CPU time does not show what a copy of the screen costs the graphics card, and the machines of CI have none. The `CPU` lines of the smoke test count the copies. Keep them few, and keep `src/lens.rs` free of GDI copies where Desktop Duplication works.
- `tools/smoke.ps1` measures how long a change takes to show up in the panel, in the lines with `TIME`. Compare them before and after a change to the scanning.
- No full-screen scans on a timer. Read a small area, compare it, and recognise text only after a change.
- Nothing runs when TFT is not running, apart from a rare check whether it started.

## Texts

- English is the default language and stands in the code: `tr("...")`, or `fill("... {name}", ...)` with values. Every other language is a file in `data/lang`. A new text of the program needs a line in each of them; `python tools/check_texts.py` lists what is missing, and CI fails without it.
- Texts from the data are shown in English where a language has none. Hints of guides change with every patch and stay in the language of their source: do not translate them.
- Names by the ids of the game and the lines of the cheat sheets are put there by `tools/make_data.py`.
- Code, comments and documents are in English. Only the README exists in every language of the program: change `README.*.md` together with `README.md`, and use the words of the program from `data/lang`.

## Working here

- The target is always `x86_64-pc-windows-msvc`. Prefer pure Rust or `windows` crate APIs over C and C++ dependencies.
- CI runs fmt, clippy, tests and `tools/smoke.ps1`, which starts the real `.exe` against a simulated match and saves screenshots. It runs on Windows Server 2025, which is close to Windows 11, and on 2022, which behaves like Windows 10.
- `data/game.json` is made by `tools/make_data.py` from the data of [tft-lite-overlay](https://github.com/enviGit/tft-lite-overlay). Never edit it by hand.
- A release has one file, `TFT-Live.zip` with `TFT Live.exe` and `LICENSE.txt`. The updater looks for these names. The build workflow makes a draft of it when it is started with `release`; write the notes and publish it by hand.
- Places on the screen come from recorded games at 1920x1080 and are fractions of the window.
- The icon is drawn in `assets/icon.svg` (`icon-small.svg` for small sizes). `tools/make_icon.py` renders the rest.
