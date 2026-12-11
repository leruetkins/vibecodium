#!/usr/bin/env bash
# Builds the Rust core for arm64-v8a, the ABI the APK ships, and copies the
# shared library into app/src/main/jniLibs.
set -euo pipefail
cd "$(dirname "$0")/../core"

NDK_VERSION="28.2.13676358"
NDK="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/$NDK_VERSION}}"
case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) NDK_HOST="windows-x86_64"; EXE=".exe"; CMD=".cmd" ;;
    Darwin*) NDK_HOST="darwin-x86_64"; EXE=""; CMD="" ;;
    *) NDK_HOST="linux-x86_64"; EXE=""; CMD="" ;;
esac
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$NDK_HOST/bin"
if [ ! -d "$TOOLCHAIN" ]; then
    echo "NDK toolchain not found: $TOOLCHAIN" >&2
    exit 1
fi

# cc-rs needs a C compiler for ring (rustls); the ignored
# core/.cargo/config.toml only supplies the linker.
export CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android26-clang$CMD"
export AR_aarch64_linux_android="$TOOLCHAIN/llvm-ar$EXE"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"

cargo build --release --target aarch64-linux-android

mkdir -p ../app/src/main/jniLibs/arm64-v8a
cp target/aarch64-linux-android/release/libvibecodium_core.so ../app/src/main/jniLibs/arm64-v8a/

echo "core libs copied to app/src/main/jniLibs"
