# TFT Live Overlay

TFT companion that updates by itself during a match. No ads, no paid features. Read `docs/how-it-works.md` before adding a data source.

## Hard limits

- Written from scratch. No code, graphics, name or API of other companions, and no patched clients.
- No game memory access, no injection, no network interception, no input sent to the game.
- Game files are opened read-only and shared, so the client can rename and delete them.
- `TFT.log` also holds sign-in data and chat. Parse known lines only. Never store, print or send a raw line, a Riot ID, a PUUID or a game ID.
- Live data and advice are separate modules. Showing data must work with advice switched off.
- Tips and rivals go beyond Riot's policy for third-party tools. The owner wants them; each keeps its own switch in the settings.

## Performance

- Staying light is a feature. Measure the CPU time of every live source and keep the numbers in the README true.
- No full-screen scans on a timer. Read a small area, compare it, and recognise text only after a change.
- Nothing runs when TFT is not running, apart from a rare check whether it started.

## Texts

- English is the default language and Polish the second one. Every text on show needs both, side by side in `tr(...)`.
- Code, comments and documents are in English. `README.pl.md` is the only Polish document; change it together with `README.md`.

## Working here

- The target is always `x86_64-pc-windows-msvc`. Prefer pure Rust or `windows` crate APIs over C and C++ dependencies.
- CI runs fmt, clippy, tests and `tools/smoke.ps1`, which starts the real `.exe` against a simulated match and saves screenshots.
- `data/game.json` is made by `tools/make_data.py` from the data of [tft-lite-overlay](https://github.com/enviGit/tft-lite-overlay). Never edit it by hand.
- Places on the screen come from recorded games at 1920x1080 and are fractions of the window.
- The icon is drawn in `assets/icon.svg` (`icon-small.svg` for small sizes). `tools/make_icon.py` renders the rest.
