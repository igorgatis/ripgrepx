# Security review notes

Updated: 2026-12-20

Context for the release review. Facts from the docs, the workflows and `src/transport.rs` on that date.

## What it is

- `rgx`, a public, MIT-licensed command-line tool: a trigram index in front of ripgrep. It reads the files of the
  directory it is run in and writes a rebuildable cache (index and daemon socket) under the user's cache directory.
- No server of ours, no accounts, no telemetry, no personal data. It makes no network connection of its own.
- A per-project daemon answers searches over a local socket, or over loopback TCP where sockets are not available.
  Any local user can reach loopback TCP, so there a client first sends the daemon's token: 16 random bytes from
  the operating system, published in the port file inside the owner's per-user state folder. A connection without
  it is dropped before any request.
- It runs with the user's own rights and is given untrusted input: file contents, file names, patterns and, over
  MCP, requests written by an AI agent. Results are ripgrep's; the index only narrows which files are scanned.

## How it ships

- `mise run release X.Y.Z` runs the checks and pushes the `vX.Y.Z` tag; `.github/workflows/release.yml` then
  publishes binaries to the GitHub release and packages to npm, crates.io and PyPI. `install.sh` downloads a
  release binary.
- PyPI uses Trusted Publishing (OIDC, environment `release`): no stored token.

## Deliberate exceptions (`.config/guard.json`)

- `workflow-secrets`: npm and crates.io are still published with the repository secrets `NPM_TOKEN` and
  `CARGO_REGISTRY_TOKEN`. To do: move both to trusted publishing, then delete the secrets (owner, at each
  registry).
- `tag-release`: releases are tags on `main`; there is no `release` branch to check a tag against. The pre-push
  hook refuses a `v*` tag that did not pass the release check. To do: make the workflow refuse a tag whose commit
  is not on `origin/main`.
