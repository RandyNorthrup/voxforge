# Security Policy

## Supported versions

Only the latest `0.1.x` beta is supported. Report issues against `main`
or the newest release.

## Reporting a vulnerability

Open a private report via GitHub Security Advisories at
https://github.com/RandyNorthrup/voxforge/security/advisories — do not open
a public issue for security bugs.

Include steps to reproduce, impact, and any proof of concept. Expect an
acknowledgement within a week. If you do not hear back, ping the
maintainer by reopening the advisory.

## Scope notes

VoxForge is a local-only desktop app: microphone audio and WAV files never
leave the device. No telemetry, no accounts, no network at runtime.
Threat surface is local file parsing (preset JSON, WAV headers) and
audio-device streams; malformed input must error, never crash or silently
fall back to defaults.
