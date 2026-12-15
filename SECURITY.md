# Security policy

## Reporting a vulnerability

Please report vulnerabilities privately, never in a public issue: open the **Security** tab of the GitHub
repository and choose **Report a vulnerability**, GitHub's private vulnerability reporting
(<https://github.com/selfhost-it/melodico/security/advisories/new>). Only the maintainers see the report.

Include what you can: the version (`melodico --version`), how melodico runs (Docker, binary, NixOS), the
steps that show the problem and what an attacker gains. You get an answer in the report itself; once a fix
is released, the advisory is published with credit to you, unless you prefer otherwise.

## Supported versions

Fixes go into the latest release. Upgrade to it before you report: [docs/upgrade.md](docs/upgrade.md).

## Scope

melodico's own code, its Docker image and its release archives. The design choices behind its security
are in [docs/architecture.md](docs/architecture.md). A problem in a dependency that affects melodico is in
scope too.
