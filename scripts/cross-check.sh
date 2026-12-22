#!/bin/bash
# Lints Medley, its tests included, for every system it is made for, from Linux: Windows through
# MinGW-w64, ARM Linux through GCC's cross compiler, and macOS on Apple silicon and on Intel through
# Zig as the C compiler of the crates that build C (ring). It compiles, it does not link or run:
# the GitHub build (.github/workflows/build.yml) builds and tests on each system.
#
# Needs the Rust targets (rustup target add x86_64-pc-windows-gnu aarch64-unknown-linux-gnu
# x86_64-apple-darwin aarch64-apple-darwin), the packages gcc-mingw-w64-x86-64 and
# gcc-aarch64-linux-gnu, and Zig, found as $ZIG or as zig on the PATH.
set -u
cd "$(dirname "$0")/.." || exit 1
zig="${ZIG:-$(command -v zig || true)}"
wrappers="$(mktemp -d)"
trap 'rm -rf "$wrappers"' EXIT
# cc-rs names Apple silicon arm64 in its own --target, which Zig does not know: the wrapper drops
# it and gives Zig's own target.
for arch in x86_64 aarch64; do
  cat > "$wrappers/cc-$arch-macos" <<WRAPPER
#!/bin/bash
args=()
for arg in "\$@"; do
  case "\$arg" in --target=*) ;; *) args+=("\$arg") ;; esac
done
exec "$zig" cc -target $arch-macos "\${args[@]}"
WRAPPER
  chmod +x "$wrappers/cc-$arch-macos"
done
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
export CC_x86_64_apple_darwin="$wrappers/cc-x86_64-macos"
export CC_aarch64_apple_darwin="$wrappers/cc-aarch64-macos"
status=0
for target in x86_64-pc-windows-gnu aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-apple-darwin; do
  case "$target" in
    *apple*) [ -n "$zig" ] || { echo "== $target: skipped, no Zig"; status=1; continue; } ;;
  esac
  echo "== $target"
  if ! cargo clippy -q --locked --target "$target" --all-targets -- -D warnings; then
    echo "FAIL $target"
    status=1
  fi
done
exit $status
