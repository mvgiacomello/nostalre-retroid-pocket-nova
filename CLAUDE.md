# nostalRE client: how to work here

The game: a native Rust client on wgpu, for Android and the desktop. This is the fork for the Retroid Pocket Nova, built as
the `client/` submodule of its launcher, which has the Makefile, the servers and the rules that hold for all parts.

| Path | What |
| --- | --- |
| `client/` | The program: events, input, scenes, overlays, audio, `config.rs` |
| `lib/game` | Game state and rules, key bindings (`keybinding.rs`), the pad (`pad.rs`), tables |
| `lib/network` | Packets and sessions for kRO's 2025-07-16 protocol; `lib/network/data` is dumped from the server |
| `lib/renderer`, `lib/effects` | Drawing: maps, sprites, effects, shaders |
| `lib/formats`, `lib/resources` | GRF, SPR, ACT, RSM and the other formats; finding files |
| `lib/ui-core`, `lib/ui-component` | The windows |
| `rust-ro/` | Packet structures and enums, from rust-ro |
| `docs/configuration.md` | Every key of `config.json` |

- **Generated, never edited by hand:** `lib/game/src/*_tables.rs`, `skill_enums.rs`, `effect_id.rs`, `lib/network/data`. The
  launcher's `make generate` writes them.
- Game files are untrusted input: a broken or missing one is a warning in the log and a fallback, never a panic.
- Everything must work with the pad alone, with touch, and at 960x1280 as well as on a wide screen.
- New `config.json` keys need a default that keeps old files working, and a line in `docs/configuration.md`.
- Comments from upstream name notes and scripts of the original author that are not published (`nostalre-*.md`, `kro-exe`,
  `kro_ids.py` and others). What those made is edited by hand here.
- No game files or anything extracted from them, screenshots with game art included. Record third-party code in `NOTICE`.
- Keep the diff against upstream (`si-klyde/nostalre`) small; comments say why.

Before a commit: `cargo test --workspace`, then `scripts/lint.sh rustfmt clippy` in the launcher. That checks the format of what
changed and only clippy's errors: upstream's code has many warnings, which are not ours to clean up. Changes to packets also
need the launcher's `make test-integration`, which logs in to real servers.
