# Security Policy

## Supported versions

Only the latest release is supported. Report issues against `main` or
the newest release.

## Reporting a vulnerability

Open a private report via GitHub Security Advisories at
https://github.com/RandyNorthrup/voxforge/security/advisories — do not open
a public issue for security bugs.

Include steps to reproduce, impact, and any proof of concept. Expect an
acknowledgement within a week. If you do not hear back, ping the
maintainer by reopening the advisory.

## Scope notes

Microphone audio and WAV files stay on the device. OSC is off by default. When enabled, its UDP control socket accepts commands from the configured controller IP on a private network or localhost and returns numerical levels. Use a trusted network. There are no accounts or telemetry.
Threat surface is local file parsing (voice JSON, settings, WAV headers),
MIDI input, the optional OSC socket and audio-device streams. Malformed
input must produce an error, never a crash or a silent fallback to
defaults. Imported voice names are restricted to lowercase letters, digits,
hyphens and underscores before they are used as file names.

Release downloads are not code-signed. Verify them against the
`SHA256SUMS.txt` published with each release.
