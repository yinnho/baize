#!/usr/bin/env bash
# Pack a baize.app.v1 directory via `bin/baize-app pack` and publish it to the
# static DupHub App Market (`https://duphub.com/releases/apps/`).
#
# Zero hardcoded SSH hosts or secrets — configure via environment variables:
#   DUPHUB_SSH        SSH target (e.g. "my-mirror" or "ubuntu@host")  [REQUIRED]
#   DUPHUB_REMOTE_DIR Remote apps root (default: /data/www/openclone-hub/releases/apps)
#   DUPHUB_BASE_URL   Public HTTPS base URL (default: https://duphub.com/releases/apps)
#
# Usage:
#   DUPHUB_SSH=my-host ./system/scripts/publish-duphub-app.sh apps/waimai --tags "外卖,生活,Rust"
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
BAIZE_APP="${REPO_ROOT}/bin/baize-app"

DUPHUB_SSH="${DUPHUB_SSH:-}"
DUPHUB_REMOTE_DIR="${DUPHUB_REMOTE_DIR:-/data/www/openclone-hub/releases/apps}"
DUPHUB_BASE_URL="${DUPHUB_BASE_URL:-https://duphub.com/releases/apps}"

[ -n "${DUPHUB_SSH}" ] || { echo "ERROR: DUPHUB_SSH is required (e.g. DUPHUB_SSH=host $0 <app-dir>)" >&2; exit 2; }
[ $# -ge 1 ] || { echo "Usage: DUPHUB_SSH=<host> $0 <app-dir> [--tags a,b,c] [--category name]" >&2; exit 2; }

APP_DIR="$1"
shift
TAGS_CSV=""
CATEGORY=""
while [ $# -gt 0 ]; do
  case "$1" in
    --tags) shift; TAGS_CSV="${1:-}" ;;
    --category) shift; CATEGORY="${1:-}" ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
  shift
done

[ -d "${APP_DIR}" ] || { echo "ERROR: app dir not found: ${APP_DIR}" >&2; exit 1; }
[ -f "${APP_DIR}/app.json" ] || { echo "ERROR: missing ${APP_DIR}/app.json" >&2; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/duphub-app-pub.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT

META_JSON="$(python3 -c '
import json, sys
m = json.load(open(sys.argv[1]))
print(m.get("id",""))
print(m.get("name",""))
print(m.get("version","0.1.0"))
print(m.get("kind","web"))
print(m.get("author","baize"))
print(m.get("description",""))
print(m.get("icon", m.get("id","")))
' "${APP_DIR}/app.json")"

APP_ID="$(printf '%s\n' "${META_JSON}" | sed -n '1p')"
APP_NAME="$(printf '%s\n' "${META_JSON}" | sed -n '2p')"
APP_VER="$(printf '%s\n' "${META_JSON}" | sed -n '3p')"
APP_KIND="$(printf '%s\n' "${META_JSON}" | sed -n '4p')"
APP_AUTHOR="$(printf '%s\n' "${META_JSON}" | sed -n '5p')"
APP_DESC="$(printf '%s\n' "${META_JSON}" | sed -n '6p')"
APP_ICON="$(printf '%s\n' "${META_JSON}" | sed -n '7p')"

BUNDLE_NAME="${APP_ID}-${APP_VER}.baizeapp.tar.gz"
BUNDLE_PATH="${WORK}/${BUNDLE_NAME}"

# Stage only distributable baize.app.v1 files (exclude Rust source/target dirs like backend/)
STAGE_APP="${WORK}/stage-${APP_ID}"
mkdir -p "${STAGE_APP}"
cp "${APP_DIR}/app.json" "${STAGE_APP}/"
[ -f "${APP_DIR}/index.html" ] && cp "${APP_DIR}/index.html" "${STAGE_APP}/"
[ -d "${APP_DIR}/assets" ] && cp -R "${APP_DIR}/assets" "${STAGE_APP}/"
[ -d "${APP_DIR}/bin" ] && cp -R "${APP_DIR}/bin" "${STAGE_APP}/"

echo "==> Packing ${APP_ID} v${APP_VER} (${APP_KIND}) via baize-app pack"
"${BAIZE_APP}" pack "${STAGE_APP}" "${BUNDLE_PATH}"
SHA256="$(awk '{print tolower($1)}' "${BUNDLE_PATH}.sha256")"
SIZE_BYTES="$(wc -c < "${BUNDLE_PATH}" | tr -d ' ')"

echo "==> Uploading ${BUNDLE_NAME} (${SIZE_BYTES} bytes, sha256=${SHA256:0:12}...) to ${DUPHUB_SSH}"
ssh "${DUPHUB_SSH}" "mkdir -p '${DUPHUB_REMOTE_DIR}/${APP_ID}'"
scp -q "${BUNDLE_PATH}" "${BUNDLE_PATH}.sha256" "${DUPHUB_SSH}:${DUPHUB_REMOTE_DIR}/${APP_ID}/"

echo "==> Updating remote index.json atomically"
ssh "${DUPHUB_SSH}" "cat '${DUPHUB_REMOTE_DIR}/index.json' 2>/dev/null || echo '{\"schema\":\"baize.store.v1\",\"apps\":[]}'" > "${WORK}/index_old.json"

python3 - "${WORK}/index_old.json" "${WORK}/index_new.json" \
  "${APP_ID}" "${APP_NAME}" "${APP_VER}" "${APP_KIND}" "${APP_AUTHOR}" "${APP_DESC}" "${APP_ICON}" \
  "${DUPHUB_BASE_URL}/${APP_ID}/${BUNDLE_NAME}" "${SHA256}" "${SIZE_BYTES}" "${TAGS_CSV}" "${CATEGORY}" <<'PY'
import json, sys, time

old_p, new_p = sys.argv[1], sys.argv[2]
app_id, name, ver, kind, author, desc, icon, url, sha, sz, tags_csv, cat = sys.argv[3:15]
try:
    doc = json.load(open(old_p))
except Exception:
    doc = {"schema": "baize.store.v1", "apps": []}
if not isinstance(doc, dict):
    doc = {"schema": "baize.store.v1", "apps": []}

apps = [a for a in doc.get("apps", []) if isinstance(a, dict) and a.get("id") != app_id]
tags = [t.strip() for t in tags_csv.split(",") if t.strip()]
entry = {
    "id": app_id,
    "name": name or app_id,
    "version": ver or "0.1.0",
    "kind": kind or "web",
    "author": author or "baize",
    "description": desc,
    "icon": icon or app_id,
    "category": cat or ("生活服务" if app_id == "waimai" else "效率工具"),
    "tags": tags,
    "url": url,
    "sha256": sha,
    "size_bytes": int(sz),
    "updated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
}
apps.insert(0, entry)
doc["schema"] = "baize.store.v1"
doc["name"] = "DupHub 白泽应用市场"
doc["updated_at"] = entry["updated_at"]
doc["apps"] = apps

with open(new_p, "w", encoding="utf-8") as f:
    json.dump(doc, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY

scp -q "${WORK}/index_new.json" "${DUPHUB_SSH}:${DUPHUB_REMOTE_DIR}/index.json.tmp"
ssh "${DUPHUB_SSH}" "chmod 644 '${DUPHUB_REMOTE_DIR}/index.json.tmp' '${DUPHUB_REMOTE_DIR}/${APP_ID}/${BUNDLE_NAME}' '${DUPHUB_REMOTE_DIR}/${APP_ID}/${BUNDLE_NAME}.sha256' && mv -f '${DUPHUB_REMOTE_DIR}/index.json.tmp' '${DUPHUB_REMOTE_DIR}/index.json'"

echo "==> Verifying live HTTPS download (direct --noproxy)"
curl --noproxy '*' -fsSL "${DUPHUB_BASE_URL}/index.json" | grep -q "\"${APP_ID}\""
echo "OK: published ${APP_ID} v${APP_VER} -> ${DUPHUB_BASE_URL}/${APP_ID}/${BUNDLE_NAME}"
