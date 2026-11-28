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

Microphone audio and WAV files stay on the device. OSC is off by default. When enabled, its UDP control socket accepts commands from the configured controller IP on a private network or localhost and returns numerical levels. Use a trusted network. There are no accounts or telemetry.
Threat surface is local file parsing (preset JSON, WAV headers) and
audio-device streams; malformed input must error, never crash or silently
fall back to defaults.
