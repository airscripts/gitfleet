#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
    echo "usage: $0 <target>" >&2
    exit 2
fi

target="$1"
scripts="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT

# PyPI accepts new files for a published version, so the wheels are pinned by hash.
cat > "$workdir/zig.txt" <<'WHEELS'
cargo-zigbuild==0.25.0 \
  --hash=sha256:5237d7b8fe9c378762ad2d5bbcbaae02d51208f83fdd97f6373a32d0b69d22c6 \
  --hash=sha256:51859b4fb26d40331e7ce2365a843309327dc48aa33c9e2a8642da619af2f867
ziglang==0.17.1 \
  --hash=sha256:ea6cc5d87b033cf0aedfbc8f9549a908cae6c50ac31f1698188fa48a74524b54 \
  --hash=sha256:b7c5f02fccd40f89b999ee16a1f5ddced56e6182370f8affe494bcf8a28cf07e
WHEELS

python3 -m venv "$workdir/zig"

"$workdir/zig/bin/pip" install --quiet --only-binary :all: --require-hashes \
    -r "$workdir/zig.txt"

export PATH="$workdir/zig/bin:$PATH"

# Zig links against the glibc that it is told, whatever the runner has, so the programs also run on
# Debian 10, Ubuntu 20.04, RHEL 8, and newer.
cargo zigbuild --release --locked --target "$target.2.28"

bash "$scripts/check-glibc.sh" 2.28 \
    "target/$target/release/gitfleet" "target/$target/release/gf"
