# Security Policy

## Supported versions

Samtix is pre-1.0. Security fixes go into the latest release and the `main` branch.

## Reporting a vulnerability

Please **do not open a public issue** for security problems.

Report them privately through GitHub: open the [Security tab](https://github.com/samt-qa/Samtix/security) of this repository and choose **Report a vulnerability**. Please include:

- what the problem is and its impact,
- steps to reproduce, or a proof of concept,
- your Samtix and Windows versions.

We aim to acknowledge reports within 5 working days and to agree on a disclosure date with you.

## Scope

Areas of particular interest:

- the IPC channel between `samtix-settings` and `samtix` (a named pipe, per user),
- the settings and import files under `%APPDATA%\Samt\Samtix`,
- the "Run as administrator" mode,
- the Explorer context-menu integration (Phase 4).

Samtix sends no telemetry. The only network request is the manual “Check for updates” to the GitHub Releases API.
