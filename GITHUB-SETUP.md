# GitHub setup — VoxForge

Settings for `RandyNorthrup/voxforge` that live on GitHub instead of in the
repository.

## Repository

- Visibility: Public
- Description: Live voice changer for Windows. Become Batman, a cowboy, a
  dragon or a robot in real time, with studio vocals, effects, MIDI control
  and recording. Studio app and CLI, written in Rust.
- Topics: voice-changer, voice-effects, voice-modulator, real-time-audio,
  pitch-shift, formant, vocoder, autotune, audio-effects, midi, osc,
  streaming, windows, rust, egui, cpal, cli, open-source
- License: MIT

Apply the description and topics from a signed-in shell:

```powershell
gh repo edit RandyNorthrup/voxforge --description "Live voice changer for Windows. Become Batman, a cowboy, a dragon or a robot in real time, with studio vocals, effects, MIDI control and recording. Studio app and CLI, written in Rust."
```

## Social preview

The artwork is `assets/social-preview.svg`, rendered to
`assets/social-preview.png` at 1280 × 640. Upload the PNG at
**Settings → General → Social preview**. GitHub offers no API for this
image, so it is uploaded by hand after the artwork changes.

## Secrets

The weekly Codex Security workflow needs the repository secret
`CODEX_SECURITY_API_KEY` (an OpenAI API key) at **Settings → Secrets and
variables → Actions**. Without it the workflow runs and reports nothing.
The action is pinned to commit `02c70601a70dde2d1c9c9867d4ead298370890d1`
(action-v0.11.0). Replace the pin with the distribution commit from the
release notes when upgrading.

Releases use the built-in `GITHUB_TOKEN` and need no extra secret.

## Branch protection

Recommended for `main`: require a pull request and the `quality`,
`supply-chain` and `secrets` checks.

## Workflows

| Workflow | Trigger | What it does |
|---|---|---|
| `ci.yml` quality | push, pull request | Format, strict lint, tests, release build, TouchOSC layout check, installer build, accessibility tool build |
| `ci.yml` supply-chain | push, pull request | `cargo audit`, `cargo deny check`, `cargo machete` |
| `ci.yml` secrets | push, pull request | gitleaks over the full history |
| `codex-security.yml` | Mondays 07:23 UTC, manual | Codex Security repository scan |
| `release.yml` | tag `v*.*.*` | Tests, release build, installer, portable zip, checksums, GitHub release with notes from `CHANGELOG.md` |

Dependabot checks Cargo dependencies weekly (`.github/dependabot.yml`).

## Cutting a release

1. Set the same version in `crates/dsp/Cargo.toml`, `crates/cli/Cargo.toml`
   and `crates/gui/Cargo.toml`, and run `cargo build` so `Cargo.lock` follows.
2. Move the `Unreleased` notes in `CHANGELOG.md` under a `## [x.y.z] - date`
   heading. The release notes are copied from that section.
3. Merge to `main`, then tag and push:

```powershell
git tag v0.2.0
git push origin v0.2.0
```

The workflow refuses a tag that does not match the crate version.
