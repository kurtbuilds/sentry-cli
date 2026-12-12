# sentry-cli

A small CLI for managing Sentry issues. Installs a binary named `sentry`.

## Install

```bash
just install
```

## Configuration

Put your settings in `~/.config/sentry-cli/config.toml`:

```toml
auth_token = "sntryu_..."   # required; needs event:read, and event:write to resolve
org = "my-org"              # required; organization slug
project = "my-project"      # optional; limits `list` to one project
url = "https://sentry.io"   # optional; this is the default
```

Since it holds a token, keep the file private: `chmod 600 ~/.config/sentry-cli/config.toml`.
The file location follows `$XDG_CONFIG_HOME`, and `$SENTRY_CONFIG` overrides it with an explicit path.

Each setting can be overridden by an environment variable (also read from a `.env`
file in the current directory) or a flag. Precedence: flag, then environment, then config file.

| Config key | Variable | Flag |
|---|---|---|
| `auth_token` | `SENTRY_AUTH_TOKEN` | `--auth-token` |
| `org` | `SENTRY_ORG` | `--org`, `-o` |
| `project` | `SENTRY_PROJECT` | `--project`, `-p` |
| `url` | `SENTRY_URL` | `--url` |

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
