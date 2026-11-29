# VoxForge — Agent Instructions

Authoritative rules for this repo. `CLAUDE.md` and other tool adapters
point here instead of duplicating policy.

## Scan, reuse, extend

- Run a focused scan before each change: search for existing DSP, preset,
  config, test, and doc code by path, symbol, behavior, and responsibility.
- Extend the canonical implementation. Never create a second helper,
  processing path, preset loader, config, or doc for the same role under a
  different name. Live and file modes share `voxforge-dsp::Vocoder`.
- Voices are data. A voice is one JSON file in `presets/`, embedded at
  build time. Control names and ranges live in `crates/dsp/src/param.rs`.
  Never hard-code a list of voices or the number of voices in code, tests,
  UI text or docs. After adding or renaming a voice, run
  `python tools/make_touchosc.py`.
- When replacing something, migrate every consumer and test, and remove
  the superseded path only when safe.

## Code standards

- No unexplained magic numbers, strings, booleans, or timeouts. Use named
  constants, typed constants, enums, or config objects.
- No dead code, commented-out legacy code, unused deps, or stale config.
- No silent fallbacks or placeholder production code. Invalid input raises
  a loud error; out-of-range presets are rejected, never silently replaced
  with defaults.
- No broad `any`, unchecked casts, or suppressed lints unless justified
  inline and recorded in `PLAN.md`. Suppressions name the exact rule and
  the reason.
- Every dependency needs a purpose, a compatibility check, and a security
  review. Pin versions in `Cargo.toml`; `Cargo.lock` stays committed.

## Tests and gates

- Run green → intended red → restored green drills for affected behavior
  and gates. A surviving mutation fails the work.
- Required gates before declaring work done:
  `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo build --release --workspace`,
  `cargo audit`, `cargo deny check`, `cargo machete`,
  `python tools/make_touchosc.py --check`, and
  `gitleaks detect --no-git --verbose`.
- Never claim passing tests from zero discovery or stale builds.

## Security

- Dependency and secret scanning stay wired in CI. `.env` stays in
  `.gitignore`; `.env.example` documents every required variable with zero
  real values.
- Audio and WAV data never leave the device. No telemetry.
- Recordings of real people used for measurement stay outside the
  repository and its release archives.

## Docs and planning

- Product contract changes update `PROJECT_BRIEF.md` first.
- Delivery steps live in `PLAN.md`. Notable changes update `CHANGELOG.md`.
- `README.md` commands must have been run successfully. Never ship false,
  unverified, or stale commands.

## Git

- Commit after green gates. One commit per logical group. Never rewrite
  history, amend, or force-push.
- `main` is protected. Work on a branch and open a pull request. It merges
  once the `quality`, `supply-chain` and `secrets` checks pass.
