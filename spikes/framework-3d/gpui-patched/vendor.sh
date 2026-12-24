#!/usr/bin/env bash
# Recreates vendor/ from the crates in the cargo registry and gpui-surface.patch.
set -euo pipefail
cd "$(dirname "$0")"
registry=$(echo "${CARGO_HOME:-$HOME/.cargo}"/registry/src/index.crates.io-*)
rm -rf vendor && mkdir vendor
for c in gpui gpui_renderer_wgpu gpui_platform_linux; do cp -r "$registry/$c-0.3.0" "vendor/$c"; done
chmod -R u+w vendor
patch -p1 -d vendor < gpui-surface.patch
