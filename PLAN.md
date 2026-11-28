# VoxForge Plan

References the confirmed [`PROJECT_BRIEF.md`](./PROJECT_BRIEF.md). This file
defines how the brief is delivered. Update it when scope, stack, or gates
change.

## Implementation assumptions

- Solo maintainer (Randy) on Windows. No external approvals.
- Greenfield repo. No existing code to reuse.
- 0.1.0 beta: GUI plus CLI, live mic and WAV files, presets plus custom
  sliders. No macOS/Linux, no VST, no cloud.
- One DSP path for live and file modes. No duplicate processing.
- Fully offline at runtime. No telemetry, no network.
- User asked for professional quality; the core is a channel vocoder
  band filterbank plus pitch/formant/filter post chain. A phase-vocoder
  FFT path (`rustfft`) is deferred until listening tests show it is needed.

## Resolved technical decisions

| Decision | Choice | Source |
|---|---|---|
| Language | Rust 1.99.1, edition 2021 | `rustc --version` on this machine |
| Workspace | Cargo workspace, 3 crates | Shared DSP core avoids duplication |
| DSP crate | `voxforge-dsp` lib, no audio deps | Testable without hardware |
| Audio backend | `cpal` 0.18.2 | `cargo search cpal` (checked 2026-11-28) |
| CLI parser | `clap` 4.6.10 | `cargo search clap` (checked 2026-11-28) |
| GUI | `eframe` 0.37.0 + `egui` 0.37.0 | `cargo search egui/eframe` (checked 2026-11-28) |
| WAV input/output | `hound` 3.5.1 | `cargo search hound` (checked 2026-11-28) |
| Preset serde | `serde` 1.0.229 + `serde_json` 1.x | `cargo search serde`; JSON is human-readable |
| License | MIT | Public repo; `Cargo.toml` carries it |
| CI | GitHub Actions, Windows runner | Matches Windows-only brief |
| FFT | Deferred | Channel vocoder covers pro talkbox first; add `rustfft` 6.4.1 only if presets need it |

All versions are pinned in `Cargo.toml` and locked in `Cargo.lock`.
"Latest" is never used directly.

## Architecture

```text
voxforge-dsp    pure DSP: presets, channel filterbank, fx chain, WAV types
voxforge-cli    clap + hound: `voxforge-cli file --preset robot in.wav out.wav`
voxforge-gui    eframe/egui + cpal: preset buttons, sliders, live monitor
```

Data flow: input samples (f32) -> `dsp::process_block` -> output samples.
Live mode pulls blocks from CPAL; file mode reads a WAV, processes in
chunks, writes a WAV. Presets are JSON files loaded by both binaries.

## Milestones

### M1 — DSP core and CLI (file processing)

- Goal: presets are audibly correct and files process without hardware.
- Scope: `crates/dsp` (preset struct, 12-band channel vocoder with envelope
  following, pitch shift, formant filter, distortion, chorus, dry/wet mix),
  8 presets (robot, alien, monster, batman, cowboy, deep-monster, clean,
  singing), `crates/cli` WAV round-trip.
- Files: `Cargo.toml`, `crates/dsp/**`, `crates/cli/**`, preset JSONs.
- Steps: define `Preset` fields and defaults; implement band filterbank
  with biquad lowpasses, per-band gain from input envelope, carrier from
  a sawtooth plus noise mix; add post FX in fixed order; CLI flags
  `--preset`, `--input`, `--output`, `--list-presets`.
- Acceptance: synthetic sine input produces bounded output; each preset
  loads and processes without panic; CLI writes a valid WAV.
- Tests/red drills: unit tests per stage; red drill corrupts one preset
  JSON field and asserts CLI reports an error instead of silently using a
  default. Green-red-green evidence recorded below.
- Gates: `cargo fmt --check`, `cargo clippy -- -D warnings` (pedantic),
  `cargo test`, `cargo machete`.
- Docs/security/perf: README CLI section; no new deps beyond the table;
  file path is user-supplied, no privileged access.

### M2 — GUI and live mic

- Goal: one-click live voice changing under 50 ms.
- Scope: `crates/gui` — preset list, custom sliders, device picker, live
  start/stop, input level meter. CPAL duplex stream for monitor mode.
- Files: `crates/gui/**`, shared preset loader from M1.
- Steps: reuse `dsp::process_block` unchanged from M1; wire sliders to a
  live `Preset` clone via `Arc<RwLock<Preset>>`; measure block latency.
- Acceptance: speak to hear robot voice with no visible delay; preset
  switch is a single click; stop stream releases the device.
- Tests/red drills: tab-order and contrast manual check; red drill feeds
  NaN input and asserts the guard mutes rather than squealing.
- Gates: same as M1 plus manual listening log in this file.
- Docs: README GUI section; no telemetry.

### M3 — Polish, CI, and release prep

- Goal: public-ready 0.1.0 beta.
- Scope: GitHub Actions workflow, `deny.toml`, Dependabot, release notes,
  icon, `CHANGELOG.md` entry. No new features.
- Files: `.github/workflows/ci.yml`, `.github/dependabot.yml`, `deny.toml`,
  `README.md`, `CHANGELOG.md`.
- Steps: run all gates green; build release binaries; publish GitHub
  release with checksums.
- Acceptance: CI is green on `main`; release artifacts download and run.
- Tests/red drills: clippy failure drill (temporary misuse, then restore);
  gitleaks canary removed immediately.
- Gates: all Phase 2 gates below.

## Quality gates

| Gate | Command |
|---|---|
| Format | `cargo fmt --all -- --check` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` (pedantic in `Cargo.toml`) |
| Test (unit) | `cargo test --workspace` |
| Dead code | `cargo machete` |
| Security audit | `cargo audit` and `cargo deny check` (or record deferred) |
| Secrets | `gitleaks detect` (pre-commit and CI) |
| Build (release) | `cargo build --release --workspace` |

`quality` runs format, lint, and test. `quality:ci` adds machete, deny,
and audit. Pedantic clippy is intentional; per-item `#[allow]` only with
a reason recorded here.

## Red-drill evidence

| Drill | Intended failure | Restoration | Status |
|---|---|---|---|
| Bad preset JSON | CLI errors, never silent-default | Restore valid JSON, CLI green | Pass 2026-11-28: out-of-range pitch and malformed JSON both exited 1 with clear errors; valid preset restored to exit 0 |
| NaN / Inf input | Output muted, no squeal | Valid input, output nominal | Pass 2026-11-28: `nan_input_is_muted_not_propagated` green |
| Clippy misuse | `cargo clippy` fails non-zero | Fix lint, clippy green | Pass 2026-11-28: pedantic lints failed first, fixed, now green with `-D warnings` |
| Gitleaks canary | Secret reported | Delete canary, scan clean | Pass 2026-11-28: `AKIA…` canary found (exit 1), removed, clean (exit 0). Note: `gitleaks detect --no-git` scans `target/` too; CI uses `gitleaks git` full history plus the action |
| cargo audit | Vulnerabilities fail | Remove vulnerable dep | Pass 2026-11-28: exit 0; 4 unmaintained transitive warnings (ttf-parser, zbus_names, zvariant, zvariant_derive via egui) tracked |
| cargo deny | Bad license or vuln fails | Fix `deny.toml` | Pass 2026-11-28 after two config fixes: 0.19 schema uses `[advisories] ignore` only (lint keys removed); allow list includes transitive BSL-1.0, OFL-1.1, Ubuntu-font-1.0 |

Deferred gates (owner: Randy, blocking M3 cert until installed):

- `cargo-machete` is not installed on this machine, so the dead-dependency
  gate has not run. Install with `cargo install cargo-machete` before
  claiming M1 done.
- Codex Security workflow (`.github/workflows/codex-security.yml`) needs
  the `CODEX_SECURITY_API_KEY` secret and a reviewed Action SHA from an
  `openai/codex-security` release before it can run. See
  [`GITHUB-SETUP.md`](./GITHUB-SETUP.md).

## Open non-product questions

- Final GitHub repo URL (owner: Randy, due: at first push).
- Whether to purchase a Windows codesign certificate (deferred past beta).

## Definition of done

A milestone is complete only when its cert checklist passes: acceptance
criteria observed, tests and drills green, gates green, docs updated,
`CHANGELOG.md` entry written, and listening notes filed for audio.

## M2 listening notes

Pending.
