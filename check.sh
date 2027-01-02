#!/bin/sh
# 主机绿门：正典体检 + 合成日心跳（stub 腿，不烧脑）
set -eu
ROOT=$(cd "$(dirname "$0")" && pwd)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/baize-check.XXXXXX"); trap 'rm -rf "$TMP"' EXIT
# 公开克隆自举：人格树不随公开历史走，缺则合成最小形状（真身留宿主本地；落 TMP 不污染工作区）
if [ -f "$ROOT/home/AGENTS.md" ]; then
  HOME_SRC="$ROOT/home"
else
  HOME_SRC="$TMP/seed-home"
  mkdir -p "$HOME_SRC/knowledge" "$HOME_SRC/traces" "$HOME_SRC/history"
  printf '# 白泽（合成）\n\n公开克隆的合成人格树——真身留在宿主本地。\n' > "$HOME_SRC/AGENTS.md"
  : > "$HOME_SRC/MEMORY.md"
fi
BAIZE_HOME="$HOME_SRC" "$ROOT/bin/baize-k" verify || { echo "check: 正典体检不过" >&2; exit 1; }

cp -R "$HOME_SRC" "$TMP/home"
printf '# 2077-01-01 合成材料\n\n主人钦定测试暗号「红磷」。有一事未知：合成缺口。\n' > "$TMP/home/traces/2077-01-01-test.md"
BAIZE_HOME="$TMP/home" "$ROOT/bin/baize-day" --stub "$TMP/home/traces/2077-01-01-test.md" >/dev/null
grep -q 'stub-beat' "$TMP/home/MEMORY.md" || { echo "check: 名册缺件" >&2; exit 1; }
[ "$(wc -l < "$TMP/home/history/versions.jsonl" | tr -d ' ')" -ge 1 ] || { echo "check: 版本账空" >&2; exit 1; }

# 夜巡门腿（2026-10-31）：host 上两把枪未装=黄，磁盘地板过 → 必须 rc 0
# 且收据落 traces（红路径的断言住 crates/netgate 的测试里，这里只验
# 腿本身不炸、材料照落）。
BAIZE_HOME="$TMP/home" "$ROOT/bin/baize-gate" >/dev/null 2>&1 \
  || { echo "check: 夜巡门腿炸了" >&2; exit 1; }
test -s "$TMP/home/traces/$(date +%F)-gates.md" \
  || { echo "check: 夜巡门收据缺" >&2; exit 1; }

BAIZE_HOME="$TMP/home" "$ROOT/bin/baize-k" verify || { echo "check: 合成正典体检不过" >&2; exit 1; }
echo "check: ok（正典体检 + 合成心跳全过）"
