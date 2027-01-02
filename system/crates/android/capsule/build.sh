#!/usr/bin/env bash
# Build unified <30KB `baize-capsule.apk` (com.baize.capsule: BaizeHome + BaizeNotifListener + BaizeIME)
# using the standard Android SDK (aapt2 + javac + d8 + zipalign + apksigner).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
OUT_APK="${SCRIPT_DIR}/../assets/baize-capsule.apk"

SDK_ROOT="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Library/Android/sdk}}"
ANDROID_JAR="${ANDROID_JAR:-$(ls -1 "${SDK_ROOT}/platforms"/android-3*/android.jar 2>/dev/null | sort -V | tail -n 1)}"
BUILD_TOOLS="${BUILD_TOOLS:-$(ls -1d "${SDK_ROOT}/build-tools"/3* 2>/dev/null | sort -V | tail -n 1)}"

[ -f "${ANDROID_JAR}" ] || { echo "FATAL: android.jar not found under ${SDK_ROOT}" >&2; exit 1; }
[ -d "${BUILD_TOOLS}" ] || { echo "FATAL: build-tools not found under ${SDK_ROOT}" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT

mkdir -p "${WORK}/res_compiled" "${WORK}/gen" "${WORK}/classes" "${WORK}/dex"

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

# 2. Compile Java sources against android.jar + generated R.java
JAVA_SRCS="$(find "${SCRIPT_DIR}/src" "${WORK}/gen" -name '*.java')"
javac --release 11 \
  -cp "${ANDROID_JAR}" \
  -d "${WORK}/classes" \
  ${JAVA_SRCS}

# 3. Convert .class -> classes.dex via d8
CLASS_FILES="$(find "${WORK}/classes" -name '*.class')"
"${BUILD_TOOLS}/d8" \
  --min-api 29 \
  --lib "${ANDROID_JAR}" \
  --output "${WORK}/dex" \
  ${CLASS_FILES}

# 4. Pack classes.dex into APK, zipalign, and sign with v2/v3 APK signature
cp "${WORK}/base.apk" "${WORK}/unsigned.apk"
(cd "${WORK}/dex" && zip -q -j "${WORK}/unsigned.apk" classes.dex)
"${BUILD_TOOLS}/zipalign" -f 4 "${WORK}/unsigned.apk" "${WORK}/aligned.apk"

KEYSTORE="${WORK}/baize-capsule.jks"
keytool -genkeypair -noprompt \
  -keystore "${KEYSTORE}" \
  -storepass baizecapsule \
  -keypass baizecapsule \
  -alias baize \
  -keyalg RSA -keysize 2048 \
  -validity 10000 \
  -dname "CN=Baize Capsule, O=Baize OS, C=CN" >/dev/null 2>&1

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
