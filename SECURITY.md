# Security Policy

## Reporting a Vulnerability

Do not disclose suspected vulnerabilities in public issues or discussions.

Use the repository host's private vulnerability reporting feature if it is
enabled. If no private channel is available, open a minimal public issue that
asks for a private contact without including exploit details, affected paths,
or reproduction steps.

## Scope and Response

- Affected versions: the current alpha line, currently `0.1.0-alpha.1`.
- Support commitment: there is no long-term support commitment for the alpha.
- Response: reports will be acknowledged when a maintainer is available; no
  fixed response time is promised yet.
- Disclosure: please allow a fix and coordination window before publishing
  details.

This file describes a reporting process; it does not replace the project's
technical security model. The main attack surface is untrusted directory
contents, filenames, and symlink targets processed by a local CLI.
