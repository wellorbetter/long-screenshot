#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
CRATE_DIR="$ROOT_DIR/stitch-core"
JNILIBS_DIR="$ROOT_DIR/app/src/main/jniLibs"

# Locate Android NDK
if [ -n "${ANDROID_NDK_HOME:-}" ]; then
  NDK_DIR="$ANDROID_NDK_HOME"
elif [ -n "${ANDROID_HOME:-}" ] && [ -d "$ANDROID_HOME/ndk" ]; then
  NDK_DIR="$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -n 1)"
elif [ -d "$HOME/Library/Android/sdk/ndk" ]; then
  NDK_DIR="$(ls -d "$HOME/Library/Android/sdk/ndk"/* | sort -V | tail -n 1)"
else
  echo "Error: Android NDK not found. Set ANDROID_NDK_HOME or ANDROID_HOME." >&2
  exit 1
fi

HOST_OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
case "$HOST_OS" in
  darwin) PREBUILT_TAG="darwin-x86_64" ;;
  linux)  PREBUILT_TAG="linux-x86_64" ;;
  *) echo "Unsupported host OS: $HOST_OS" >&2; exit 1 ;;
esac

TOOLCHAIN_BIN="$NDK_DIR/toolchains/llvm/prebuilt/$PREBUILT_TAG/bin"
if [ ! -d "$TOOLCHAIN_BIN" ]; then
  echo "Error: NDK toolchain bin not found at $TOOLCHAIN_BIN" >&2
  exit 1
fi

echo "Using NDK: $NDK_DIR"
API_LEVEL=26

build_target() {
  local rust_target="$1"
  local abi="$2"
  local clang_prefix="$3"
  local linker="$TOOLCHAIN_BIN/${clang_prefix}${API_LEVEL}-clang"
  local target_upper
  target_upper="$(echo "$rust_target" | tr '[:lower:]-' '[:upper:]_')"

  echo "==> Building $rust_target ($abi)..."
  env \
    "CARGO_TARGET_${target_upper}_LINKER=$linker" \
    "AR_${rust_target//-/_}=$TOOLCHAIN_BIN/llvm-ar" \
    "CC_${rust_target//-/_}=$linker" \
    cargo build --manifest-path "$CRATE_DIR/Cargo.toml" \
      --release --features android --target "$rust_target"

  mkdir -p "$JNILIBS_DIR/$abi"
  cp "$CRATE_DIR/target/$rust_target/release/libstitch_core.so" "$JNILIBS_DIR/$abi/libstitch_core.so"
}

TARGETS="${1:-all}"
if [ "$TARGETS" = "arm64" ]; then
  build_target "aarch64-linux-android" "arm64-v8a" "aarch64-linux-android"
else
  build_target "aarch64-linux-android" "arm64-v8a" "aarch64-linux-android"
  build_target "armv7-linux-androideabi" "armeabi-v7a" "armv7a-linux-androideabi"
  build_target "x86_64-linux-android" "x86_64" "x86_64-linux-android"
fi

echo "Done! JNI libraries copied to $JNILIBS_DIR"
ls -lh "$JNILIBS_DIR"/*/libstitch_core.so
