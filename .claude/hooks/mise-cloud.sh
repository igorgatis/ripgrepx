#!/usr/bin/env bash
# SessionStart hook: in Claude Code cloud sessions, installs this repo's mise tools and makes every later
# Bash command run `mise hook-env`, as `mise activate` does before each prompt (https://mise.jdx.dev/agents.html).
# Does nothing on a local machine. Copied verbatim into each repo as .claude/hooks/mise-cloud.sh;
# the master copy lives in flipflopworks/metarepo cloud/mise-cloud.sh.
set -uo pipefail

[[ "${CLAUDE_CODE_REMOTE:-}" == "true" ]] || exit 0
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0

if ! command -v mise >/dev/null 2>&1; then
  echo "mise is missing: the cloud environment's setup script (metarepo cloud/setup.sh) did not run" >&2
  exit 2
fi

export MISE_YES=1
mise trust --yes >/dev/null
if [[ -f mise.lock ]]; then
  mise install --locked >&2 || { echo "mise install --locked failed" >&2; exit 2; }
else
  mise install >&2 || { echo "mise install failed" >&2; exit 2; }
fi

if [[ -n "${CLAUDE_ENV_FILE:-}" ]]; then
  echo 'export MISE_YES=1' >> "$CLAUDE_ENV_FILE"
  echo 'eval "$(mise hook-env -s bash)"' >> "$CLAUDE_ENV_FILE"
fi

echo "mise tools ready: $(mise ls --current --json 2>/dev/null | jq -r 'keys | join(", ")' 2>/dev/null)"
echo "Run repo commands as mise tasks: mise tasks lists them. Browser logins (gcloud auth) do not work here."
exit 0
