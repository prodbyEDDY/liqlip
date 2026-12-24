# tinyasr, vendored

- Source: https://github.com/dkaraush/tinyasr, commit `39021c5372df3d311c9968583c60331e03ab097b` (2026-12-23).
- License: GPL-3.0-or-later (`LICENSE`), copyright of the tinyasr authors.
- Copied: `src/`, `Cargo.toml`, `LICENSE`. Left out: models, benchmarks, the web demo, the C headers.
- Why not crates.io: `tinyasr` 0.1.0 there is older (no `context.rs`, slower kernels). Why not a git
  dependency: the repository carries ~2 GB of model history.

## Changes made for Liqlip (2026-12-24)

`src/session.rs`, each marked `Liqlip:`

1. `REFRESH` 5120 → 2560: the open sentence is decoded again every 0.16 s instead of 0.32 s. The
   library still slows down by itself when a decode takes too long.
2. `Session::replay`: like `push`, for audio that was said already; decodes again only when the
   sentence has grown by half.
3. `finish` does not ask the end-of-turn head about the last sentence (`close_last`): half the time,
   and the ending stays as the model wrote it instead of "...".

`Cargo.toml`: `[profile.release]` removed (Cargo ignores it in a dependency) and `crate-type` is `rlib` only, dead code is allowed.

To update: copy the same files from a newer commit, repeat these changes, run
`cargo test --lib loads_and_decodes -- --ignored --nocapture` (docs/dictation.md §4.2).
