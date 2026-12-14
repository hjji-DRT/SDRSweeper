#!/bin/zsh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ANDROID_DIR="$ROOT/android"
BUILD_DIR="$ANDROID_DIR/build"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
BUILD_TOOLS="${ANDROID_BUILD_TOOLS:-$SDK/build-tools/35.0.1}"
ANDROID_JAR="${ANDROID_JAR:-$SDK/platforms/android-35/android.jar}"
JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}"
export JAVA_HOME
export PATH="$JAVA_HOME/bin:$PATH"

rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR/res_flat" "$BUILD_DIR/classes" "$BUILD_DIR/dex" "$BUILD_DIR/gen" "$BUILD_DIR/apk_stage/lib/arm64-v8a" "$ROOT/dist/Android"

# 1. Compile and link Android resources
"$BUILD_TOOLS/aapt2" compile --dir "$ANDROID_DIR/res" -o "$BUILD_DIR/res_flat/resources.zip"
"$BUILD_TOOLS/aapt2" link \
  -o "$BUILD_DIR/base.apk" \
  -I "$ANDROID_JAR" \
  --manifest "$ANDROID_DIR/AndroidManifest.xml" \
  --java "$BUILD_DIR/gen" \
  "$BUILD_DIR/res_flat/resources.zip"

# 2. Compile MainActivity.java
"$JAVA_HOME/bin/javac" \
  --release 11 \
  -classpath "$ANDROID_JAR" \
  -d "$BUILD_DIR/classes" \
  "$ANDROID_DIR/src/com/sdrsweeper/app/MainActivity.java"

# 3. Convert .class to classes.dex
"$BUILD_TOOLS/d8" \
  --min-api 29 \
  --lib "$ANDROID_JAR" \
  --output "$BUILD_DIR/dex" \
  "$BUILD_DIR/classes/com/sdrsweeper/app/"*.class

# 4. Pack classes.dex and uncompressed arm64-v8a libsdr_sweeper.so into APK
cp "$BUILD_DIR/base.apk" "$BUILD_DIR/unaligned.apk"
cp "$BUILD_DIR/dex/classes.dex" "$BUILD_DIR/apk_stage/classes.dex"
cp "$ROOT/target/aarch64-linux-android/release/libsdr_sweeper.so" "$BUILD_DIR/apk_stage/lib/arm64-v8a/libsdr_sweeper.so"

(cd "$BUILD_DIR/apk_stage" && /usr/bin/zip -q -u "$BUILD_DIR/unaligned.apk" classes.dex && /usr/bin/zip -q -0 -u "$BUILD_DIR/unaligned.apk" lib/arm64-v8a/libsdr_sweeper.so)

# 5. Page-align APK for Android 11+ / 15 compatibility
"$BUILD_TOOLS/zipalign" -p -f 4 "$BUILD_DIR/unaligned.apk" "$BUILD_DIR/aligned.apk"

# 6. Create signing keystore if missing and sign APK (v1 + v2 + v3)
KEYSTORE="$ANDROID_DIR/debug.keystore"
if [ ! -f "$KEYSTORE" ]; then
  "$JAVA_HOME/bin/keytool" -genkeypair \
    -keystore "$KEYSTORE" \
    -storepass android \
    -keypass android \
    -alias sdrsweeper \
    -keyalg RSA \
    -keysize 2048 \
    -validity 10000 \
    -dname "CN=SDRSweeper, O=SDRSweeper, C=KR"
fi

OUT_APK="$ROOT/dist/Android/SDRSweeper.apk"
"$BUILD_TOOLS/apksigner" sign \
  --ks "$KEYSTORE" \
  --ks-pass pass:android \
  --key-pass pass:android \
  --ks-key-alias sdrsweeper \
  --out "$OUT_APK" \
  "$BUILD_DIR/aligned.apk"

"$BUILD_TOOLS/apksigner" verify --verbose "$OUT_APK"
ls -lh "$OUT_APK"
