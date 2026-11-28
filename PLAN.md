# VoxForge Plan

References the confirmed [`PROJECT_BRIEF.md`](./PROJECT_BRIEF.md). This file
defines how the brief is delivered. Update it when scope, stack, or gates
change.

## Implementation assumptions

- Solo maintainer (Randy) on Windows. No external approvals.
- M1–M3 established the shared engine, CLI and desktop studio. M4 extends them.
- 0.1.0 beta: GUI plus CLI, live mic and WAV files, presets plus custom
  sliders. No macOS/Linux, no VST, no cloud.
- One DSP path for live and file modes. No duplicate processing.
- Audio and MIDI work offline. Optional OSC carries controls and meter values on a user-selected private interface.
- User asked for professional quality; the core is a channel vocoder
  band filterbank plus pitch/formant/filter post chain. M4 uses overlap-add spectral-envelope resynthesis after testing the original filter bank on narration.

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
| FFT | `rustfft` 6.4.1 | Narration tests exposed indistinct consonants and poor word recognition in the earlier filter bank |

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

Deferred gates (owner: Randy):

- Codex Security workflow (`.github/workflows/codex-security.yml`) now
  pins the reviewed SHA `02c70601a70dde2d1c9c9867d4ead298370890d1`
  (action-v0.11.0). It still needs the `CODEX_SECURITY_API_KEY` secret
  before real scans run. See [`GITHUB-SETUP.md`](./GITHUB-SETUP.md).
- `cargo-machete` 0.10.1 installed 2026-11-28; `cargo machete` reports
  no unused dependencies (exit 0).

## Open non-product questions

- Final GitHub repo URL (owner: Randy, due: at first push).
- Whether to purchase a Windows codesign certificate (deferred past beta).

## Definition of done

A milestone is complete only when its cert checklist passes: acceptance
criteria observed, tests and drills green, gates green, docs updated,
`CHANGELOG.md` entry written, and listening notes filed for audio.

## M2 listening notes

M4 adds offline comparisons on three real voice takes and a Windows audio routing check. Performer listening and physical round-trip latency measurements remain separate from speech-recognition and DSP tests.

## M4 — Live voice studio

Build on M1–M3. The shared DSP owns all sound shaping. The GUI audio module owns device I/O and clock conversion. The design module owns studio artwork and widget styling. Numeric conversions are limited to audio rates and bounded delay taps; the lock-free rtrb queue uses preallocated storage (MIT/Apache-2.0, Rust 1.38 minimum).

The profile covers 23 factory voices, keyboard and CC input, local recordings and optional OSC. Offline ASR compares the same excerpt before and after processing. Keep private recordings and audition exports out of Git. Native UI evidence uses AccessKit and Axe.Windows. The native audit tool is development-only. `midir` 0.11.2 (MIT), `rosc` 0.11.4 and `rustfft` 6.4.1 (MIT/Apache-2.0) build with the pinned workspace and are covered by audit and deny.

The DSP uses checked, bounded casts for FFT interpolation bins, fractional delay taps and audio rates. GUI conversions cover normalized interpolation and device rates. Existing CLI PCM casts clamp to full scale. Tests use short exact frame counts. Each numeric lint exception names its rule and bound at the operation.

<details><summary>M4 verification snapshot at commit 7e5b863</summary>

```json
{
  "schema_version": 1,
  "work": {
    "id": "M4",
    "title": "Live voice studio",
    "scope_revision": 3,
    "brief": "PROJECT_BRIEF.md",
    "brief_reason": null,
    "rules": [
      {
        "path": "AGENTS.md",
        "revision": "1"
      }
    ],
    "inputs": [
      "Cargo.toml"
    ],
    "environment": {
      "platform": "windows",
      "tools": {
        "python": "3.14.10",
        "rustc": "1.99.1",
        "cargo": "1.99.1"
      }
    }
  },
  "requirements": [
    {
      "id": "REQ-voices",
      "statement": "Resynthesize every factory voice, follow sung or spoken pitch in studio presets, and render polyphonic played carrier notes.",
      "priority": "critical",
      "acceptance": [
        "AC-voices"
      ],
      "superseded_by": null
    },
    {
      "id": "REQ-route",
      "statement": "Route processed audio, receive performance controls including eight learnable MIDI knobs and expose optional peer-restricted OSC with meter feedback.",
      "priority": "critical",
      "acceptance": [
        "AC-route"
      ],
      "superseded_by": null
    },
    {
      "id": "REQ-studio",
      "statement": "Deliver a responsive native studio with cohesive controls and test desktop accessibility using WCAG2ICT, AccessKit and Axe.Windows.",
      "priority": "critical",
      "acceptance": [
        "AC-studio"
      ],
      "superseded_by": null
    }
  ],
  "acceptance": [
    {
      "id": "AC-voices",
      "requirement": "REQ-voices",
      "given": "A repeatable voiced signal",
      "when": "Render through the shared processor",
      "then": "Character renders separate, studio voices resynthesize at the performed pitch with controlled dynamics, and played carrier notes determine the output. All 23 voices exclude the dry input waveform, and real narration remains recognizable in offline renders.",
      "checks": [
        "behavior",
        "red"
      ],
      "manual_reason": null
    },
    {
      "id": "AC-route",
      "requirement": "REQ-route",
      "given": "Two endpoints with independent clocks",
      "when": "Start, process and stop a session",
      "then": "The bounded bridge preserves timing across rates and sends processed frames to the selected endpoint. MIDI note events, including release and sustain, reach carrier control. MIDI bend and knob pickup affect the sound. A UDP peer can select voices, adjust the XY pad and receive two meters.",
      "checks": [
        "behavior",
        "red"
      ],
      "manual_reason": null
    },
    {
      "id": "AC-studio",
      "requirement": "REQ-studio",
      "given": "A narrow or wide studio window",
      "when": "Select a sound and operate the session controls",
      "then": "The selected sound, level feedback and device choices are visible and operable. Display playable piano keys and the chosen MIDI port. Controls have accessible names and state, sufficient contrast and usable targets. Exercise wide and reflowed layouts with the native scanner and Rust tests.",
      "checks": [
        "behavior",
        "red",
        "manual"
      ],
      "manual_reason": "Native Windows layout and keyboard interaction require an observed session."
    }
  ],
  "tasks": [
    {
      "id": "M4-voices",
      "purpose": "Deliver distinct synthesized voices and pitch-preserving vocal production.",
      "acceptance": [
        "AC-voices"
      ],
      "depends_on": [],
      "changes": [
        {"path": "crates/dsp/src/dsp.rs", "action": "modify"},
        {"path": "crates/dsp/src/preset.rs", "action": "modify"},
        {"path": "crates/dsp/src/error.rs", "action": "modify"},
        {"path": "crates/cli/src/main.rs", "action": "modify"},
        {"path": "presets/robot.json", "action": "modify"},
        {"path": "presets/alien.json", "action": "modify"},
        {"path": "presets/monster.json", "action": "modify"},
        {"path": "presets/deep-monster.json", "action": "modify"},
        {"path": "presets/cowboy.json", "action": "modify"},
        {"path": "presets/batman.json", "action": "modify"},
        {"path": "presets/clean.json", "action": "modify"},
        {"path": "presets/singing.json", "action": "modify"},
        {"path": "presets/voiceover.json", "action": "create"},
        {"path": "presets/vocal-double.json", "action": "create"},
        {"path": "presets/broadcast.json", "action": "create"},
        {"path": "crates/dsp/src/pitch.rs", "action": "create"},
        {"path": "assets/demo-24k.pcm", "action": "create"},
        {"path": "presets/android.json", "action": "create"},
        {"path": "presets/arcade.json", "action": "create"},
        {"path": "presets/detective.json", "action": "create"},
        {"path": "presets/dragon.json", "action": "create"},
        {"path": "presets/elder.json", "action": "create"},
        {"path": "presets/goblin.json", "action": "create"},
        {"path": "presets/herald.json", "action": "create"},
        {"path": "presets/mission-control.json", "action": "create"},
        {"path": "presets/pixie.json", "action": "create"},
        {"path": "presets/ringmaster.json", "action": "create"},
        {"path": "presets/synth-choir.json", "action": "create"},
        {"path": "presets/wraith.json", "action": "create"},
        {"path": "crates/dsp/src/spectral.rs", "action": "create"},
        {"path": "crates/dsp/Cargo.toml", "action": "modify"},
        {"path": "crates/cli/Cargo.toml", "action": "modify"}
      ],
      "status": "verified",
      "evidence": [
        "workspace-tests",
        "drill-dry",
        "drill-bend"
      ],
      "blocker": null,
      "superseded_by": null
    },
    {
      "id": "M4-route",
      "purpose": "Send processed audio to a selected recording or listening destination.",
      "acceptance": [
        "AC-route"
      ],
      "depends_on": [],
      "changes": [
        {"path": "crates/gui/src/audio.rs", "action": "create"},
        {"path": "crates/gui/Cargo.toml", "action": "modify"},
        {"path": "Cargo.lock", "action": "modify"},
        {"path": "crates/gui/src/midi.rs", "action": "create"},
        {"path": "crates/gui/src/osc.rs", "action": "create"},
        {"path": "crates/gui/src/mapping.rs", "action": "create"},
        {"path": "assets/VoxForge.touchosc", "action": "create"}
      ],
      "status": "verified",
      "evidence": [
        "workspace-tests",
        "drill-clock",
        "drill-osc"
      ],
      "blocker": null,
      "superseded_by": null
    },
    {
      "id": "M4-studio",
      "purpose": "Make voice selection, tuning and routing usable in a desktop window.",
      "acceptance": [
        "AC-studio"
      ],
      "depends_on": [],
      "changes": [
        {"path": "crates/gui/src/main.rs", "action": "modify"},
        {"path": "crates/gui/src/design.rs", "action": "create"},
        {"path": "crates/gui/src/keyboard.rs", "action": "create"},
        {"path": "crates/gui/src/accessibility.rs", "action": "create"},
        {"path": "tools/AccessibilityAudit/AccessibilityAudit.csproj", "action": "create"},
        {"path": "tools/AccessibilityAudit/Program.cs", "action": "create"},
        {"path": "tools/AccessibilityAudit/packages.lock.json", "action": "create"}
      ],
      "status": "verified",
      "evidence": [
        "workspace-tests",
        "windows-studio",
        "drill-name"
      ],
      "blocker": null,
      "superseded_by": null
    }
  ],
  "evidence": [
    {
      "id": "review",
      "acceptance": [
        "AC-route",
        "AC-studio",
        "AC-voices"
      ],
      "kind": "readiness",
      "status": "stale",
      "command": [],
      "method": "Reviewed canonical processing, routing, keyboard controls, legacy contracts and negative cases before changes.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": null,
      "artifact": {"path": "docs/verification/studio-review.md", "sha256": "eca0f7a72842fae3ae88bf60998753b0e489017e65b1aaa117599b24587d9526"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "c2fdd03e4102585e57bd70338fdfef562a4529a557405b53e0f6b5c2333336a5"}
      ],
      "scope_sha256": "08497cbccb727d86f29d1c2f0685a7e050f2d34e0a8e2bb692851e4a37f58fc1",
      "red": null,
      "reason": "Owner added MIDI and factory resynthesis. Re-review the expanded scope."
    },
    {
      "id": "review-midi",
      "acceptance": [
        "AC-route",
        "AC-studio",
        "AC-voices"
      ],
      "kind": "readiness",
      "status": "stale",
      "command": [],
      "method": "Reconciled MIDI reference, detected MPK mini 3, all-factory resynthesis, explicit natural option, offline demo, and physical input limitations.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": null,
      "artifact": {"path": "docs/verification/studio-review.md", "sha256": "a2e54895e9dd4f27f8c4ff05e0dc81ecc4746d68dcba36a2d2842b55e875391d"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "dae0f46222e0e20145ae1b55b97478bde6e6740deb1cafbef5909dc9d299628a"}
      ],
      "scope_sha256": "09294d57ed5e4765fb4cef2f0dd17dd8b7656ba4988f6927a8dfa5d450537b81",
      "red": null,
      "reason": "Expanded cast, OSC, native accessibility and empirical speech targets supersede this earlier scope."
    },
    {
      "id": "review-studio",
      "acceptance": [
        "AC-route",
        "AC-studio",
        "AC-voices"
      ],
      "kind": "readiness",
      "status": "pass",
      "command": [],
      "method": "Reviewed final scope, privacy boundary, actual recordings, controller requirements, signal routing and criteria for native accessibility.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": null,
      "artifact": {"path": "docs/verification/studio-review.md", "sha256": "a5fb0317b3879f02015b0fd112b7217161ec8e067b67f1eb34904b4c39c3a555"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"}
      ],
      "scope_sha256": "52df89cd4528fa2c3c8deeab827656596c82599386c2b66534a3b1f89d573237",
      "red": null,
      "reason": null
    },
    {
      "id": "workspace-tests",
      "acceptance": [
        "AC-voices",
        "AC-route",
        "AC-studio"
      ],
      "kind": "behavior",
      "status": "pass",
      "command": [
        "cargo",
        "test",
        "--workspace"
      ],
      "method": "Ran the full workspace tests, including spectral voices, MIDI and OSC routing, private AccessKit scenes at two widths, keyboard invocation, color contrast and aligned wave output.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/studio-tests.txt", "sha256": "955b1f19352f9fb026c904d7aa3d9fa9f49cc7e3f10fe2f94ac5af8f84001959"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
        {"path": "assets/VoxForge.touchosc", "sha256": "2bd81abb82ae166ed6e4788a9725f75ecfa0426c83e14ccf6c85e9e196250ca0"},
        {"path": "assets/demo-24k.pcm", "sha256": "65b36632dc42691d9ed354399ecc653210deda292107db50d7ffb8a48ce384e3"},
        {"path": "crates/cli/Cargo.toml", "sha256": "fa59b94ba77b7566a9bd03c48a6f26c6fe4a5a783b837ba150548d1968245628"},
        {"path": "crates/cli/src/main.rs", "sha256": "7f60504798abc49e882849b03886e86f10cf7e42c350bab25bca5f664fbeea7e"},
        {"path": "crates/dsp/Cargo.toml", "sha256": "dc6a0c7e44a6ba00fdb823ad0f9775a41c5fb3f568825fa582b0fcb82c14796d"},
        {"path": "crates/dsp/src/dsp.rs", "sha256": "42faf6d1834791c4dc1699b32b8bfe2c5762c308504e9bc2440dea232cb92e94"},
        {"path": "crates/dsp/src/error.rs", "sha256": "77f3261438ad3dd2c7d7f5ac4d23fe03d559c17e6440fc530437d49df6c159d5"},
        {"path": "crates/dsp/src/pitch.rs", "sha256": "78942563c0da5fb8697958cebca1c6aa8d58ffcbd7662ff730c84d5c4161dc88"},
        {"path": "crates/dsp/src/preset.rs", "sha256": "4208f3a43e5971d77d339fabb8567c04f0e06e78691b2058b13481a445d66599"},
        {"path": "crates/dsp/src/spectral.rs", "sha256": "c36ba73abade797dc24455b7e9f62d8b6ab9e959a71f80f505e106b38e8ba0a6"},
        {"path": "crates/gui/Cargo.toml", "sha256": "ca73e1e82542f420a198e8d01371540bdf821f1aa8eaaf87c8688bbcc1687958"},
        {"path": "crates/gui/src/accessibility.rs", "sha256": "84d850073d011108ddad833547b0e8bc5f5ea7f1ab28634a98dd24b352e3b8c1"},
        {"path": "crates/gui/src/audio.rs", "sha256": "9deb9e7b756c87108ef0b77c1eac7dbc52225b20148a98491eca41b0e434befb"},
        {"path": "crates/gui/src/design.rs", "sha256": "0fb105b95051c41f1deef70833ad22d3882f528c1b3acc55e4f14d146a2dfd71"},
        {"path": "crates/gui/src/keyboard.rs", "sha256": "119707d25c7f21a4320a501d7eb8ebe188d50ff4ca92bc66f1644edd53ab2c26"},
        {"path": "crates/gui/src/main.rs", "sha256": "542549916e8295eeb03c9ef5b6f0ab19af6eb006c8035abd5e33aa5b0f64f9e9"},
        {"path": "crates/gui/src/mapping.rs", "sha256": "3fee59521f2d0e4f595cb24f2e13f4dcb6240490c31bdd2a98f50287c23233d7"},
        {"path": "crates/gui/src/midi.rs", "sha256": "a0803f577f3b045839f039fa6e34c01a47625f28140c6c4e2b81687e0ae9cfba"},
        {"path": "crates/gui/src/osc.rs", "sha256": "86e464b36d6b540db3aa7ec1e36bc91341957360c35ab27e14419595fd4d0c89"},
        {"path": "presets/alien.json", "sha256": "99b9be72c1b82a8657c36ffc5770089dff39ffd5f76eafe1ed00f7bf7e412942"},
        {"path": "presets/android.json", "sha256": "c6f06c01794a9dff8747f23aec5a30c2fcd29847394d899f8704e475d29aa145"},
        {"path": "presets/arcade.json", "sha256": "4d94dddb2034a366c07beb871dd2e395b08e3a3d8cf486ea3c193525b5921dbd"},
        {"path": "presets/batman.json", "sha256": "37fe109789e62c18169533ba6b6d1f04624a01f5272fc7572e5dff879c709e48"},
        {"path": "presets/broadcast.json", "sha256": "f3fbab93e449c70334876363680b4a912620918e04641558eeebda0dfc799f7c"},
        {"path": "presets/clean.json", "sha256": "3ec5408e9c04e95d659f9a2022e0d4141682efc716f4f9da28858f3a9d871348"},
        {"path": "presets/cowboy.json", "sha256": "21a34ca74fa6413524086a5ea3a9ec5be2349aeac1ffc303ebc118186de81706"},
        {"path": "presets/deep-monster.json", "sha256": "e43948910283ef387b505813b203e8a1cfc1ea6da5962ea0db57a986028a42cc"},
        {"path": "presets/detective.json", "sha256": "1f2fa4251ef0e1f90350999858f856008a2554f375238bc44cd61da9eb3b2671"},
        {"path": "presets/dragon.json", "sha256": "8a8ce322e94dcbcef935630748cfd1af993e18bb370f24ac7628fd2e0455af9e"},
        {"path": "presets/elder.json", "sha256": "69e5689d46fb43531a4e9265a8b95f5ef850d4bd046376546d822bc8c73931bb"},
        {"path": "presets/goblin.json", "sha256": "00d0e992f8169576ab8e2f417e8b8986ac059ae7d6c925539f4626cf7d567ce3"},
        {"path": "presets/herald.json", "sha256": "8f3162ef2a9730b15866837d407731c4b29b676ca39910afeb32ed35dbd57055"},
        {"path": "presets/mission-control.json", "sha256": "b575269e0885cbae7731add32d0758bdbbb976089b7e070c4a32a6cf9b662954"},
        {"path": "presets/monster.json", "sha256": "03c8687e3cc307b8b3e4ebc9378bea79187a1f349adb99468cf6c1c05b6788cf"},
        {"path": "presets/pixie.json", "sha256": "374f2b40e5ccb1db719eb1b78a874f1bdaa2c27089f7f9e889c6a472852e83f5"},
        {"path": "presets/ringmaster.json", "sha256": "8d69ac98a8931401995139a104a04b2cffbc8321e8131138877bc7dd4680fce8"},
        {"path": "presets/robot.json", "sha256": "166f434dab41257bc0cd4b9f82ba048af7d0d9612af0a14e5d1642d994d34eb8"},
        {"path": "presets/singing.json", "sha256": "2ab5e1bab72c5069bfb0ded4d2f1308c1b461fd72ed09b6e28b036a74da0076b"},
        {"path": "presets/synth-choir.json", "sha256": "36fe071116d18f1a053dc0147d4de767b4018339f3cc4617167e851ede7e40af"},
        {"path": "presets/vocal-double.json", "sha256": "66c3095641308208f7302eff1632baebe754cc2557789a9bd5ce0335424e9f7c"},
        {"path": "presets/voiceover.json", "sha256": "b94a0f135f2dc9b1072629de25ac2cb006d370ebf187a53ebda9e35b2e381e34"},
        {"path": "presets/wraith.json", "sha256": "b5962d7ababe4c3c96ab0161cd008866b89288bd492f367d2ee45afa9a65bc74"},
        {"path": "tools/AccessibilityAudit/AccessibilityAudit.csproj", "sha256": "f5e30f40ed0d060e18cd11b416ec46c7b82e93746e4362c8161434493096f066"},
        {"path": "tools/AccessibilityAudit/Program.cs", "sha256": "79e3664a187dc2caea00722d501c4571c1216004a226432e06ca332398fbf38f"},
        {"path": "tools/AccessibilityAudit/packages.lock.json", "sha256": "425a1654a6da13bd721e7f8ef5a9330a9de1ac2c63f2eba66494a33436bde36c"}
      ],
      "scope_sha256": "52df89cd4528fa2c3c8deeab827656596c82599386c2b66534a3b1f89d573237",
      "red": null,
      "reason": null
    },
    {
      "id": "windows-studio",
      "acceptance": [
        "AC-studio"
      ],
      "kind": "manual",
      "status": "pass",
      "command": [],
      "method": "Inspected the native window, keyboard selection and high-zoom reflow. Compared actual private-desktop Axe.Windows audit reports for wide, expanded and narrow production rendering.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": null,
      "artifact": {"path": "docs/verification/studio-checks.md", "sha256": "cba1e4a7337c831de795b2b02389fa39b75e4b0593019bacf9225f4c436e7796"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
        {"path": "crates/gui/src/accessibility.rs", "sha256": "84d850073d011108ddad833547b0e8bc5f5ea7f1ab28634a98dd24b352e3b8c1"},
        {"path": "crates/gui/src/design.rs", "sha256": "0fb105b95051c41f1deef70833ad22d3882f528c1b3acc55e4f14d146a2dfd71"},
        {"path": "crates/gui/src/keyboard.rs", "sha256": "119707d25c7f21a4320a501d7eb8ebe188d50ff4ca92bc66f1644edd53ab2c26"},
        {"path": "crates/gui/src/main.rs", "sha256": "542549916e8295eeb03c9ef5b6f0ab19af6eb006c8035abd5e33aa5b0f64f9e9"},
        {"path": "tools/AccessibilityAudit/AccessibilityAudit.csproj", "sha256": "f5e30f40ed0d060e18cd11b416ec46c7b82e93746e4362c8161434493096f066"},
        {"path": "tools/AccessibilityAudit/Program.cs", "sha256": "79e3664a187dc2caea00722d501c4571c1216004a226432e06ca332398fbf38f"},
        {"path": "tools/AccessibilityAudit/packages.lock.json", "sha256": "425a1654a6da13bd721e7f8ef5a9330a9de1ac2c63f2eba66494a33436bde36c"}
      ],
      "scope_sha256": "e80a9461ce79a38020bd6472de2be61fab231ba0b16dc133c9ad4fec6df72806",
      "red": null,
      "reason": null
    },
    {
      "id": "drill-dry",
      "acceptance": [
        "AC-voices"
      ],
      "kind": "red",
      "status": "pass",
      "command": [
        "python",
        "-X",
        "utf8",
        "-u",
        "target/qc/red.py"
      ],
      "method": "Ran the named test in an isolated workspace, injected the defect, observed its assertion, restored the original bytes and rebuilt the same test.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/studio-drills.txt", "sha256": "65ad089a6c237a0762d50cd0bcb0cc8b86e6c5b79547d447e7e8144935883362"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
        {"path": "assets/demo-24k.pcm", "sha256": "65b36632dc42691d9ed354399ecc653210deda292107db50d7ffb8a48ce384e3"},
        {"path": "crates/cli/Cargo.toml", "sha256": "fa59b94ba77b7566a9bd03c48a6f26c6fe4a5a783b837ba150548d1968245628"},
        {"path": "crates/cli/src/main.rs", "sha256": "7f60504798abc49e882849b03886e86f10cf7e42c350bab25bca5f664fbeea7e"},
        {"path": "crates/dsp/Cargo.toml", "sha256": "dc6a0c7e44a6ba00fdb823ad0f9775a41c5fb3f568825fa582b0fcb82c14796d"},
        {"path": "crates/dsp/src/dsp.rs", "sha256": "42faf6d1834791c4dc1699b32b8bfe2c5762c308504e9bc2440dea232cb92e94"},
        {"path": "crates/dsp/src/error.rs", "sha256": "77f3261438ad3dd2c7d7f5ac4d23fe03d559c17e6440fc530437d49df6c159d5"},
        {"path": "crates/dsp/src/pitch.rs", "sha256": "78942563c0da5fb8697958cebca1c6aa8d58ffcbd7662ff730c84d5c4161dc88"},
        {"path": "crates/dsp/src/preset.rs", "sha256": "4208f3a43e5971d77d339fabb8567c04f0e06e78691b2058b13481a445d66599"},
        {"path": "crates/dsp/src/spectral.rs", "sha256": "c36ba73abade797dc24455b7e9f62d8b6ab9e959a71f80f505e106b38e8ba0a6"},
        {"path": "presets/alien.json", "sha256": "99b9be72c1b82a8657c36ffc5770089dff39ffd5f76eafe1ed00f7bf7e412942"},
        {"path": "presets/android.json", "sha256": "c6f06c01794a9dff8747f23aec5a30c2fcd29847394d899f8704e475d29aa145"},
        {"path": "presets/arcade.json", "sha256": "4d94dddb2034a366c07beb871dd2e395b08e3a3d8cf486ea3c193525b5921dbd"},
        {"path": "presets/batman.json", "sha256": "37fe109789e62c18169533ba6b6d1f04624a01f5272fc7572e5dff879c709e48"},
        {"path": "presets/broadcast.json", "sha256": "f3fbab93e449c70334876363680b4a912620918e04641558eeebda0dfc799f7c"},
        {"path": "presets/clean.json", "sha256": "3ec5408e9c04e95d659f9a2022e0d4141682efc716f4f9da28858f3a9d871348"},
        {"path": "presets/cowboy.json", "sha256": "21a34ca74fa6413524086a5ea3a9ec5be2349aeac1ffc303ebc118186de81706"},
        {"path": "presets/deep-monster.json", "sha256": "e43948910283ef387b505813b203e8a1cfc1ea6da5962ea0db57a986028a42cc"},
        {"path": "presets/detective.json", "sha256": "1f2fa4251ef0e1f90350999858f856008a2554f375238bc44cd61da9eb3b2671"},
        {"path": "presets/dragon.json", "sha256": "8a8ce322e94dcbcef935630748cfd1af993e18bb370f24ac7628fd2e0455af9e"},
        {"path": "presets/elder.json", "sha256": "69e5689d46fb43531a4e9265a8b95f5ef850d4bd046376546d822bc8c73931bb"},
        {"path": "presets/goblin.json", "sha256": "00d0e992f8169576ab8e2f417e8b8986ac059ae7d6c925539f4626cf7d567ce3"},
        {"path": "presets/herald.json", "sha256": "8f3162ef2a9730b15866837d407731c4b29b676ca39910afeb32ed35dbd57055"},
        {"path": "presets/mission-control.json", "sha256": "b575269e0885cbae7731add32d0758bdbbb976089b7e070c4a32a6cf9b662954"},
        {"path": "presets/monster.json", "sha256": "03c8687e3cc307b8b3e4ebc9378bea79187a1f349adb99468cf6c1c05b6788cf"},
        {"path": "presets/pixie.json", "sha256": "374f2b40e5ccb1db719eb1b78a874f1bdaa2c27089f7f9e889c6a472852e83f5"},
        {"path": "presets/ringmaster.json", "sha256": "8d69ac98a8931401995139a104a04b2cffbc8321e8131138877bc7dd4680fce8"},
        {"path": "presets/robot.json", "sha256": "166f434dab41257bc0cd4b9f82ba048af7d0d9612af0a14e5d1642d994d34eb8"},
        {"path": "presets/singing.json", "sha256": "2ab5e1bab72c5069bfb0ded4d2f1308c1b461fd72ed09b6e28b036a74da0076b"},
        {"path": "presets/synth-choir.json", "sha256": "36fe071116d18f1a053dc0147d4de767b4018339f3cc4617167e851ede7e40af"},
        {"path": "presets/vocal-double.json", "sha256": "66c3095641308208f7302eff1632baebe754cc2557789a9bd5ce0335424e9f7c"},
        {"path": "presets/voiceover.json", "sha256": "b94a0f135f2dc9b1072629de25ac2cb006d370ebf187a53ebda9e35b2e381e34"},
        {"path": "presets/wraith.json", "sha256": "b5962d7ababe4c3c96ab0161cd008866b89288bd492f367d2ee45afa9a65bc74"}
      ],
      "scope_sha256": "591c8a487316d8c1bf7a93a21fce95db216ec4b51e5e901fd21995ad09d97264",
      "red": {
        "mutation": "presets/cowboy.json: \"dry_mix\": 0, -> \"dry_mix\": 0.4,",
        "baseline_exit": 0,
        "mutated_exit": 101,
        "restored_exit": 0,
        "expected_diagnostic": "cowboy leaks the original mic waveform",
        "observed_diagnostic": "cowboy leaks the original mic waveform",
        "before": [
          {"path": "presets/cowboy.json", "sha256": "21a34ca74fa6413524086a5ea3a9ec5be2349aeac1ffc303ebc118186de81706"}
        ],
        "mutated": [
          {"path": "presets/cowboy.json", "sha256": "36859fecb4a3cb502fccebcb9eb1fa17cb064e37295c0febeb6b4ff0d3cfe5e1"}
        ],
        "after": [
          {"path": "presets/cowboy.json", "sha256": "21a34ca74fa6413524086a5ea3a9ec5be2349aeac1ffc303ebc118186de81706"}
        ]
      },
      "reason": null
    },
    {
      "id": "drill-clock",
      "acceptance": [
        "AC-route"
      ],
      "kind": "red",
      "status": "pass",
      "command": [
        "python",
        "-X",
        "utf8",
        "-u",
        "target/qc/red.py"
      ],
      "method": "Ran the named test in an isolated workspace, injected the defect, observed its assertion, restored the original bytes and rebuilt the same test.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/studio-drills.txt", "sha256": "65ad089a6c237a0762d50cd0bcb0cc8b86e6c5b79547d447e7e8144935883362"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
        {"path": "assets/VoxForge.touchosc", "sha256": "2bd81abb82ae166ed6e4788a9725f75ecfa0426c83e14ccf6c85e9e196250ca0"},
        {"path": "crates/gui/Cargo.toml", "sha256": "ca73e1e82542f420a198e8d01371540bdf821f1aa8eaaf87c8688bbcc1687958"},
        {"path": "crates/gui/src/audio.rs", "sha256": "9deb9e7b756c87108ef0b77c1eac7dbc52225b20148a98491eca41b0e434befb"},
        {"path": "crates/gui/src/mapping.rs", "sha256": "3fee59521f2d0e4f595cb24f2e13f4dcb6240490c31bdd2a98f50287c23233d7"},
        {"path": "crates/gui/src/midi.rs", "sha256": "a0803f577f3b045839f039fa6e34c01a47625f28140c6c4e2b81687e0ae9cfba"},
        {"path": "crates/gui/src/osc.rs", "sha256": "86e464b36d6b540db3aa7ec1e36bc91341957360c35ab27e14419595fd4d0c89"}
      ],
      "scope_sha256": "81f7411122eaa21dffa44c2ddf1673e67e1e531b8f6b47fd33af3913be18c660",
      "red": {
        "mutation": "crates/gui/src/audio.rs: f64::from(input_rate) / f64::from(output_rate) -> 1.0",
        "baseline_exit": 0,
        "mutated_exit": 101,
        "restored_exit": 0,
        "expected_diagnostic": "rate conversion must keep the queue bounded",
        "observed_diagnostic": "rate conversion must keep the queue bounded: Full(_)",
        "before": [
          {"path": "crates/gui/src/audio.rs", "sha256": "9deb9e7b756c87108ef0b77c1eac7dbc52225b20148a98491eca41b0e434befb"}
        ],
        "mutated": [
          {"path": "crates/gui/src/audio.rs", "sha256": "7faecf0f4a98f555244bafb9f869cce2852ee4e560f6598367fd4b930a520e9d"}
        ],
        "after": [
          {"path": "crates/gui/src/audio.rs", "sha256": "9deb9e7b756c87108ef0b77c1eac7dbc52225b20148a98491eca41b0e434befb"}
        ]
      },
      "reason": null
    },
    {
      "id": "drill-bend",
      "acceptance": [
        "AC-voices"
      ],
      "kind": "red",
      "status": "pass",
      "command": [
        "python",
        "-X",
        "utf8",
        "-u",
        "target/qc/red.py"
      ],
      "method": "Ran the named test in an isolated workspace, injected the defect, observed its assertion, restored the original bytes and rebuilt the same test.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/studio-drills.txt", "sha256": "65ad089a6c237a0762d50cd0bcb0cc8b86e6c5b79547d447e7e8144935883362"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
        {"path": "assets/demo-24k.pcm", "sha256": "65b36632dc42691d9ed354399ecc653210deda292107db50d7ffb8a48ce384e3"},
        {"path": "crates/cli/Cargo.toml", "sha256": "fa59b94ba77b7566a9bd03c48a6f26c6fe4a5a783b837ba150548d1968245628"},
        {"path": "crates/cli/src/main.rs", "sha256": "7f60504798abc49e882849b03886e86f10cf7e42c350bab25bca5f664fbeea7e"},
        {"path": "crates/dsp/Cargo.toml", "sha256": "dc6a0c7e44a6ba00fdb823ad0f9775a41c5fb3f568825fa582b0fcb82c14796d"},
        {"path": "crates/dsp/src/dsp.rs", "sha256": "42faf6d1834791c4dc1699b32b8bfe2c5762c308504e9bc2440dea232cb92e94"},
        {"path": "crates/dsp/src/error.rs", "sha256": "77f3261438ad3dd2c7d7f5ac4d23fe03d559c17e6440fc530437d49df6c159d5"},
        {"path": "crates/dsp/src/pitch.rs", "sha256": "78942563c0da5fb8697958cebca1c6aa8d58ffcbd7662ff730c84d5c4161dc88"},
        {"path": "crates/dsp/src/preset.rs", "sha256": "4208f3a43e5971d77d339fabb8567c04f0e06e78691b2058b13481a445d66599"},
        {"path": "crates/dsp/src/spectral.rs", "sha256": "c36ba73abade797dc24455b7e9f62d8b6ab9e959a71f80f505e106b38e8ba0a6"},
        {"path": "presets/alien.json", "sha256": "99b9be72c1b82a8657c36ffc5770089dff39ffd5f76eafe1ed00f7bf7e412942"},
        {"path": "presets/android.json", "sha256": "c6f06c01794a9dff8747f23aec5a30c2fcd29847394d899f8704e475d29aa145"},
        {"path": "presets/arcade.json", "sha256": "4d94dddb2034a366c07beb871dd2e395b08e3a3d8cf486ea3c193525b5921dbd"},
        {"path": "presets/batman.json", "sha256": "37fe109789e62c18169533ba6b6d1f04624a01f5272fc7572e5dff879c709e48"},
        {"path": "presets/broadcast.json", "sha256": "f3fbab93e449c70334876363680b4a912620918e04641558eeebda0dfc799f7c"},
        {"path": "presets/clean.json", "sha256": "3ec5408e9c04e95d659f9a2022e0d4141682efc716f4f9da28858f3a9d871348"},
        {"path": "presets/cowboy.json", "sha256": "21a34ca74fa6413524086a5ea3a9ec5be2349aeac1ffc303ebc118186de81706"},
        {"path": "presets/deep-monster.json", "sha256": "e43948910283ef387b505813b203e8a1cfc1ea6da5962ea0db57a986028a42cc"},
        {"path": "presets/detective.json", "sha256": "1f2fa4251ef0e1f90350999858f856008a2554f375238bc44cd61da9eb3b2671"},
        {"path": "presets/dragon.json", "sha256": "8a8ce322e94dcbcef935630748cfd1af993e18bb370f24ac7628fd2e0455af9e"},
        {"path": "presets/elder.json", "sha256": "69e5689d46fb43531a4e9265a8b95f5ef850d4bd046376546d822bc8c73931bb"},
        {"path": "presets/goblin.json", "sha256": "00d0e992f8169576ab8e2f417e8b8986ac059ae7d6c925539f4626cf7d567ce3"},
        {"path": "presets/herald.json", "sha256": "8f3162ef2a9730b15866837d407731c4b29b676ca39910afeb32ed35dbd57055"},
        {"path": "presets/mission-control.json", "sha256": "b575269e0885cbae7731add32d0758bdbbb976089b7e070c4a32a6cf9b662954"},
        {"path": "presets/monster.json", "sha256": "03c8687e3cc307b8b3e4ebc9378bea79187a1f349adb99468cf6c1c05b6788cf"},
        {"path": "presets/pixie.json", "sha256": "374f2b40e5ccb1db719eb1b78a874f1bdaa2c27089f7f9e889c6a472852e83f5"},
        {"path": "presets/ringmaster.json", "sha256": "8d69ac98a8931401995139a104a04b2cffbc8321e8131138877bc7dd4680fce8"},
        {"path": "presets/robot.json", "sha256": "166f434dab41257bc0cd4b9f82ba048af7d0d9612af0a14e5d1642d994d34eb8"},
        {"path": "presets/singing.json", "sha256": "2ab5e1bab72c5069bfb0ded4d2f1308c1b461fd72ed09b6e28b036a74da0076b"},
        {"path": "presets/synth-choir.json", "sha256": "36fe071116d18f1a053dc0147d4de767b4018339f3cc4617167e851ede7e40af"},
        {"path": "presets/vocal-double.json", "sha256": "66c3095641308208f7302eff1632baebe754cc2557789a9bd5ce0335424e9f7c"},
        {"path": "presets/voiceover.json", "sha256": "b94a0f135f2dc9b1072629de25ac2cb006d370ebf187a53ebda9e35b2e381e34"},
        {"path": "presets/wraith.json", "sha256": "b5962d7ababe4c3c96ab0161cd008866b89288bd492f367d2ee45afa9a65bc74"}
      ],
      "scope_sha256": "591c8a487316d8c1bf7a93a21fce95db216ec4b51e5e901fd21995ad09d97264",
      "red": {
        "mutation": "crates/dsp/src/dsp.rs: 2.0 * f32::from(keys.bend.clamp(-8192, 8191)) -> 0.0 * f32::from(keys.bend.clamp(-8192, 8191))",
        "baseline_exit": 0,
        "mutated_exit": 101,
        "restored_exit": 0,
        "expected_diagnostic": "pitch wheel must bend a held note by two semitones",
        "observed_diagnostic": "pitch wheel must bend a held note by two semitones",
        "before": [
          {"path": "crates/dsp/src/dsp.rs", "sha256": "42faf6d1834791c4dc1699b32b8bfe2c5762c308504e9bc2440dea232cb92e94"}
        ],
        "mutated": [
          {"path": "crates/dsp/src/dsp.rs", "sha256": "3e5583b51b130982478ea2ff5e189294e5b4c9e04e8a688c1cf85e3140b64b3c"}
        ],
        "after": [
          {"path": "crates/dsp/src/dsp.rs", "sha256": "42faf6d1834791c4dc1699b32b8bfe2c5762c308504e9bc2440dea232cb92e94"}
        ]
      },
      "reason": null
    },
    {
      "id": "drill-osc",
      "acceptance": [
        "AC-route"
      ],
      "kind": "red",
      "status": "pass",
      "command": [
        "python",
        "-X",
        "utf8",
        "-u",
        "target/qc/red.py"
      ],
      "method": "Ran the named test in an isolated workspace, injected the defect, observed its assertion, restored the original bytes and rebuilt the same test.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/studio-drills.txt", "sha256": "65ad089a6c237a0762d50cd0bcb0cc8b86e6c5b79547d447e7e8144935883362"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
        {"path": "assets/VoxForge.touchosc", "sha256": "2bd81abb82ae166ed6e4788a9725f75ecfa0426c83e14ccf6c85e9e196250ca0"},
        {"path": "crates/gui/Cargo.toml", "sha256": "ca73e1e82542f420a198e8d01371540bdf821f1aa8eaaf87c8688bbcc1687958"},
        {"path": "crates/gui/src/audio.rs", "sha256": "9deb9e7b756c87108ef0b77c1eac7dbc52225b20148a98491eca41b0e434befb"},
        {"path": "crates/gui/src/mapping.rs", "sha256": "3fee59521f2d0e4f595cb24f2e13f4dcb6240490c31bdd2a98f50287c23233d7"},
        {"path": "crates/gui/src/midi.rs", "sha256": "a0803f577f3b045839f039fa6e34c01a47625f28140c6c4e2b81687e0ae9cfba"},
        {"path": "crates/gui/src/osc.rs", "sha256": "86e464b36d6b540db3aa7ec1e36bc91341957360c35ab27e14419595fd4d0c89"}
      ],
      "scope_sha256": "81f7411122eaa21dffa44c2ddf1673e67e1e531b8f6b47fd33af3913be18c660",
      "red": {
        "mutation": "crates/gui/src/osc.rs: voice.distortion = y; -> voice.distortion = x;",
        "baseline_exit": 0,
        "mutated_exit": 101,
        "restored_exit": 0,
        "expected_diagnostic": "assertion `left == right` failed",
        "observed_diagnostic": "assertion `left == right` failed",
        "before": [
          {"path": "crates/gui/src/osc.rs", "sha256": "86e464b36d6b540db3aa7ec1e36bc91341957360c35ab27e14419595fd4d0c89"}
        ],
        "mutated": [
          {"path": "crates/gui/src/osc.rs", "sha256": "7fa72b476e74712edaa1d969ca472705b5fc46a3310e0d004e281acdb36b1d11"}
        ],
        "after": [
          {"path": "crates/gui/src/osc.rs", "sha256": "86e464b36d6b540db3aa7ec1e36bc91341957360c35ab27e14419595fd4d0c89"}
        ]
      },
      "reason": null
    },
    {
      "id": "drill-name",
      "acceptance": [
        "AC-studio"
      ],
      "kind": "red",
      "status": "pass",
      "command": [
        "python",
        "-X",
        "utf8",
        "-u",
        "target/qc/red.py"
      ],
      "method": "Ran the named test in an isolated workspace, injected the defect, observed its assertion, restored the original bytes and rebuilt the same test.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/studio-drills.txt", "sha256": "65ad089a6c237a0762d50cd0bcb0cc8b86e6c5b79547d447e7e8144935883362"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
        {"path": "crates/gui/src/accessibility.rs", "sha256": "84d850073d011108ddad833547b0e8bc5f5ea7f1ab28634a98dd24b352e3b8c1"},
        {"path": "crates/gui/src/design.rs", "sha256": "0fb105b95051c41f1deef70833ad22d3882f528c1b3acc55e4f14d146a2dfd71"},
        {"path": "crates/gui/src/keyboard.rs", "sha256": "119707d25c7f21a4320a501d7eb8ebe188d50ff4ca92bc66f1644edd53ab2c26"},
        {"path": "crates/gui/src/main.rs", "sha256": "542549916e8295eeb03c9ef5b6f0ab19af6eb006c8035abd5e33aa5b0f64f9e9"},
        {"path": "tools/AccessibilityAudit/AccessibilityAudit.csproj", "sha256": "f5e30f40ed0d060e18cd11b416ec46c7b82e93746e4362c8161434493096f066"},
        {"path": "tools/AccessibilityAudit/Program.cs", "sha256": "79e3664a187dc2caea00722d501c4571c1216004a226432e06ca332398fbf38f"},
        {"path": "tools/AccessibilityAudit/packages.lock.json", "sha256": "425a1654a6da13bd721e7f8ef5a9330a9de1ac2c63f2eba66494a33436bde36c"}
      ],
      "scope_sha256": "e80a9461ce79a38020bd6472de2be61fab231ba0b16dc133c9ad4fec6df72806",
      "red": {
        "mutation": "crates/gui/src/keyboard.rs: if response.clicked() -> if false && response.clicked()",
        "baseline_exit": 0,
        "mutated_exit": 101,
        "restored_exit": 0,
        "expected_diagnostic": "assistive activation must play the key",
        "observed_diagnostic": "assistive activation must play the key",
        "before": [
          {"path": "crates/gui/src/keyboard.rs", "sha256": "119707d25c7f21a4320a501d7eb8ebe188d50ff4ca92bc66f1644edd53ab2c26"}
        ],
        "mutated": [
          {"path": "crates/gui/src/keyboard.rs", "sha256": "daa0ad9f68d406985dd050b1c60b332655d0e680f85ad9b6afbad5b4cff285a5"}
        ],
        "after": [
          {"path": "crates/gui/src/keyboard.rs", "sha256": "119707d25c7f21a4320a501d7eb8ebe188d50ff4ca92bc66f1644edd53ab2c26"}
        ]
      },
      "reason": null
    }
  ],
  "checkpoint": {
    "scope_sha256": "52df89cd4528fa2c3c8deeab827656596c82599386c2b66534a3b1f89d573237",
    "inputs": [
      {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
      {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
      {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
      {"path": "PROJECT_BRIEF.md", "sha256": "7471cb24d6bf491daa2344f8ec3da0822b331ec027addb834ea414e8b2d1285e"},
      {"path": "assets/VoxForge.touchosc", "sha256": "2bd81abb82ae166ed6e4788a9725f75ecfa0426c83e14ccf6c85e9e196250ca0"},
      {"path": "assets/demo-24k.pcm", "sha256": "65b36632dc42691d9ed354399ecc653210deda292107db50d7ffb8a48ce384e3"},
      {"path": "crates/cli/Cargo.toml", "sha256": "fa59b94ba77b7566a9bd03c48a6f26c6fe4a5a783b837ba150548d1968245628"},
      {"path": "crates/cli/src/main.rs", "sha256": "7f60504798abc49e882849b03886e86f10cf7e42c350bab25bca5f664fbeea7e"},
      {"path": "crates/dsp/Cargo.toml", "sha256": "dc6a0c7e44a6ba00fdb823ad0f9775a41c5fb3f568825fa582b0fcb82c14796d"},
      {"path": "crates/dsp/src/dsp.rs", "sha256": "42faf6d1834791c4dc1699b32b8bfe2c5762c308504e9bc2440dea232cb92e94"},
      {"path": "crates/dsp/src/error.rs", "sha256": "77f3261438ad3dd2c7d7f5ac4d23fe03d559c17e6440fc530437d49df6c159d5"},
      {"path": "crates/dsp/src/pitch.rs", "sha256": "78942563c0da5fb8697958cebca1c6aa8d58ffcbd7662ff730c84d5c4161dc88"},
      {"path": "crates/dsp/src/preset.rs", "sha256": "4208f3a43e5971d77d339fabb8567c04f0e06e78691b2058b13481a445d66599"},
      {"path": "crates/dsp/src/spectral.rs", "sha256": "c36ba73abade797dc24455b7e9f62d8b6ab9e959a71f80f505e106b38e8ba0a6"},
      {"path": "crates/gui/Cargo.toml", "sha256": "ca73e1e82542f420a198e8d01371540bdf821f1aa8eaaf87c8688bbcc1687958"},
      {"path": "crates/gui/src/accessibility.rs", "sha256": "84d850073d011108ddad833547b0e8bc5f5ea7f1ab28634a98dd24b352e3b8c1"},
      {"path": "crates/gui/src/audio.rs", "sha256": "9deb9e7b756c87108ef0b77c1eac7dbc52225b20148a98491eca41b0e434befb"},
      {"path": "crates/gui/src/design.rs", "sha256": "0fb105b95051c41f1deef70833ad22d3882f528c1b3acc55e4f14d146a2dfd71"},
      {"path": "crates/gui/src/keyboard.rs", "sha256": "119707d25c7f21a4320a501d7eb8ebe188d50ff4ca92bc66f1644edd53ab2c26"},
      {"path": "crates/gui/src/main.rs", "sha256": "542549916e8295eeb03c9ef5b6f0ab19af6eb006c8035abd5e33aa5b0f64f9e9"},
      {"path": "crates/gui/src/mapping.rs", "sha256": "3fee59521f2d0e4f595cb24f2e13f4dcb6240490c31bdd2a98f50287c23233d7"},
      {"path": "crates/gui/src/midi.rs", "sha256": "a0803f577f3b045839f039fa6e34c01a47625f28140c6c4e2b81687e0ae9cfba"},
      {"path": "crates/gui/src/osc.rs", "sha256": "86e464b36d6b540db3aa7ec1e36bc91341957360c35ab27e14419595fd4d0c89"},
      {"path": "presets/alien.json", "sha256": "99b9be72c1b82a8657c36ffc5770089dff39ffd5f76eafe1ed00f7bf7e412942"},
      {"path": "presets/android.json", "sha256": "c6f06c01794a9dff8747f23aec5a30c2fcd29847394d899f8704e475d29aa145"},
      {"path": "presets/arcade.json", "sha256": "4d94dddb2034a366c07beb871dd2e395b08e3a3d8cf486ea3c193525b5921dbd"},
      {"path": "presets/batman.json", "sha256": "37fe109789e62c18169533ba6b6d1f04624a01f5272fc7572e5dff879c709e48"},
      {"path": "presets/broadcast.json", "sha256": "f3fbab93e449c70334876363680b4a912620918e04641558eeebda0dfc799f7c"},
      {"path": "presets/clean.json", "sha256": "3ec5408e9c04e95d659f9a2022e0d4141682efc716f4f9da28858f3a9d871348"},
      {"path": "presets/cowboy.json", "sha256": "21a34ca74fa6413524086a5ea3a9ec5be2349aeac1ffc303ebc118186de81706"},
      {"path": "presets/deep-monster.json", "sha256": "e43948910283ef387b505813b203e8a1cfc1ea6da5962ea0db57a986028a42cc"},
      {"path": "presets/detective.json", "sha256": "1f2fa4251ef0e1f90350999858f856008a2554f375238bc44cd61da9eb3b2671"},
      {"path": "presets/dragon.json", "sha256": "8a8ce322e94dcbcef935630748cfd1af993e18bb370f24ac7628fd2e0455af9e"},
      {"path": "presets/elder.json", "sha256": "69e5689d46fb43531a4e9265a8b95f5ef850d4bd046376546d822bc8c73931bb"},
      {"path": "presets/goblin.json", "sha256": "00d0e992f8169576ab8e2f417e8b8986ac059ae7d6c925539f4626cf7d567ce3"},
      {"path": "presets/herald.json", "sha256": "8f3162ef2a9730b15866837d407731c4b29b676ca39910afeb32ed35dbd57055"},
      {"path": "presets/mission-control.json", "sha256": "b575269e0885cbae7731add32d0758bdbbb976089b7e070c4a32a6cf9b662954"},
      {"path": "presets/monster.json", "sha256": "03c8687e3cc307b8b3e4ebc9378bea79187a1f349adb99468cf6c1c05b6788cf"},
      {"path": "presets/pixie.json", "sha256": "374f2b40e5ccb1db719eb1b78a874f1bdaa2c27089f7f9e889c6a472852e83f5"},
      {"path": "presets/ringmaster.json", "sha256": "8d69ac98a8931401995139a104a04b2cffbc8321e8131138877bc7dd4680fce8"},
      {"path": "presets/robot.json", "sha256": "166f434dab41257bc0cd4b9f82ba048af7d0d9612af0a14e5d1642d994d34eb8"},
      {"path": "presets/singing.json", "sha256": "2ab5e1bab72c5069bfb0ded4d2f1308c1b461fd72ed09b6e28b036a74da0076b"},
      {"path": "presets/synth-choir.json", "sha256": "36fe071116d18f1a053dc0147d4de767b4018339f3cc4617167e851ede7e40af"},
      {"path": "presets/vocal-double.json", "sha256": "66c3095641308208f7302eff1632baebe754cc2557789a9bd5ce0335424e9f7c"},
      {"path": "presets/voiceover.json", "sha256": "b94a0f135f2dc9b1072629de25ac2cb006d370ebf187a53ebda9e35b2e381e34"},
      {"path": "presets/wraith.json", "sha256": "b5962d7ababe4c3c96ab0161cd008866b89288bd492f367d2ee45afa9a65bc74"},
      {"path": "tools/AccessibilityAudit/AccessibilityAudit.csproj", "sha256": "f5e30f40ed0d060e18cd11b416ec46c7b82e93746e4362c8161434493096f066"},
      {"path": "tools/AccessibilityAudit/Program.cs", "sha256": "79e3664a187dc2caea00722d501c4571c1216004a226432e06ca332398fbf38f"},
      {"path": "tools/AccessibilityAudit/packages.lock.json", "sha256": "425a1654a6da13bd721e7f8ef5a9330a9de1ac2c63f2eba66494a33436bde36c"}
    ],
    "environment": {
      "platform": "windows",
      "tools": {
        "python": "3.14.10",
        "rustc": "1.99.1",
        "cargo": "1.99.1"
      }
    },
    "verified_tasks": [
      "M4-voices",
      "M4-route",
      "M4-studio"
    ],
    "pending_operations": [],
    "next_action": "Listen to the private audition reel, check the intended microphone and headphones, and try the supplied controller layout on the target tablet.",
    "source_revision": "1c5fc691cb4a65ba07ee24b9ccd07ea7e7cce82c"
  }
}
```

</details>

## M5 — Human character performances

The owner rejected the M4 human masks as character replacement. The earlier gate measured intelligibility, carrier response and routing. The human cast requires voice, accent, pronunciation and delivery that a listener can recognize. Evaluate Cowboy, Batman, Ring Announcer and Movie Announcer on the same words without music, crowd, room effects or post-processing. Ringmaster remains a legacy vocoder preset. Ring Announcer and Movie Announcer are distinct performance targets.

Keep the DSP presets and their existing names compatible. Remove automatic detuning, sub-octaves, harmonies, synthetic vibrato, chorus and clipping from the People factory defaults. Expose the live People collection as vocoder sketches. Keep user-authored controls editable. Verify the shipped audio path against the same single-speaker settings and use a temporary reintroduced harmony to prove regression sensitivity.

Produce local, blinded audition WAVs and record their generation method and word checks. The performer determines whether the targets work by ear. User recordings, transcripts, model weights and private audition exports stay outside Git and the release package. A live character renderer still needs sustained speech, musical control, and measured end-to-end latency on the intended Windows hardware.
```quality-ledger
{
  "schema_version": 1,
  "work": {
    "id": "M5",
    "title": "Human character performances",
    "scope_revision": 1,
    "brief": "PROJECT_BRIEF.md",
    "brief_reason": null,
    "rules": [
      {
        "path": "AGENTS.md",
        "revision": "1"
      }
    ],
    "inputs": [
      "Cargo.toml",
      "Cargo.lock"
    ],
    "environment": {
      "platform": "windows",
      "tools": {
        "python": "3.14.10",
        "rustc": "1.99.1",
        "cargo": "1.99.1"
      }
    }
  },
  "requirements": [
    {
      "id": "REQ-defaults",
      "statement": "Correct character-breaking factory processing and identify the current People sounds as sketches.",
      "priority": "critical",
      "acceptance": [
        "AC-defaults"
      ],
      "superseded_by": null
    },
    {
      "id": "REQ-audition",
      "statement": "Audition four human performances before live integration.",
      "priority": "critical",
      "acceptance": [
        "AC-audition"
      ],
      "superseded_by": null
    },
    {
      "id": "REQ-live",
      "statement": "Deliver and validate a live speaker replacement path.",
      "priority": "critical",
      "acceptance": [
        "AC-live"
      ],
      "superseded_by": null
    }
  ],
  "acceptance": [
    {
      "id": "AC-defaults",
      "requirement": "REQ-defaults",
      "given": "Six factory People presets, a fixed spoken input and a freshly allocated voice processor",
      "when": "Render each preset with its factory settings and compare to a single-speaker reference",
      "then": "Every render is voiced and identical to the reference with modulation, harmonic layers and drive disabled.",
      "checks": [
        "behavior",
        "red"
      ],
      "manual_reason": null
    },
    {
      "id": "AC-audition",
      "requirement": "REQ-audition",
      "given": "A complete neutral sentence from a local recording",
      "when": "Independently render four descriptions and provide unlabeled dry files and a separate key",
      "then": "Listener identifies all four intended roles, confirms words and selects the performances to develop.",
      "checks": [
        "manual"
      ],
      "manual_reason": "Performer judgments about accent, identity and delivery require a listener."
    },
    {
      "id": "AC-live",
      "requirement": "REQ-live",
      "given": "An accepted character and an ordinary live read",
      "when": "Speak continuously into the Windows studio",
      "then": "The role remains recognizable at a measured playable latency in the recording workflow.",
      "checks": [
        "manual"
      ],
      "manual_reason": "Requires accepted character targets, physical latency measurements and performer listening."
    }
  ],
  "tasks": [
    {
      "id": "M5-defaults",
      "purpose": "Correct character-breaking factory processing and identify the current People sounds as sketches.",
      "acceptance": [
        "AC-defaults"
      ],
      "depends_on": [],
      "changes": [
        {"path": "crates/dsp/src/preset.rs", "action": "modify"},
        {"path": "crates/dsp/src/dsp.rs", "action": "modify"},
        {"path": "crates/gui/src/design.rs", "action": "modify"},
        {"path": "crates/gui/src/main.rs", "action": "modify"},
        {"path": "README.md", "action": "modify"},
        {"path": "CHANGELOG.md", "action": "modify"},
        {"path": "presets/batman.json", "action": "modify"},
        {"path": "presets/cowboy.json", "action": "modify"},
        {"path": "presets/detective.json", "action": "modify"},
        {"path": "presets/elder.json", "action": "modify"},
        {"path": "presets/herald.json", "action": "modify"},
        {"path": "presets/ringmaster.json", "action": "modify"}
      ],
      "status": "verified",
      "evidence": [
        "M5-default-render",
        "M5-extra-octave"
      ],
      "blocker": null,
      "superseded_by": null
    },
    {
      "id": "M5-audition",
      "purpose": "Audition four human performances before live integration.",
      "acceptance": [
        "AC-audition"
      ],
      "depends_on": [],
      "changes": [
        {"path": "docs/verification/studio-checks.md", "action": "modify"}
      ],
      "status": "implemented",
      "evidence": [],
      "blocker": null,
      "superseded_by": null
    },
    {
      "id": "M5-live",
      "purpose": "Deliver and validate a live speaker replacement path.",
      "acceptance": [
        "AC-live"
      ],
      "depends_on": [
        "M5-audition"
      ],
      "changes": [
        {"path": "crates/gui/src/audio.rs", "action": "modify"}
      ],
      "status": "planned",
      "evidence": [],
      "blocker": null,
      "superseded_by": null
    }
  ],
  "evidence": [
    {
      "id": "M5-review",
      "acceptance": [
        "AC-defaults",
        "AC-audition",
        "AC-live"
      ],
      "kind": "readiness",
      "status": "stale",
      "command": [],
      "method": "Inspected actual defaults, signal path, six affected human sketches and the distinct audition and live acceptance criteria.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": null,
      "artifact": {"path": "docs/verification/studio-review.md", "sha256": "df4710408409a635b39da9af238d6167a1aab521cea8e6227422d4439d03f282"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "4b53318a07ab7006b67c3e598834babc904a58998da49f4e21ad0035cccf85d9"}
      ],
      "scope_sha256": "01cbe7544fadc053795997626d913c8730fae8edee7e435df6e045c29f45e8bc",
      "red": null,
      "reason": "The archived M4 section was whitespace-normalized. The active criteria were checked again."
    },
    {
      "id": "M5-reviewed-scope",
      "acceptance": [
        "AC-defaults",
        "AC-audition",
        "AC-live"
      ],
      "kind": "readiness",
      "status": "pass",
      "command": [],
      "method": "Rechecked the factory-default scope, four audition targets and separate live target against the corrected brief.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": null,
      "artifact": {"path": "docs/verification/studio-review.md", "sha256": "df4710408409a635b39da9af238d6167a1aab521cea8e6227422d4439d03f282"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "4b53318a07ab7006b67c3e598834babc904a58998da49f4e21ad0035cccf85d9"}
      ],
      "scope_sha256": "4169ac7b776ace6ab52c406e463730ba0a8edb4727c9c6ad78fca837567829c0",
      "red": null,
      "reason": null
    },
    {
      "id": "M5-default-render",
      "acceptance": [
        "AC-defaults"
      ],
      "kind": "behavior",
      "status": "pass",
      "command": [
        "cargo",
        "test",
        "--workspace",
        "--locked",
        "factory_people_render_as_single_speakers_without_added_effects",
        "--",
        "--nocapture"
      ],
      "method": "Ran the factory-render test against all six People presets and their single-speaker reference. The baseline and restored runs each discovered and passed the named test.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/character-effects-drill.txt", "sha256": "9feacd3323a3f5a9d6b1c9a2aa0e2bc9a90f6ad2ae623ccb5f52ec573843b80c"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "CHANGELOG.md", "sha256": "05e25b057d783fd11556fe0df5392584690051c234226fa454071853d72d8eec"},
        {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "4b53318a07ab7006b67c3e598834babc904a58998da49f4e21ad0035cccf85d9"},
        {"path": "README.md", "sha256": "9499b24d40e797450be8f0c82ba1554dbfd340953f5723e470255d4dcc8eb7b4"},
        {"path": "crates/dsp/src/dsp.rs", "sha256": "bc9faa67c1a9d35aa2b4958baacaa3b2220a92b267636264b056795bdc8a9423"},
        {"path": "crates/dsp/src/preset.rs", "sha256": "0433dd92ecdf01ce85c1415452ca496445f16521386b4025c1377cd35ff5bba3"},
        {"path": "crates/gui/src/design.rs", "sha256": "57e394d565bb04026b41bb4d690d7cf6a907a106f5f0b55693c81d8a3780817c"},
        {"path": "crates/gui/src/main.rs", "sha256": "b159661f35f73659180b244b7d2033f9baf356411062a281ae503a72933a8f71"},
        {"path": "presets/batman.json", "sha256": "d7e6141b8285a9b926ca96ff1b5d9ff429864ec5b4161687bd46e5090d710a00"},
        {"path": "presets/cowboy.json", "sha256": "bc0623abd3379b7f4373185b6bf67531bb7f57b49d70278982f206932161a2f0"},
        {"path": "presets/detective.json", "sha256": "3abf73d9219b112cceab6aecad8de2a7230ce5f7c7326c09d005d6b64d837911"},
        {"path": "presets/elder.json", "sha256": "7de86ce942d9e3c2b2076c139334ae828d8cdb2c5e78275c73e6246fe0e1798a"},
        {"path": "presets/herald.json", "sha256": "781170f161c489c71c94bf07da1b2431a0954bbcef71af0933ff77cfe35d395e"},
        {"path": "presets/ringmaster.json", "sha256": "013fc6ef118888423a0e397530544c0193f336c1cc283fee477c5c74bc278ac8"}
      ],
      "scope_sha256": "f6d129b43e6dab4118fd13043bd11998aaf30815d6d9a1fb622d809942e31f10",
      "red": null,
      "reason": null
    },
    {
      "id": "M5-extra-octave",
      "acceptance": [
        "AC-defaults"
      ],
      "kind": "red",
      "status": "pass",
      "command": [
        "python",
        "-X",
        "utf8",
        "-u",
        "target/qc/character-performance/drill.py"
      ],
      "method": "Injected an extra sub-octave into the Batman JSON in an isolated copy, observed the intended waveform mismatch and restored the exact preset.",
      "environment": {
        "platform": "windows",
        "tools": {
          "python": "3.14.10",
          "rustc": "1.99.1",
          "cargo": "1.99.1"
        }
      },
      "exit_code": 0,
      "artifact": {"path": "docs/verification/character-effects-drill.txt", "sha256": "9feacd3323a3f5a9d6b1c9a2aa0e2bc9a90f6ad2ae623ccb5f52ec573843b80c"},
      "inputs": [
        {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
        {"path": "CHANGELOG.md", "sha256": "05e25b057d783fd11556fe0df5392584690051c234226fa454071853d72d8eec"},
        {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
        {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
        {"path": "PROJECT_BRIEF.md", "sha256": "4b53318a07ab7006b67c3e598834babc904a58998da49f4e21ad0035cccf85d9"},
        {"path": "README.md", "sha256": "9499b24d40e797450be8f0c82ba1554dbfd340953f5723e470255d4dcc8eb7b4"},
        {"path": "crates/dsp/src/dsp.rs", "sha256": "bc9faa67c1a9d35aa2b4958baacaa3b2220a92b267636264b056795bdc8a9423"},
        {"path": "crates/dsp/src/preset.rs", "sha256": "0433dd92ecdf01ce85c1415452ca496445f16521386b4025c1377cd35ff5bba3"},
        {"path": "crates/gui/src/design.rs", "sha256": "57e394d565bb04026b41bb4d690d7cf6a907a106f5f0b55693c81d8a3780817c"},
        {"path": "crates/gui/src/main.rs", "sha256": "b159661f35f73659180b244b7d2033f9baf356411062a281ae503a72933a8f71"},
        {"path": "presets/batman.json", "sha256": "d7e6141b8285a9b926ca96ff1b5d9ff429864ec5b4161687bd46e5090d710a00"},
        {"path": "presets/cowboy.json", "sha256": "bc0623abd3379b7f4373185b6bf67531bb7f57b49d70278982f206932161a2f0"},
        {"path": "presets/detective.json", "sha256": "3abf73d9219b112cceab6aecad8de2a7230ce5f7c7326c09d005d6b64d837911"},
        {"path": "presets/elder.json", "sha256": "7de86ce942d9e3c2b2076c139334ae828d8cdb2c5e78275c73e6246fe0e1798a"},
        {"path": "presets/herald.json", "sha256": "781170f161c489c71c94bf07da1b2431a0954bbcef71af0933ff77cfe35d395e"},
        {"path": "presets/ringmaster.json", "sha256": "013fc6ef118888423a0e397530544c0193f336c1cc283fee477c5c74bc278ac8"}
      ],
      "scope_sha256": "f6d129b43e6dab4118fd13043bd11998aaf30815d6d9a1fb622d809942e31f10",
      "red": {
        "mutation": "presets/batman.json: \"texture\": \"solo\" -> \"texture\": \"sub\"",
        "baseline_exit": 0,
        "mutated_exit": 101,
        "restored_exit": 0,
        "expected_diagnostic": "batman adds processing beyond the single-speaker sketch",
        "observed_diagnostic": "batman adds processing beyond the single-speaker sketch",
        "before": [
          {"path": "presets/batman.json", "sha256": "d7e6141b8285a9b926ca96ff1b5d9ff429864ec5b4161687bd46e5090d710a00"}
        ],
        "mutated": [
          {"path": "presets/batman.json", "sha256": "609b088f914a17056544ca3e07dc86a3f769c7630a1efdc83ef71e39bda689f5"}
        ],
        "after": [
          {"path": "presets/batman.json", "sha256": "d7e6141b8285a9b926ca96ff1b5d9ff429864ec5b4161687bd46e5090d710a00"}
        ]
      },
      "reason": null
    }
  ],
  "checkpoint": {
    "scope_sha256": "4169ac7b776ace6ab52c406e463730ba0a8edb4727c9c6ad78fca837567829c0",
    "inputs": [
      {"path": "AGENTS.md", "sha256": "09e6c5dac339b470aade55925da4c681c8e6d6b95a7253a3967d3f8dd1d86119"},
      {"path": "CHANGELOG.md", "sha256": "05e25b057d783fd11556fe0df5392584690051c234226fa454071853d72d8eec"},
      {"path": "Cargo.lock", "sha256": "d7f970ece4418f18485a282394bfc246b0cb3740ac8e48ad14b1699abaea6e19"},
      {"path": "Cargo.toml", "sha256": "243aed4eaf921bc4a1b0a6fa000f772f97d83bf38d9c0b3b0ecb80b04f31814b"},
      {"path": "PROJECT_BRIEF.md", "sha256": "4b53318a07ab7006b67c3e598834babc904a58998da49f4e21ad0035cccf85d9"},
      {"path": "README.md", "sha256": "9499b24d40e797450be8f0c82ba1554dbfd340953f5723e470255d4dcc8eb7b4"},
      {"path": "crates/dsp/src/dsp.rs", "sha256": "bc9faa67c1a9d35aa2b4958baacaa3b2220a92b267636264b056795bdc8a9423"},
      {"path": "crates/dsp/src/preset.rs", "sha256": "0433dd92ecdf01ce85c1415452ca496445f16521386b4025c1377cd35ff5bba3"},
      {"path": "crates/gui/src/audio.rs", "sha256": "9deb9e7b756c87108ef0b77c1eac7dbc52225b20148a98491eca41b0e434befb"},
      {"path": "crates/gui/src/design.rs", "sha256": "57e394d565bb04026b41bb4d690d7cf6a907a106f5f0b55693c81d8a3780817c"},
      {"path": "crates/gui/src/main.rs", "sha256": "b159661f35f73659180b244b7d2033f9baf356411062a281ae503a72933a8f71"},
      {"path": "docs/verification/studio-checks.md", "sha256": "972c892a16a3fd64e3480c2b87526324f63bef0e4d3744f4b898801a1bcee4c6"},
      {"path": "presets/batman.json", "sha256": "d7e6141b8285a9b926ca96ff1b5d9ff429864ec5b4161687bd46e5090d710a00"},
      {"path": "presets/cowboy.json", "sha256": "bc0623abd3379b7f4373185b6bf67531bb7f57b49d70278982f206932161a2f0"},
      {"path": "presets/detective.json", "sha256": "3abf73d9219b112cceab6aecad8de2a7230ce5f7c7326c09d005d6b64d837911"},
      {"path": "presets/elder.json", "sha256": "7de86ce942d9e3c2b2076c139334ae828d8cdb2c5e78275c73e6246fe0e1798a"},
      {"path": "presets/herald.json", "sha256": "781170f161c489c71c94bf07da1b2431a0954bbcef71af0933ff77cfe35d395e"},
      {"path": "presets/ringmaster.json", "sha256": "013fc6ef118888423a0e397530544c0193f336c1cc283fee477c5c74bc278ac8"}
    ],
    "environment": {
      "platform": "windows",
      "tools": {
        "python": "3.14.10",
        "rustc": "1.99.1",
        "cargo": "1.99.1"
      }
    },
    "verified_tasks": [
      "M5-defaults"
    ],
    "pending_operations": [
      {
        "id": "listen-to-cast",
        "description": "Four dry local takes exist. The owner has not yet rated character identity and delivery.",
        "next_action": "Listen to the unlabeled reel and identify each role before consulting the listening key."
      }
    ],
    "next_action": "Use the listening feedback to select or revise the actors. Benchmark a continuous live replacement engine before claiming playable latency.",
    "source_revision": "7e5b86360a929b1eee67be78394c032e7b121c20"
  }
}
```
