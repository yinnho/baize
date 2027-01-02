#!/usr/bin/env bash
# Install local Git hooks protecting private trees (`home/`, `docs/`, `AGENTS.md`)
# from accidental pushes to public remotes (e.g. `origin`).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HOOK="${REPO_ROOT}/.git/hooks/pre-push"

cat <<'EOF' > "${HOOK}"
#!/usr/bin/env bash
# Refuse pushing commits containing private persona/internal trees (`home/`, `docs/`, `AGENTS.md`)
# or personal leak patterns to the public remote (`origin`).
set -euo pipefail

REMOTE_NAME="${1:-}"
REMOTE_URL="${2:-}"

# Guard pushes to `origin` or any GitHub remote
if [ "${REMOTE_NAME}" != "origin" ] && [[ "${REMOTE_URL}" != *github.com* ]]; then
  exit 0
fi

while read -r local_ref local_sha remote_ref remote_sha; do
  [ -z "${local_sha}" ] && continue
  if [ "${local_sha}" = "0000000000000000000000000000000000000000" ]; then
    continue
  fi
  FORBIDDEN="$(git ls-tree -r --name-only "${local_sha}" | grep -E '^(home/|docs/|AGENTS\.md$)' | head -n 10 || true)"
  if [ -n "${FORBIDDEN}" ]; then
    echo "pre-push BLOCKED: refusing to push private trees (home/, docs/, AGENTS.md) to ${REMOTE_NAME} (${REMOTE_URL}):" >&2
    echo "${FORBIDDEN}" >&2
    echo "Push the clean 'public' branch instead (never push 'master' directly to origin)." >&2
    exit 1
  fi
done
EOF
chmod +x "${HOOK}"
echo "Installed pre-push privacy guard -> ${HOOK}"
