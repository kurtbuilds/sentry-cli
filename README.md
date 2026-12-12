# sentry-cli

A small CLI for managing Sentry issues. Installs a binary named `sentry`.

## Install

```bash
just install
```

## Configuration

Set these in your environment or in a `.env` file in the current directory:

| Variable | Flag | Notes |
|---|---|---|
| `SENTRY_AUTH_TOKEN` | `--auth-token` | Required. Needs `event:read`; `event:write` to resolve. |
| `SENTRY_ORG` | `--org`, `-o` | Required. Organization slug. |
| `SENTRY_PROJECT` | `--project`, `-p` | Optional. Limits `list` to one project. |
| `SENTRY_URL` | `--url` | Optional. Defaults to `https://sentry.io`. |

## Usage

```bash
sentry list                          # unresolved issues, most recently seen first
sentry list "is:unresolved level:error" --sort freq -n 50
sentry list --period 24h -e production
sentry resolve RUST-12 RUST-15       # mark resolved
sentry resolve RUST-12 --in-next-release
sentry unresolve RUST-12
sentry context RUST-12               # markdown: details, stack trace, breadcrumbs, tags
sentry context RUST-12 --json        # raw issue + latest event
```

Issues can be referenced by short ID (`RUST-12`) or numeric ID.
