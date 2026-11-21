#!/usr/bin/env bash
# Compila el APK de Tinta para Android (solo ARM64, firmado con ~/.tinta-android).
# Requiere JDK 17, el SDK y el NDK de Android y Node. Deja el APK en mobile/apk/.
set -euo pipefail
cd "$(dirname "$0")"
export JAVA_HOME="${JAVA_HOME:-C:/Program Files/Microsoft/jdk-17.0.21.102-hotspot}"
export ANDROID_HOME="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
export NDK_HOME="${NDK_HOME:-$ANDROID_HOME/ndk/29.0.14206865}"
# Binario pequeño: sin símbolos, LTO y optimizado para tamaño (solo para el APK).
export CARGO_PROFILE_RELEASE_STRIP=true
export CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s

# El frontend se incrusta en el binario: primero se compila.
(cd ../web && npm run build)

# Tauri compila la biblioteca de Rust y luego enlaza el .so con un enlace simbólico, que Windows
# solo permite en «Modo de programador». Si falla ese paso, se copia el .so y se empaqueta con Gradle.
lib=../target/aarch64-linux-android/release/libtinta_mobile.so
rm -f "$lib"
if ! npx --yes @tauri-apps/cli@2 android build --apk --target aarch64 "$@"; then
  [ -f "$lib" ] || { echo "La biblioteca de Rust no se compiló" >&2; exit 1; }
  mkdir -p gen/android/app/src/main/jniLibs/arm64-v8a
  rm -f gen/android/app/src/main/jniLibs/arm64-v8a/libtinta_mobile.so
  cp "$lib" gen/android/app/src/main/jniLibs/arm64-v8a/
  (cd gen/android && ./gradlew.bat assembleArm64Release -x rustBuildArm64Release \
    -PabiList=arm64-v8a -ParchList=arm64 -PtargetList=aarch64)
fi
version=$(grep -m1 '"version"' tauri.conf.json | sed 's/.*: "\(.*\)".*/\1/')
mkdir -p apk
cp gen/android/app/build/outputs/apk/arm64/release/app-arm64-release.apk "apk/Tinta_${version}_android-arm64.apk"
ls -la apk
