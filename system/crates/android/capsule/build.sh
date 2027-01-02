#!/usr/bin/env bash
# Build unified <30KB Kotlin `baize-capsule.apk` (com.baize.capsule: BaizeHome + BaizeNotifListener + BaizeIME)
# using Android SDK (aapt2 + javac[R.java] + kotlinc + R8 tree-shaking + zipalign + apksigner).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
OUT_APK="${SCRIPT_DIR}/../assets/baize-capsule.apk"

SDK_ROOT="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Library/Android/sdk}}"
ANDROID_JAR="${ANDROID_JAR:-$(ls -1 "${SDK_ROOT}/platforms"/android-34/android.jar 2>/dev/null || ls -1 "${SDK_ROOT}/platforms"/android-3*/android.jar 2>/dev/null | sort -V | tail -n 1)}"
BUILD_TOOLS="${BUILD_TOOLS:-$(ls -1d "${SDK_ROOT}/build-tools"/3* 2>/dev/null | sort -V | tail -n 1)}"
KOTLINC="${KOTLINC:-$(command -v kotlinc || ls -1 "$HOME/.local/kotlinc/bin/kotlinc" /opt/homebrew/bin/kotlinc 2>/dev/null | head -n 1 || true)}"

[ -f "${ANDROID_JAR}" ] || { echo "FATAL: android.jar not found under ${SDK_ROOT}" >&2; exit 1; }
[ -d "${BUILD_TOOLS}" ] || { echo "FATAL: build-tools not found under ${SDK_ROOT}" >&2; exit 1; }
[ -n "${KOTLINC}" ] || { echo "FATAL: kotlinc not found (install via 'brew install kotlin')" >&2; exit 1; }

KOTLIN_HOME="$(cd "$(dirname "$(readlink -f "${KOTLINC}" 2>/dev/null || echo "${KOTLINC}")")/.." && pwd)"
KOTLIN_STDLIB="${KOTLIN_STDLIB:-${KOTLIN_HOME}/libexec/lib/kotlin-stdlib.jar}"
[ -f "${KOTLIN_STDLIB}" ] || KOTLIN_STDLIB="${KOTLIN_HOME}/lib/kotlin-stdlib.jar"
[ -f "${KOTLIN_STDLIB}" ] || { echo "FATAL: kotlin-stdlib.jar not found under ${KOTLIN_HOME}" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT

mkdir -p "${WORK}/gen" "${WORK}/classes" "${WORK}/dex"

# 1. Compile resources & link base APK + R.java
"${BUILD_TOOLS}/aapt2" compile --dir "${SCRIPT_DIR}/res" -o "${WORK}/res.zip"
"${BUILD_TOOLS}/aapt2" link \
  -I "${ANDROID_JAR}" \
  --manifest "${SCRIPT_DIR}/AndroidManifest.xml" \
  --java "${WORK}/gen" \
  --min-sdk-version 29 \
  --target-sdk-version 33 \
  -o "${WORK}/base.apk" \
  "${WORK}/res.zip"

# 2. Compile generated R.java and Kotlin sources targeting JVM 11
R_SRCS="$(find "${WORK}/gen" -name '*.java')"
if [ -n "${R_SRCS}" ]; then
  javac --release 11 -cp "${ANDROID_JAR}" -d "${WORK}/classes" ${R_SRCS}
fi
KT_SRCS="$(find "${SCRIPT_DIR}/src" -name '*.kt')"
"${KOTLINC}" \
  -jvm-target 11 \
  -no-reflect \
  -cp "${ANDROID_JAR}:${WORK}/classes" \
  -d "${WORK}/capsule.jar" \
  ${KT_SRCS}
(cd "${WORK}/classes" && jar uf "${WORK}/capsule.jar" .)

# 3. Tree-shake unused kotlin-stdlib & compile to DEX via Android SDK R8 (keeps APK ~20-25 KB!)
java -cp "${BUILD_TOOLS}/lib/d8.jar" com.android.tools.r8.R8 \
  --release \
  --min-api 29 \
  --lib "${ANDROID_JAR}" \
  --pg-conf "${SCRIPT_DIR}/proguard-rules.pro" \
  --output "${WORK}/dex" \
  "${WORK}/capsule.jar" \
  "${KOTLIN_STDLIB}"

# 4. Pack classes.dex into APK, zipalign, and sign with persistent local dev keystore (v1+v2+v3)
cp "${WORK}/base.apk" "${WORK}/unsigned.apk"
(cd "${WORK}/dex" && zip -q -j "${WORK}/unsigned.apk" classes.dex)
"${BUILD_TOOLS}/zipalign" -f 4 "${WORK}/unsigned.apk" "${WORK}/aligned.apk"

KEYSTORE="${CAPSULE_KEYSTORE:-$HOME/.android/baize-capsule.keystore}"
mkdir -p "$(dirname "${KEYSTORE}")"
if [ ! -f "${KEYSTORE}" ]; then
  keytool -genkeypair -noprompt \
    -keystore "${KEYSTORE}" \
    -storepass baizecapsule \
    -keypass baizecapsule \
    -alias baize \
    -keyalg RSA -keysize 2048 \
    -validity 10000 \
    -dname "CN=Baize Capsule, O=Baize OS, C=CN" >/dev/null 2>&1
fi

"${BUILD_TOOLS}/apksigner" sign \
  --ks "${KEYSTORE}" \
  --ks-key-alias baize \
  --ks-pass pass:baizecapsule \
  --key-pass pass:baizecapsule \
  --v1-signing-enabled true \
  --v2-signing-enabled true \
  --v3-signing-enabled true \
  --v4-signing-enabled false \
  --out "${OUT_APK}" \
  "${WORK}/aligned.apk"

"${BUILD_TOOLS}/apksigner" verify --verbose "${OUT_APK}" >/dev/null
ls -lh "${OUT_APK}"
