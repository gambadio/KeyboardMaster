#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
if [[ "$(uname -s)" == Linux ]]; then
  if command -v xvfb-run >/dev/null; then
    # Synthetic events must never be sent to the developer's own display.
    env -u WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 xvfb-run -a cargo test --locked \
      remap::x11::tests::isolated_x11 -- --ignored --test-threads=1
  else
    echo "Skipped the X11 integration test. Install Xvfb and xauth to enable it." >&2
  fi
fi
