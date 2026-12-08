# Security Policy

## Supported versions

Lahak is pre-1.0. Security fixes are provided for the latest published `0.x`
release. Upgrade to the newest minor version before reporting an issue that may
already be fixed.

## Reporting a vulnerability

Please do **not** open a public issue for a security problem.

Report it privately through GitHub's private vulnerability reporting:

<https://github.com/lahak-dev/lahak/security/advisories/new>

If you cannot use GitHub, email <mkriheli@gmail.com> with:

- the affected crate and version;
- a description of the issue and its impact;
- a minimal reproduction or proof of concept;
- any suggested fix.

We will acknowledge the report within three business days, keep you informed as
we investigate, and credit you in the advisory unless you prefer otherwise.
Please give us a reasonable window to release a fix before public disclosure.

## Scope

Reports are especially useful for the security-sensitive parts of the
framework:

- CSRF protection and the CSRF-protected form extractor;
- session cookies and session storage;
- authentication, password hashing, login rate limiting, and password reset
  tokens;
- admin authentication, permissions, and object-level authorization;
- security headers, host validation, safe redirects, and request body limits;
- template escaping and asset serving;
- email header and address validation.

Vulnerabilities in third-party dependencies should be reported upstream. If a
dependency issue affects Lahak's secure defaults, tell us as well.
