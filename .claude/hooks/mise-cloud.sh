#!/usr/bin/env bash
# SessionStart hook. On every machine with mise: links this repo's agent skills (`mise skills sync`) and makes
# every later Bash command run `mise hook-env`, as `mise activate` does before each prompt
# (https://mise.jdx.dev/agents.html). In Claude Code cloud sessions (CLAUDE_CODE_REMOTE=true) it also trusts
# the repo, installs mise if the environment's setup script did not (pinned version and SHA-256 below), its mise
# tools, the release pre-push hook (mise run release-setup) and the packages (mise run setup). Its stderr also
# goes to /tmp/mise-cloud-hook.log.
# Repos copy it verbatim to .claude/hooks/mise-cloud.sh from agent-skills lib/cloud/mise-cloud.sh at the ref
# they pin; the baseline guard (rule cloud-hook) fails when the copy differs.
set -uo pipefail

cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
remote=false
[[ "${CLAUDE_CODE_REMOTE:-}" == "true" ]] && remote=true
[[ "$remote" == true ]] && exec 2> >(tee -a /tmp/mise-cloud-hook.log >&2)

install_mise() {
  local version=2026.12.6 arch sum tmp
  case "$(uname -m)" in
    x86_64) arch=x64; sum=78c52668fc94bc7e4b82a902f9a192f80296edd7a04990c4ff4da47d174ccdef ;;
    aarch64 | arm64) arch=arm64; sum=1ce80ad2b79f13e322c33ae25ecb221b1951fc25c85d5c52a19d05d5d6772395 ;;
    *) return 1 ;;
  esac
  tmp=$(mktemp -d)
  local url="https://github.com/jdx/mise/releases/download/v${version}/mise-v${version}-linux-${arch}"
  curl -fsSL -o "$tmp/mise" "$url" &&
    echo "$sum  $tmp/mise" | sha256sum -c --quiet &&
    mkdir -p "$HOME/.local/bin" && install -m 755 "$tmp/mise" "$HOME/.local/bin/mise"
  local status=$?
  rm -rf "$tmp"
  return $status
}

if ! command -v mise >/dev/null 2>&1; then
  [[ "$remote" == true ]] || exit 0
  echo "mise is missing (no setup script in this environment): installing it" >&2
  install_mise || { echo "installing mise failed" >&2; exit 2; }
  export PATH="$HOME/.local/bin:$PATH"
  [[ -n "${CLAUDE_ENV_FILE:-}" ]] && echo "export PATH=\"\$HOME/.local/bin:\$PATH\"" >> "$CLAUDE_ENV_FILE"
fi

if [[ "$remote" == true ]]; then
  export MISE_YES=1
  mise trust --yes >/dev/null
  if [[ -f mise.lock ]]; then
    mise install --locked >&2 || echo "warning: mise install --locked failed; some tools are missing" >&2
  else
    mise install >&2 || echo "warning: mise install failed; some tools are missing" >&2
  fi
fi

mise skills sync -q >&2 || echo "warning: mise skills sync failed; agent skills may be missing" >&2

if [[ "$remote" == true ]]; then
  if [[ -f .config/release.json ]] || grep -q 'agent-skills.git//tasks/release' mise.toml 2>/dev/null; then
    mise run release-setup >&2 || echo "warning: mise run release-setup failed; the pre-push hook is missing" >&2
  fi
  if mise tasks info setup >/dev/null 2>&1; then
    mise run setup >&2 || echo "warning: mise run setup failed; packages may be missing" >&2
  fi
fi

if [[ -n "${CLAUDE_ENV_FILE:-}" ]]; then
  [[ "$remote" == true ]] && echo 'export MISE_YES=1' >> "$CLAUDE_ENV_FILE"
  echo 'eval "$(mise hook-env -s bash)"' >> "$CLAUDE_ENV_FILE"
fi

if [[ "$remote" == true ]]; then
  echo "mise tools ready: $(mise ls --current --json 2>/dev/null | jq -r 'keys | join(", ")' 2>/dev/null)"
  echo "Run repo commands as mise tasks: mise tasks lists them. Browser logins (gcloud auth) do not work here."
fi
exit 0
