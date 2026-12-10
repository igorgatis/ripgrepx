# ripgrepx (`rgx`)

[![CI](https://github.com/igorgatis/ripgrepx/actions/workflows/ci.yml/badge.svg)](https://github.com/igorgatis/ripgrepx/actions/workflows/ci.yml)
[![PyPI](https://img.shields.io/pypi/v/ripgrepx.svg)](https://pypi.org/project/ripgrepx/)
[![npm](https://img.shields.io/npm/v/ripgrepx.svg)](https://www.npmjs.com/package/ripgrepx)
[![crates.io](https://img.shields.io/crates/v/ripgrepx.svg)](https://crates.io/crates/ripgrepx)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Instant ripgrep for codebases you search over and over.**

`rgx` is [ripgrep](https://github.com/BurntSushi/ripgrep)'s matcher fronted by a [Russ Cox–style
trigram index](https://swtch.com/~rsc/regexp/regexp4.html) — the candidate-index idea behind Google
Code Search and [`zoekt`](https://github.com/sourcegraph/zoekt). The index narrows *which* files to
scan; **ripgrep still does the matching**, so results are byte-for-byte `rg`'s, just faster. A stale
index can only cost a little speed, never a missed or invented match. It searches content (full
ripgrep regex) and locates files by name (find/fd-style), from the terminal or an AI agent over MCP.

Warm, `rgx` answers most queries in tens of milliseconds where `rg` takes 100 ms to 2 s — a **10–50×**
speedup on the kind of symbol searches a developer actually runs, up to **117×** on the most
selective. See the [benchmarks](#benchmarks) for the full numbers.

## Install

`rgx` is one self-contained ~3 MB binary — ripgrep's engine is linked in, so you do **not** need `rg`
installed. Pick whichever channel you prefer:

```sh
# curl | sh — prebuilt binary, no toolchain (macOS/Linux; re-run to update)
curl -fsSL https://raw.githubusercontent.com/igorgatis/ripgrepx/main/install.sh | sh

# npm — fetches the right prebuilt binary
npm install -g ripgrepx

# pipx (or pip) — prebuilt wheel that bundles the binary
pipx install ripgrepx

# Cargo — prebuilt via binstall, or compiled from source
cargo binstall ripgrepx
cargo install ripgrepx
```

Or download a prebuilt archive (Windows included) from the
[latest release](https://github.com/igorgatis/ripgrepx/releases/latest) and put `rgx` on your `PATH`.
On **Windows**, use npm, pipx, Cargo, or the release `.zip` (`x86_64-pc-windows-msvc` /
`aarch64-pc-windows-msvc`).

### Getting started (contributors)

Install [mise](https://mise.jdx.dev), then from a clone run `mise install` and `mise run setup`. `mise tasks`
lists the tasks; `mise run pre-submit` is the gate. Details: [`CONTRIBUTING.md`](CONTRIBUTING.md).

## For AI agents

`rgx` is built first for AI coding agents: fast, token-frugal code search an agent calls over **MCP**
or as a **CLI**. After installing the binary above, one command wires it into your agent:

```sh
rgx --agent install            # auto-detect installed agents and install the rgx bundle for each
rgx --agent install codex      # or name one or more: claude, codex, cursor, gemini, vscode
rgx --agent install --dry-run  # preview the exact changes; --yes (-y) applies without prompting
rgx --agent list               # show detected agents + install status
rgx --agent uninstall          # remove exactly what install wrote
```

`install` and `uninstall` **print the exact changes and ask before touching anything** (`--yes` skips
the prompt, and is required when stdin isn't a TTY; `--dry-run` only previews). `install` is
deliberately non-intrusive: it writes **only where rgx owns the namespace** (Claude's
skill dir, a Gemini extension), and for shared files it edits **idempotently** — a removable marked
block in `AGENTS.md` / `copilot-instructions.md`, or a merged `"rgx"` key in `.cursor/mcp.json` /
`.vscode/mcp.json`. It never blind-appends to a file you authored, and `uninstall` reverses it
exactly. MCP registration that belongs to a host's own CLI (`claude`/`codex mcp add`) is **printed
for you to run**, not executed.

| Agent | What it installs | Scope (`--user` / `--project`) |
| --- | --- | --- |
| **Claude Code** | `…/.claude/skills/rgx/SKILL.md` + prints `claude mcp add` | user (default) or project |
| **Codex** | marked block in `…/.codex/AGENTS.md` + prints `codex mcp add` | user (default) or project |
| **Gemini CLI** | `…/.gemini/extensions/rgx/` (manifest + context, carries MCP) | user (default) or project |
| **Cursor** | `.cursor/rules/rgx.mdc` + `"rgx"` in `.cursor/mcp.json` | project only |
| **VS Code (Copilot)** | `"rgx"` in `.vscode/mcp.json` + block in `.github/copilot-instructions.md` | project (default) or user |

Scope defaults to user-global for tools that support it, so a personal preference doesn't land in a
teammate's repo; pass `--project` to commit it, or `--user` to keep Cursor/VS Code out of the tree.
For an agent not listed, `rgx --agent skill` prints the raw markdown and the MCP config is just
`{ "mcpServers": { "rgx": { "command": "rgx", "args": ["--agent", "mcp"] } } }` (VS Code uses the key
`"servers"` instead of `"mcpServers"`).

### Token savings (`--compact`)

Like [rtk](https://github.com/rtk-ai/rtk), `rgx` can compact search output to save agent tokens:
`--compact` groups matches by file (the path is printed once), pages the result behind an opaque
cursor, and trims very long lines around the match. Unlike a lossy filter, **nothing is dropped** —
the match set is exactly `rg`'s, the header reports the full total so you know what you have not seen,
and because the index is warm, fetching the next page is cheap, so every match stays reachable.

```sh
rgx --compact 'fn .*Handler'                 # grouped + paged; footer prints the next-page command
rgx --compact --cursor '<token>'             # next page (token copied from the footer)
rgx --compact -l 'fn .*Handler'              # matching files only;  -c for per-file counts
rgx --sortr=modified 'fn .*Handler'          # order results (like rg --sort); works bare too
```

```
[matches 1-50 of 142 in 18 files]
src/server.rs
  210: fn content_search(...) -> Result<()> {
src/main.rs
  168: fn content_cmd(args: &[String]) -> ExitCode {
next: rgx --compact --cursor '9d13ff881'
```

The cursor records the entire query (pattern + every flag) plus a keyset resume position, so the next
page is always the same search — never a different one — and a result set that changed between pages
is flagged with a `note:` line. The token you echo back is a short id: the daemon parks the cursor for
a couple of minutes and hands you the id in its place. It's single-use; if it expires (or the daemon
was stopped) you get `pagination expired — re-run the search`.

### Ordering (`--sort` / `--sortr`)

`--sort=KEY` / `--sortr=KEY` reorder results — ripgrep's own flags and vocabulary (`path`, `modified`,
`accessed`, `created`), plus rgx's `weight` for **relevance**: tag regex alternation branches with
`<label>`, weight them with `--weights`, and each file floats up by its highest-weighted matched branch
(untagged matches sink last). Weights are relative ranks — any numbers, larger first, not probabilities.
The `<label>` tags are stripped before searching, so the match set stays exactly `rg`'s — reordering
only, nothing dropped. Works on the bare search (like `rg --sort`) and in `--compact`/MCP (where the
order holds across pages).

```sh
rgx --sort=weight --weights=impl:0.7,call:0.3 'fn (process<impl>|process\(<call>)'
```

### MCP or CLI

- **MCP** — `rgx --agent mcp` exposes `content_search` (returns the `--compact` paged view by
  default; pass the response `cursor` to advance, or `files_only`/`count` to orient), `file_search`,
  and `status`. See [`docs/mcp.md`](docs/mcp.md).
- **CLI** — a near-drop-in for `rg`: `rgx <pattern>` takes the same command line and just runs
  faster. A bare `rgx <pattern>` is plain (accelerated) ripgrep; `rgx --find <name>` locates files; `--server`
  manages the daemon. See [`docs/cli.md`](docs/cli.md).

State (index + daemon socket) lives outside the repo under `$RGX_CACHE_DIR`, else the config file's
`cache_dir`, else `$XDG_CACHE_HOME/rgx`, else `~/.cache/rgx` — a rebuildable cache, safe to delete,
never written into the indexed tree.

## Config

Optional TOML at `$RGX_CONFIG`, else `$XDG_CONFIG_HOME/rgx/config.toml`, else
`~/.config/rgx/config.toml`. A missing file is fine; a malformed or invalid one is an error.

```toml
# Base directory for the rebuildable cache (index + socket). $RGX_CACHE_DIR overrides this.
# Must be an absolute path (no ~ expansion).
cache_dir = "/var/tmp/rgx-cache"

# Persist the index only if the cold build took at least this long; below it the index stays
# RAM-only and is rebuilt on each daemon start. 0 always persists. Default 1000.
persist_threshold_ms = 1000

# Exit the daemon after this many seconds with no search, freeing its RAM; the next search
# respawns it. Zero or negative stays resident forever. Default 3600.
idle_timeout_secs = 3600
```

## Benchmarks

rgx (**warm daemon**, index resident) vs **ripgrep 15.1.0** on four real repositories. Output is
byte-for-byte `rg`'s, so this measures only how much less work the index lets ripgrep do.

| repo | files | index size | cold build |
| --- | --- | --- | --- |
| [lucene](https://github.com/apache/lucene) | 7.4k | 22 MB | ~1.5 s |
| [vscode](https://github.com/microsoft/vscode) | 15.1k | 46 MB | ~1.2 s |
| [kubernetes](https://github.com/kubernetes/kubernetes) | 30.2k | 53 MB | ~1.5 s |
| [linux](https://github.com/torvalds/linux) | 93.6k | 210 MB | ~7.4 s |

Real queries (the kind of symbol / error string / API name a developer actually searches for, drawn
from each project's own code and commit history), `mean ± σ` over 10 runs:

| repo | query | `rg` | `rgx` | speedup |
| --- | --- | --- | --- | --- |
| lucene | `CorruptIndexException` | 101 ± 1 ms | 6.9 ± 0.1 ms | **15×** |
| lucene | `IndexWriter` | 103 ± 1 ms | 38.1 ± 0.3 ms | **3×** |
| lucene | `TieredMergePolicy\|LogMergePolicy` | 101 ± 1 ms | 10.9 ± 0.2 ms | **9×** |
| vscode | `TreeDataProvider` | 202 ± 5 ms | 4.4 ± 0.3 ms | **46×** |
| vscode | `onDidChangeConfiguration` | 201 ± 2 ms | 23.5 ± 0.3 ms | **9×** |
| vscode | `registerCommand` | 200 ± 3 ms | 19.7 ± 0.3 ms | **10×** |
| kubernetes | `func (kl *Kubelet)` | 408 ± 6 ms | 3.5 ± 0.2 ms | **117×** |
| kubernetes | `context deadline exceeded` | 414 ± 7 ms | 5.6 ± 0.2 ms | **74×** |
| kubernetes | `EndpointSlice` | 408 ± 6 ms | 16.4 ± 0.3 ms | **25×** |
| kubernetes | `metav1.ObjectMeta` | 411 ± 7 ms | 71.7 ± 0.3 ms | **6×** |
| linux | `struct task_struct` | 1592 ± 50 ms | 70.5 ± 0.8 ms | **23×** |
| linux | `kmalloc` | 1444 ± 38 ms | 133.2 ± 1.1 ms | **11×** |
| linux | `EXPORT_SYMBOL_GPL` | 2185 ± 126 ms | 135.0 ± 0.7 ms | **16×** |
| linux | `MODULE_LICENSE` (broad) | 2146 ± 79 ms | 420.8 ± 1.6 ms | **5×** |

The more selective the query, the bigger the win (a rare symbol touches few files; a `func (kl
*Kubelet)` receiver hits 13 of 30k). rgx is also markedly **more consistent**: its σ stays around a
millisecond while a full `rg` scan's swings with cache state (linux `EXPORT_SYMBOL_GPL`: rg 2185 ± 126
ms vs rgx 135.0 ± 0.7 ms). The full set is in [`benches/baseline.txt`](benches/baseline.txt).

**Honest caveat.** A *fallback* query the index can't narrow — no usable trigram, e.g. `\w+` or a
2-char pattern — is handled by an in-process pipelined scan and lands at **parity** with `rg`. The one
exception is a *match-everything* query like `.*` over the largest repo (printing all 1.5 GB), at
~**0.8×**: a degenerate "cat the repo", not a search. See
[`docs/querying.md`](docs/querying.md#fallback-throughput-the-one-residual) for why.

### Methodology

- Machine: 12-core / 24 GB, macOS; **ripgrep 15.1.0** (`rg --version`, recorded by the harness);
  timings via `hyperfine` (1 warmup, 10 runs, reported as mean ± σ), output discarded.
- `rgx <pattern> <repo>` (CLI talking to its warm daemon) vs `rg -n <pattern> <repo>`; both pipe to
  the same sink, so the comparison is apples-to-apples.
- Reproduce: `RGX=target/release/rgx benches/bench.sh <repo> <pattern>...` (the script prints the `rg`
  version, warms the daemon, benchmarks each pattern, and flags any regression). Numbers vary with
  hardware, cache state, and machine load — rgx's latency-bound times are the more load-sensitive side,
  so these (taken under light load) are conservative; the speedups and "rgx faster" verdict are stable.

## Documentation

- [`docs/design.md`](docs/design.md) — mission, the index-in-front-of-ripgrep model, correctness
  contract, open questions.
- [`docs/cli.md`](docs/cli.md) — command surface and the `--server` gate.
- [`docs/mcp.md`](docs/mcp.md) — the agent-facing MCP tools.
- [`docs/indexing.md`](docs/indexing.md) — write path: building, storing, and keeping the trigram
  index fresh, plus the ripgrep-parity walk.
- [`docs/querying.md`](docs/querying.md) — read path: regex→trigram query, candidate selection,
  ripgrep confirm, output/paging, and benchmark results vs `rg`.
- [`docs/profiling.md`](docs/profiling.md) — how to profile build/query (criterion, samply, dhat).
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — build/test/lint, conventions, and the release process.

## License

MIT — see [LICENSE](LICENSE).
