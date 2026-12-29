# Instructions for coding agents

`pcsckit` is a Rust workspace (edition 2024, MSRV 1.85). Read `docs/layout.md` before adding modules.

## Commands

Run these from this directory; all four must pass before a change is done.

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo doc --no-deps

## Invariants

- `unsafe` is forbidden by the lint table in `Cargo.toml`. The one exception is `crates/pcsckit-sys`, which holds system
  calls and nothing else: keep logic out of it.
- The system's integer types differ between Windows and Linux, so run clippy for both: from Windows, also with
  `--target x86_64-unknown-linux-gnu`.
- No third-party dependency: this crate has none.
- Cite the specification by part and section.
- Never run `cargo fmt` or `cargo clippy --fix` outside this directory.
- Do not raise `rust-version` without updating `clippy.toml`, `docs/msrv.md` and CI together.
- Do not add a dependency without saying why in the commit message.
- Write scratch output outside the repository; `git add -A` will commit it.
- A test that cannot fail is not a test: break the code once, watch it fail, revert.
- Commit messages carry no AI attribution trailer.
