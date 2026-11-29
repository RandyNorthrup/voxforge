# GitHub setup — VoxForge

Settings for `RandyNorthrup/voxforge` that live on GitHub instead of in the
repository.

## Repository

- Visibility: Public
- Description: Real-time voice changer for Windows. Turn your own voice into
  Batman, a cowboy, a dragon or a robot live, with pitch and formant
  shifting, autotune, effects, MIDI control and recording. Works with
  Discord, OBS and games through a virtual cable. Installer, studio app and
  CLI, written in Rust.
- Website: https://github.com/RandyNorthrup/voxforge/releases/latest
- Topics (GitHub allows 20): audio-effects, autotune, cli, discord, egui,
  formant, midi, obs, osc, pitch-correction, pitch-shift, real-time-audio,
  rust, streaming, vocoder, voice-changer, voice-effects, voice-modulator,
  voice-transformer, windows
- License: MIT

Change them from a signed-in shell:

```powershell
gh repo edit RandyNorthrup/voxforge --description "New description" --add-topic new-topic --remove-topic old-topic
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

`main` is protected (set 2026-11-29):

- Changes arrive through a pull request. No approving review is required,
  because the project has one maintainer.
- The `quality`, `supply-chain` and `secrets` checks must pass.
- Review conversations must be resolved.
- Force pushes and branch deletion are blocked.
- The rules apply to administrators too.

To change them: **Settings → Branches**, or
`gh api repos/RandyNorthrup/voxforge/branches/main/protection`.

## Security and quality scanning

Enabled on GitHub (set 2026-11-29):

| Feature | What it does |
|---|---|
| CodeQL default setup, extended query suite | Scans Rust and the workflow files for security and quality problems on pushes, pull requests and a weekly schedule |
| Secret scanning with push protection | Blocks pushes that contain recognized credentials |
| Dependabot alerts and security updates | Reports vulnerable dependencies and opens pull requests that fix them |
| Dependabot version updates | Weekly Cargo updates (`.github/dependabot.yml`) |
| Private vulnerability reporting | Lets researchers report privately, as `SECURITY.md` describes |

Results appear under the repository's **Security** tab.

## Workflows

| Workflow | Trigger | What it does |
|---|---|---|
| `ci.yml` quality | pull request, push to `main` | Format, strict lint, tests, release build, TouchOSC layout check, installer build, accessibility tool build |
| `ci.yml` supply-chain | pull request, push to `main` | `cargo audit`, `cargo deny check`, `cargo machete` |
| `ci.yml` secrets | pull request, push to `main` | gitleaks over the full history |
| CodeQL (managed by GitHub) | pull request, push to `main`, weekly | Security and quality analysis |
| `codex-security.yml` | Mondays 07:23 UTC, manual | Codex Security repository scan |
| `release.yml` | tag `v*.*.*` | Tests, release build, installer, portable zip, checksums, GitHub release with notes from `CHANGELOG.md` |

Dependabot checks Cargo dependencies weekly (`.github/dependabot.yml`).

## Cutting a release

1. Set the same version in `crates/dsp/Cargo.toml`, `crates/cli/Cargo.toml`
   and `crates/gui/Cargo.toml`, and run `cargo build` so `Cargo.lock` follows.
2. Move the `Unreleased` notes in `CHANGELOG.md` under a `## [x.y.z] - date`
   heading. The release notes are copied from that section.
3. Merge the pull request to `main`, then tag and push:

```powershell
git tag v0.2.0
git push origin v0.2.0
```

The workflow refuses a tag that does not match the crate version.
