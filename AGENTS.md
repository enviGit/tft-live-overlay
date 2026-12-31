# TFT Live Overlay

Own TFT companion that updates by itself during a game. No ads, no paid features. Sources and Riot's rules are in `docs/research.md`; read it before adding a data source.

## Hard limits

- Written from scratch. No code, graphics, name or API of MetaTFT, and no patched clients.
- No game memory access, no injection, no network interception, no input sent to the game.
- Game files are opened read-only and shared, so the client can rename and delete them.
- `TFT.log` also holds sign-in data and chat. Parse known lines only. Never store, print or send a raw line, a Riot ID, a PUUID or a game ID.
- Live data and advice are separate modules. Showing data must work with advice switched off.
- Opponents' boards are in the client's file. Do not read or show them: Riot's TFT policy forbids it.

## Performance

- The gaming PC is old. Measure CPU time for every live source and write the number down.
- No full-screen scans on a timer. Read a small area, compare it, and recognise text only after a change.
- Nothing runs when TFT is not running, apart from a rare check whether it started.

## Working here

- The development machine is ARM64 and blocks compiled Rust programs, so GitHub Actions compiles and tests. The target is always `x86_64-pc-windows-msvc`.
- The repository is private: Windows runners use up the account's monthly Actions minutes. Batch changes, avoid empty pushes.
- `C:\Projects\tft-lite-overlay` is a read-only reference. Copy code from it, never edit it here.
- Commit as `enviGit <80624809+enviGit@users.noreply.github.com>`.
- Never write the exact hardware of the gaming PC into the repository.
- Do not make the repository or a release public without the owner's word.
