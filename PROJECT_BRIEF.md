# VoxForge — Project Brief

| Field | Value |
|---|---|
| Status | **Confirmed**, with 2026-11-29 revisions awaiting owner review (see decision ledger) |
| Product name | VoxForge |
| Repository folder | `vocoder` |
| Product owner | Randy |
| Technical owner | Randy |
| Last confirmed | 2026-11-28 |
| Decision authority | Randy (scope, security, release) |

## Executive contract

- **Problem:** Creators want an easy standalone voice changer that turns
  their own voice into characters (Batman, cowboy, ring announcer, monster,
  robot) live, plus clean, professional processing for singing and
  voice-over, in one simple tool.
- **Why now:** No single simple tool covers both fun presets and pro
  talkbox-style output without a DAW. Rust gives a single fast binary
  with real-time audio and no runtime dependencies.
- **First useful release:** 0.1.0 beta shipped the synthesizer vocoder.
  0.2.0 is the first release that changes the performer's real voice:
  Windows studio app plus CLI, live mic and WAV files, a voice library,
  custom voices, MIDI, recording and an installer. Not a 1.0 release.
- **Success measures:** Character voices keep a natural, human sound and
  stay intelligible. Voice engine delay under 45 ms. One-click voice switch
  with no crash or dropout. Install without administrator rights.
- **Non-goals:** macOS/Linux builds, DAW plugin (VST/AU), account or cloud
  service, mobile app, storing mic audio remotely.
- **Failure conditions:** Crashes during live use, character voices that
  sound like one effect instead of different speakers, latency too high for
  conversation, or a second hidden processing path that duplicates the core
  DSP.

## People

- Primary users: creators and entertainers doing fun voice effects at
  home. Secondary: singers and voice-over performers who want a clean
  talkbox-style preset.
- Excluded users: pro studio engineers needing DAW automation or
  multi-track processing.
- Accessibility, language, device, connectivity: Windows desktop with a
  microphone and speakers. English UI. Fully offline, no account.
- Owners: product, engineering, design, security, operations, support,
  and release — all Randy for 0.1.0 beta.
- Approvers: none external. Open-source public distribution.

## Scope and journeys

1. Launch GUI, pick a preset, speak into the mic, hear it live.
2. Open a WAV in CLI, apply a preset, save the processed WAV.
3. Adjust a voice (pitch, formant, intonation, growl, whisper, EQ, space),
   hear the change live, record it or convert a WAV.
4. Save a voice under a name, find it under My voices, and export or
   import it as a file.
5. Choose a microphone and send the changed voice to headphones or an
   installed virtual cable, and optionally to a second device to hear it.
   Another app records from the cable without changing Windows defaults.
   The app explains both ends.
6. People and creature voices transform the performer's own voice. Machine
   voices may replace it with a synthesizer. Studio vocals keep the natural
   voice with pitch correction, harmony or effects. A built-in demo voice
   works without a microphone.
7. Hold notes and chords on a USB MIDI keyboard or the on-screen piano to set
   the sung pitch, and release them to return to the performer's pitch. Show
   held notes, support sustain and pitch bend. Learn a knob for any voice
   control with soft pickup. Select voices from pads or program changes.
8. Choose from a library of people, creatures, machines, devices and places,
   and studio vocals. The library grows by adding voice files. No text or
   code states how many voices there are. Keep every voice name from 0.1.0.
9. Optionally connect a TouchOSC control surface on localhost or a private
   network. Select voices, control formant and drive with an XY pad, and
   receive meter values. The user explicitly enables the control port.
10. Use WCAG 2.2 AA criteria applicable to desktop software through WCAG2ICT
    guidance. Verify control semantics through AccessKit and Windows UI
    Automation, plus keyboard access, contrast, target size and reflow.
11. Human characters sound like a different person, not an effect. Each one
    is defined by what the listener should hear: Cowboy is lower and dusty
    with a nasal twang and a wide, lazy intonation. Batman is a low, close
    growl with a whispered edge and held-back intonation. Ring Announcer is a
    big, pushed voice through an arena PA. Movie Announcer is deep, close and
    heavily leveled. 0.2.0 delivers the sound of each character. Changing the
    accent, wording or delivery of a neutral read (a Southern drawl, a
    ring announcer's buildup) is not delivered: it needs the line to be
    regenerated from text, which cannot run live. That target is recorded as
    open in the decision ledger.

- Must-have for 0.2.0: voice library with search, live transformer, voice
  controls with named saves, import and export, recording and WAV conversion,
  virtual-cable routing with monitoring, MIDI notes, knobs and pads, an
  installer and a portable zip.
- Later: macOS/Linux, VST plugin, global hotkeys, a soundboard, 1.0 polish.
- Inputs/outputs: microphone, local demo or mono/stereo PCM WAV, with optional MIDI control. Output goes to a playback endpoint or a processed WAV.
- Offline: audio, MIDI and WAV processing work fully offline. Optional
  OSC carries numeric control data and preset selection only.
- Compatibility: retain every 0.1.0 preset name, CLI flag and voice file
  field. Older voice files load, with new fields at neutral defaults. The
  sound of a 0.1.0 name may change when it becomes a real voice change.
- Canonical plans: this brief plus `PLAN.md`. No external requirement IDs.

## Experience and brand

- Product name and voice: VoxForge. Playful but professional. Fun presets
  feel instant; pro presets feel clean.
- References: classic talkbox and vocoder effects for the pro side;
  immediate one-click character voices for the fun side.
- Brand assets: repository banner and studio spectrum illustrations.
- Colors/typography: simple dark studio theme, large preset buttons,
  system font. Tokens recorded in `PLAN.md` when the UI is built.
- Accessibility target: keyboard-operable presets and sliders, visible
  focus, sufficient contrast, status text for every control.
- Responsive: desktop window with a minimum usable size. No mobile layout.
- Localization: English only for 0.1.0.
- Design approver: Randy.

## Product shape and supported environments

- Product type: standalone desktop app plus CLI. Single-user, single
  binary per command. No service, no tenant model.
- Supported: Windows desktop, 64-bit, microphone and speakers. Rust
  toolchain 1.99.1 observed on this machine.
- Hosting: local machine only. No cloud, no data residency.
- Environments: local dev on Windows. No staging or production servers.
- Offline model: fully offline and standalone.

## Distribution, signing, and updates

- Distribution: open-source public repository with GitHub releases.
  Users run `cargo build --release` or download a release zip.
- Install/update/rollback/uninstall: per-user installer with no
  administrator prompt, or a portable zip, or build from source. Update by
  installing a newer release. Rollback means installing an earlier release.
  Uninstall from Windows Settings. No auto-update.
- Signatures: no code-signing certificate purchased yet. Windows may show
  SmartScreen. N/A for 0.1.0 with reason: solo beta, direct-source build
  is the trusted path.
- Checksum/SBOM: `cargo.lock` committed. Release checksums published with
  GitHub releases. No SBOM required for beta.
- Telemetry: none. No crash reporting, update checks, or license checks.

## Data, security, privacy, and compliance

- Data classes: microphone audio and WAV files. Both stay on the local
  machine. No personal data, credentials, or secrets leave the device.
- Authentication/roles: single local user. No auth, no sessions.
- Trust boundaries/complex code: none. Abuse cases: none beyond local
  file handling. Unsafe content: N/A.
- Encryption/secrets/audit/backup: N/A beyond local files. No secrets
  stored. Unprocessed audio is never persisted automatically.
- Privacy/legal/licensing: MIT or Apache-2.0 for source (decide in
  `PLAN.md`). No compliance review required for local beta.
- Vulnerability/patching/incident ownership: Randy via GitHub issues.

## Architecture and dependencies

- Style: Rust workspace with a shared DSP core library, plus a GUI
  binary and a CLI binary. One processing path for live and file modes.
- Reuse/extension: both binaries share the Vocoder processor and the voice
  files in `presets/`.
- DSP core: a pitch-synchronous voice transformer for natural voices, a
  spectral vocoder for synthetic ones, and one effects chain after both.
- Public contracts: preset file format is internal for 0.1.0. CLI flags
  are the public contract. No versioned API promise until 1.0.
- Integrations: local audio and MIDI endpoints, optional explicitly enabled
  OSC control over UDP. Audio stays on the machine.
- Scale: one voice, one stream. Upper bound is a few minutes of audio
  per file. No concurrency targets.
- Build-versus-buy: hand-rolled DSP to keep a single binary and avoid a
  heavy audio framework. CPAL for audio devices, clap for CLI, egui for
  GUI are standard choices, pinned in `PLAN.md`.
- Selected stack: Rust 1.99.1, CPAL 0.18.x, clap 4.x, egui 0.37.x
  (exact versions verified in `PLAN.md`). No rejected alternative
  recorded — see plan.

## Quality and reliability contract

- Acceptance: each journey above works without crash; voice engine delay
  under 45 ms; voices are measurably distinct; character voices land on
  their pitch and formant targets on real speech and stay recognizable to a
  speech recognizer; Clean keeps the natural voice; Singing keeps the sung
  note.
- Test levels: unit tests for DSP math and preset loading, integration
  tests for WAV round-trip with synthetic input, manual listening checks
  logged in `PLAN.md` (no golden audio fixtures for beta).
- Red drills: required for DSP guards and clippy/rustfmt gates. Scope and
  evidence in `PLAN.md`. Safe environment is this Windows machine.
- Accessibility/visual checks: keyboard focus order and contrast checked
  at the GUI milestone.
- Performance budgets: voice engine delay under 45 ms at 48 kHz plus a
  30 ms playback reserve; file processing faster than real time.
- Availability/durability: local app. No uptime target. Graceful failure:
  show an error if no audio device exists; never crash on bad WAV input.

## Release pipeline

- Source host: GitHub public repo, `main` branch, pull requests with
  review by Randy (single maintainer, self-approve allowed for beta).
- CI: GitHub Actions on push and pull request. Windows runner.
- Gates on merge: `cargo fmt --check`, `cargo clippy -- -D warnings`,
  `cargo test`, `cargo audit` if available, else documented deferral.
- Artifact registry: GitHub releases. Retain all releases.
- Versioning: semver starting at 0.1.0. `CHANGELOG.md` from Keep a
  Changelog. No deprecation policy for beta.
- Deployment: direct download. No staged rollout.
- Migrations: none. No database.
- Release approval/rollback: Randy approves. Last-good remains the prior
  release. No production promotion.

## Operations, support, and lifecycle

- Logs/metrics: local concise logs to stderr for errors only. No metrics.
- On-call/escalation/runbooks: N/A — desktop app, GitHub issues only.
- Support: GitHub issues. No severity targets for beta.
- Backup/disaster recovery: N/A beyond source in Git.
- Lifecycle alerts: N/A. Dependabot for dependency updates.
- Retirement: source stays public. Local files are user-owned. No data
  migration on retirement.

## Delivery constraints

- Milestones/deadlines: none committed. 0.1.0 beta is the first milestone.
- Team/skills: solo (Randy) plus AI assistance. Rust DSP is the main risk.
- Budget/procurement: none. No paid services.
- External approvals: none.

## Decision ledger

| Decision | State | Choice | Why / evidence | Owner | Due | Blocking impact |
|---|---|---|---|---|---|---|
| Primary user | Confirmed | Creators/entertainers | Fun-first v1, pro as secondary | Randy | — | None |
| Form | Confirmed | GUI + CLI, 0.1.0 beta | Owner chose both; beta not 1.0 | Randy | — | None |
| Audio modes | Confirmed | Live mic + WAV files | Owner chose both | Randy | — | None |
| Platforms | Confirmed | Windows only | Owner chose Windows-first | Randy | — | Defers macOS/Linux |
| Presets | Confirmed | Full set + custom sliders | Owner chose presets plus custom | Randy | — | None |
| Success bar | Confirmed | Fun + latency under 50 ms | Owner chose low-latency fun | Randy | — | None |
| Product name | Confirmed | VoxForge | Owner chose VoxForge | Randy | — | None |
| Distribution | Confirmed | Open-source public | Owner chose public | Randy | — | Requires license choice |
| DSP engine | Assumed | Channel vocoder bands + pitch/formant chain | Owner asked for professional quality; simplest pro-sounding core that covers talkbox plus fun voices | Randy | At 0.1.0 plan | None |
| GUI toolkit | Assumed | egui/eframe | Simple immediate-mode GUI for preset buttons and sliders; reversible | Randy | At plan | None |
| Audio backend | Assumed | CPAL | Cross-platform device I/O, small footprint | Randy | At plan | None |
| Signing | N/A | No signing for beta | No certificate; direct build is trusted path | Randy | — | SmartScreen warning |
| Voice engine | Revised 2026-11-29 | Transform the real voice for people and creatures; keep the synthesizer for machines | Owner report: characters sounded like one effect. Measured on the owner's recordings in `docs/verification` | Randy | Review | None |
| Voice count | Revised 2026-11-29 | Never state or test a number of voices | Owner: the number is not the point and the library will grow | Randy | Review | None |
| Clean and Singing | Revised 2026-11-29 | Natural voice with studio processing; the old synthesized sound is the Talkbox voice | The brief asks for clean, professional vocals | Randy | Review | Changes the sound of two 0.1.0 names |
| Accent and delivery change | Open | Not in 0.2.0 | Needs speech-to-text and regenerated speech, seconds per line, not live. A live neural timbre converter is a possible middle step and needs a decision on model size, hardware and voice licensing | Randy | Decide | Journey 11 partly open |
| Latency measure | Revised 2026-11-29 | Engine delay under 45 ms plus a 30 ms reserve, replacing 50 ms end to end | Formant-preserving shifting needs two pitch periods of audio; the reserve stopped buffer errors | Randy | Review | None |

## Readiness confirmation

- [x] Primary user, problem, first release, success measures, and non-goals
  are confirmed.
- [x] Critical journeys and supported environments are confirmed.
- [x] Brand inventory is empty; missing assets owned by Randy.
- [x] Workspace scanned (empty); reuse decisions recorded.
- [x] Distribution and update models confirmed or N/A.
- [x] Data, security, privacy boundaries confirmed (local only).
- [x] Release, operations owners confirmed or N/A.
- [x] Test and red-drill scope defined (see `PLAN.md`).
- [x] Owner confirms this brief as correct.

**Confirmation:** Randy, 2026-11-28 — confirmed as written (GUI + CLI beta).

**Revisions:** 2026-11-29, for the 0.2.0 voice transformer. Each revised or
open decision is marked in the ledger above and awaits owner review.
