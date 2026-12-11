# CLAUDE.md

`rgx` is a candidate-index layer in front of ripgrep: the index narrows which files get scanned,
ripgrep does the matching. Correctness is ripgrep's, speed is ours.

## Docs

- [`README.md`](README.md) — what it is, install & use.
- [`docs/design.md`](docs/design.md) — mission, model, correctness contract, open questions.
- [`docs/cli.md`](docs/cli.md) — command surface and the `--server` gate.
- [`docs/mcp.md`](docs/mcp.md) — agent-facing MCP tools.
- [`docs/indexing.md`](docs/indexing.md) — write path: building, storing, and keeping the trigram
  index fresh, plus the ripgrep-parity walk.
- [`docs/querying.md`](docs/querying.md) — read path: regex→trigram query, candidate selection,
  ripgrep confirm, output/paging.
- [`docs/profiling.md`](docs/profiling.md) — profiling the build/query paths (criterion, samply, dhat).

Development process — build/test/lint commands, conventions, testing, and the release flow — lives in
[`CONTRIBUTING.md`](CONTRIBUTING.md), imported below.

Branches live in worktrees made with `wt switch --create <branch>` ([worktrunk](https://worktrunk.dev)), at most 5
per repo (main included). Finish with `wt merge queue` or `wt remove`; `wt step prune` frees merged ones.

Commit to the local `queue` branch, never to `main`. `mise run push` checks `queue` (pre-submit, gitleaks, Claude
security review) and fast-forwards `origin/main`; `mise run release <X.Y.Z>` runs the release check and pushes the
`vX.Y.Z` tag that publishes (`release` skill). Never push `main` or a `v*` tag by hand or use `--no-verify`. Once per
clone: `mise run release-setup`.

Agent skills come from mise (`[skills]` in `mise.toml`, locked in `mise.lock`): `mise` for tools, tasks and CI,
`release` for queue, push and release, and `worktrunk` and `wt-switch-create` with worktrunk. `mise install` links
them into `.claude/skills`; do not commit the links.

@CONTRIBUTING.md
