#!/usr/bin/env bash
# sync-duphub-releases.sh — Sync `baize` and `diting` release artifacts + `latest.json`
# manifests onto a static HTTPS release hub (e.g. `https://duphub.com/releases/`).
#
# Zero server hostnames or credentials are hardcoded in this script; pass `--ssh <host>`
# or `DUPHUB_SSH=<host>` at invocation time.
#
# Usage:
#   DUPHUB_SSH=<ssh-host> ./system/scripts/sync-duphub-releases.sh [options]
#
# Options:
#   --ssh <host>           SSH destination (or env DUPHUB_SSH)
#   --remote-dir <path>    Remote root dir (default: /data/www/openclone-hub/releases)
#   --base-url <url>       Public HTTPS base URL (default: https://duphub.com/releases)
#   --baize-tag <tag>      GitHub tag on yinnho/baize to mirror into baize/latest.json (e.g. v0.1.4)
#   --redfin-zip <path>    Optional Pixel 5 turnkey zip to mirror into baize/redfin-<ver>/
#   --diting-tag <tag>     GitHub tag on yinnho/diting for musl asset (e.g. v0.22.0)
#   --diting-gpu <tar.gz>  Optional local ARM64 Android GPU diting tar.gz (with .sha256 beside it)
#   --diting-label <str>   Version label for diting latest.json (default: derived from tag/filename)
#   -h, --help             Show this help
set -euo pipefail

if [ $# -eq 0 ] || [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

SSH_HOST="${DUPHUB_SSH:-}"
REMOTE_DIR="/data/www/openclone-hub/releases"
BASE_URL="https://duphub.com/releases"
BAIZE_TAG=""
REDFIN_ZIP=""
DITING_TAG=""
DITING_GPU=""
DITING_LABEL=""

while [ $# -gt 0 ]; do
  case "$1" in
    --ssh)          shift; SSH_HOST="${1:-}" ;;
    --remote-dir)   shift; REMOTE_DIR="${1:-}" ;;
    --base-url)     shift; BASE_URL="${1:-}" ;;
    --baize-tag)    shift; BAIZE_TAG="${1:-}" ;;
    --redfin-zip)   shift; REDFIN_ZIP="${1:-}" ;;
    --diting-tag)   shift; DITING_TAG="${1:-}" ;;
    --diting-gpu)   shift; DITING_GPU="${1:-}" ;;
    --diting-label) shift; DITING_LABEL="${1:-}" ;;
    *) echo "FATAL: unknown option '$1'" >&2; exit 2 ;;
  esac
  shift
done

[ -n "${SSH_HOST}" ] || { echo "FATAL: set --ssh <host> or DUPHUB_SSH=<host>" >&2; exit 2; }
BASE_URL="${BASE_URL%/}"
command -v python3 >/dev/null 2>&1 || { echo "FATAL: python3 required" >&2; exit 1; }
if command -v sha256sum >/dev/null 2>&1; then SHA_CMD="sha256sum"; else SHA_CMD="shasum -a 256"; fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/duphub-sync.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT
PUBLISHED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

emit_manifest() {
  local dir="$1" tag="$2" title="$3" url_prefix="$4" out_json="$5"
  python3 - "$dir" "$tag" "$title" "$url_prefix" "$PUBLISHED_AT" "$out_json" <<'PY'
import json, os, sys
d, tag, title, prefix, pub, out = sys.argv[1:7]
assets = []
for fn in sorted(os.listdir(d)):
    p = os.path.join(d, fn)
    if not os.path.isfile(p):
        continue
    assets.append({
        "name": fn,
        "size": os.path.getsize(p),
        "browser_download_url": f"{prefix}/{fn}",
    })
doc = {
    "tag_name": tag,
    "name": title,
    "published_at": pub,
    "assets": assets,
}
with open(out, "w", encoding="utf-8") as f:
    json.dump(doc, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY
}

upload_dir() {
  local local_dir="$1" remote_sub="$2"
  ssh -o BatchMode=yes "${SSH_HOST}" "mkdir -p '${REMOTE_DIR}/${remote_sub}'"
  rsync -av --progress "${local_dir}/" "${SSH_HOST}:${REMOTE_DIR}/${remote_sub}/"
}

upload_latest_json() {
  local local_json="$1" remote_proj="$2"
  scp -q "${local_json}" "${SSH_HOST}:${REMOTE_DIR}/${remote_proj}/latest.json.tmp"
  ssh -o BatchMode=yes "${SSH_HOST}" \
    "chmod 644 '${REMOTE_DIR}/${remote_proj}/latest.json.tmp' && mv '${REMOTE_DIR}/${remote_proj}/latest.json.tmp' '${REMOTE_DIR}/${remote_proj}/latest.json'"
}

# ---- 1. Mirror baize universal platform bundle -------------------------------
if [ -n "${BAIZE_TAG}" ]; then
  echo "==> Downloading yinnho/baize ${BAIZE_TAG} from GitHub Releases"
  BDIR="${WORK}/baize-${BAIZE_TAG}"
  mkdir -p "${BDIR}"
  for fn in baize-platform-aarch64.tar.gz baize-platform-aarch64.tar.gz.sha256 baize-hwcheck-aarch64 baize-hwcheck-aarch64.sha256; do
    echo "    fetching ${fn}"
    curl -fSL --retry 3 --connect-timeout 15 --max-time 180 \
      -o "${BDIR}/${fn}" \
      "https://github.com/yinnho/baize/releases/download/${BAIZE_TAG}/${fn}"
  done
  (cd "${BDIR}" && ${SHA_CMD} -c baize-platform-aarch64.tar.gz.sha256 && ${SHA_CMD} -c baize-hwcheck-aarch64.sha256)
  emit_manifest "${BDIR}" "${BAIZE_TAG}" \
    "baize ${BAIZE_TAG} — Universal ARM64 Platform Bundle" \
    "${BASE_URL}/baize/${BAIZE_TAG}" \
    "${WORK}/baize-latest.json"
  echo "==> Uploading baize/${BAIZE_TAG} -> ${SSH_HOST}:${REMOTE_DIR}/baize/${BAIZE_TAG}"
  upload_dir "${BDIR}" "baize/${BAIZE_TAG}"
  upload_latest_json "${WORK}/baize-latest.json" "baize"
  echo "==> Published ${BASE_URL}/baize/latest.json (${BAIZE_TAG})"
fi

# ---- 2. Optional Pixel 5 turnkey zip mirror ----------------------------------
if [ -n "${REDFIN_ZIP}" ]; then
  [ -f "${REDFIN_ZIP}" ] || { echo "FATAL: --redfin-zip not found: ${REDFIN_ZIP}" >&2; exit 1; }
  ZBASE="$(basename "${REDFIN_ZIP}")"
  ZVER="${ZBASE#baize-redfin-}"
  ZVER="${ZVER%.zip}"
  RDIR="${WORK}/redfin-v${ZVER}"
  mkdir -p "${RDIR}"
  cp "${REDFIN_ZIP}" "${RDIR}/${ZBASE}"
  if [ -f "${REDFIN_ZIP}.sha256" ]; then
    cp "${REDFIN_ZIP}.sha256" "${RDIR}/${ZBASE}.sha256"
  else
    (cd "${RDIR}" && ${SHA_CMD} "${ZBASE}" > "${ZBASE}.sha256")
  fi
  SUMS_FILE="${REDFIN_ZIP%.zip}.SHA256SUMS"
  [ -f "${SUMS_FILE}" ] && cp "${SUMS_FILE}" "${RDIR}/$(basename "${SUMS_FILE}")"
  (cd "${RDIR}" && ${SHA_CMD} -c "${ZBASE}.sha256")
  echo "==> Uploading baize/redfin-v${ZVER} -> ${SSH_HOST}:${REMOTE_DIR}/baize/redfin-v${ZVER}"
  upload_dir "${RDIR}" "baize/redfin-v${ZVER}"
  echo "==> Published ${BASE_URL}/baize/redfin-v${ZVER}/${ZBASE}"
fi

# ---- 3. Mirror diting (GPU + musl) -------------------------------------------
if [ -n "${DITING_TAG}" ] || [ -n "${DITING_GPU}" ]; then
  LABEL="${DITING_LABEL:-${DITING_TAG:-custom}}"
  DDIR="${WORK}/diting-${LABEL}"
  mkdir -p "${DDIR}"
  if [ -n "${DITING_TAG}" ]; then
    echo "==> Downloading yinnho/diting ${DITING_TAG} (aarch64-unknown-linux-musl)"
    DVER="${DITING_TAG#v}"
    for fn in "diting-${DVER}-aarch64-unknown-linux-musl.tar.gz" "diting-${DVER}-aarch64-unknown-linux-musl.tar.gz.sha256"; do
      echo "    fetching ${fn}"
      curl -fSL --retry 3 --connect-timeout 15 --max-time 180 \
        -o "${DDIR}/${fn}" \
        "https://github.com/yinnho/diting/releases/download/${DITING_TAG}/${fn}"
    done
    (cd "${DDIR}" && for sf in *.sha256; do [ -f "$sf" ] && ${SHA_CMD} -c "$sf"; done)
  fi
  if [ -n "${DITING_GPU}" ]; then
    [ -f "${DITING_GPU}" ] || { echo "FATAL: --diting-gpu not found: ${DITING_GPU}" >&2; exit 1; }
    GBASE="$(basename "${DITING_GPU}")"
    cp "${DITING_GPU}" "${DDIR}/${GBASE}"
    if [ -f "${DITING_GPU}.sha256" ]; then
      # Normalize sha256 file to bare filename so remote verification works cleanly
      awk -v f="${GBASE}" 'NR==1 {print $1 "  " f}' "${DITING_GPU}.sha256" > "${DDIR}/${GBASE}.sha256"
    else
      (cd "${DDIR}" && ${SHA_CMD} "${GBASE}" > "${GBASE}.sha256")
    fi
    (cd "${DDIR}" && ${SHA_CMD} -c "${GBASE}.sha256")
  fi
  emit_manifest "${DDIR}" "${LABEL}" \
    "diting ${LABEL} — ARM64 Engine (GPU + musl)" \
    "${BASE_URL}/diting/${LABEL}" \
    "${WORK}/diting-latest.json"
  echo "==> Uploading diting/${LABEL} -> ${SSH_HOST}:${REMOTE_DIR}/diting/${LABEL}"
  upload_dir "${DDIR}" "diting/${LABEL}"
  upload_latest_json "${WORK}/diting-latest.json" "diting"
  echo "==> Published ${BASE_URL}/diting/latest.json (${LABEL})"
fi
