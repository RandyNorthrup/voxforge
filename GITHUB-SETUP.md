# GitHub setup — VoxForge

Everything needed when the repo is created as `RandyNorthrup/voxforge`.

## Repository

- Name: `voxforge`
- Visibility: Public
- Description (paste verbatim): Standalone Rust vocoder with instant one-click voice effects (robot, alien, monster, batman, cowboy) plus clean pro presets for singing and voice-over. Live mic and WAV file modes, GUI + CLI, Windows first. 0.1.0 beta.
- Website (optional): leave blank for beta.
- Topics/tags (paste all 20): vocoder, voice-effects, voice-changer, audio-effects, rust, gui, cli, real-time-audio, talkbox, singing, voice-over, windows, open-source, channel-vocoder, formant, pitch-shift, wav, cpal, egui, mit-license
- License: MIT (file already at repo root)

## Social preview

GitHub needs a PNG (`1280 x 640`) for the social preview. The artwork is
committed as an SVG so it stays editable:

1. Export `assets/social-preview.svg` to a `1280 x 640` PNG. Any editor
   works, e.g. Figma, Inkscape, or https://www.svg2png.com/ — upload the
   SVG there and download the PNG.
2. On GitHub: repo page → **Settings** → **General** → **Social Preview**
   → **Edit** → **Upload image** → upload the PNG → **Save**.

Chrome Control MCP (your `chrome-control` server) can drive this since the
2026-11-28 settings restore: start a session with the `mcp__chrome_control__browser_*`
tools loaded, open `https://github.com/RandyNorthrup/voxforge/settings` in
the agent tab (your signed-in session), take a snapshot, and use
`browser_upload` on the file input — no native dialog needed. The server
binary, entry file, and approval rules were already in place; only the
`mcpServers` entry in `~/.config/muse/settings.json` had been dropped, and
is restored (backup at `settings.json.bak-2026-11-28`).

## Secrets and owners actions

1. Add the repository secret `CODEX_SECURITY_API_KEY` (OpenAI API key) at
   **Settings → Secrets and variables → Actions** → **New repository
   secret**. See also https://www.codex-docs.com/en/docs/security/cli/ci/github
2. The workflow already pins the reviewed SHA
   `02c70601a70dde2d1c9c9867d4ead298370890d1` (action-v0.11.0). When
   upgrading, replace it with the distribution SHA from the new
   `openai/codex-security` Action release notes:
   https://github.com/openai/codex-security/tree/main/github-action#quick-start
3. Push with `main` as the default branch, then enable branch protection
   on `main`: require pull requests and the `quality` job status.

## CI/CD map

| Workflow | Trigger | What it does |
|---|---|---|
| `ci.yml` (quality) | push, pull request | fmt, clippy pedantic, tests, release build |
| `ci.yml` (supply-chain) | push, pull request | `cargo audit`, `cargo deny check` |
| `ci.yml` (secrets) | push, pull request | gitleaks full-history scan |
| `codex-security.yml` | Monday 07:23 UTC + manual | Codex Security repository scan (needs key + SHA above) |
| `release.yml` | tag `v*.*.*` | release build, zip, GitHub release (feeds the Downloads badge) |

Dependabot (Cargo, weekly) is at `.github/dependabot.yml`.
