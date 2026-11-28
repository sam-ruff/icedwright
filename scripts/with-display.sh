#!/usr/bin/env bash
# Runs a command under a headless display server, for tests marked #[ignore = "display: ..."]:
#
#   scripts/with-display.sh wayland cargo nextest run --profile display --run-ignored only
#   scripts/with-display.sh x11 cargo nextest run --profile display --run-ignored only
#
# Wayland uses weston's headless backend with the pixman renderer on a private socket; X11
# uses xvfb-run, which picks a free display number. Neither needs a GPU. Both run the command
# with a private XDG_RUNTIME_DIR when the caller has none.
set -euo pipefail

usage() {
  echo "usage: with-display.sh wayland|x11 <command>..." >&2
  exit 1
}

[ "$#" -ge 2 ] || usage
server="$1"
shift

case "$server" in
  wayland)
    runtime="$(mktemp -d)"
    chmod 700 "$runtime"
    socket="icedwright-${GITHUB_RUN_ID:-$$}"
    log="$runtime/weston.log"
    XDG_RUNTIME_DIR="$runtime" weston --backend=headless --renderer=pixman --socket="$socket" --idle-time=0 >"$log" 2>&1 &
    weston_pid=$!
    trap 'kill "$weston_pid" 2>/dev/null || true; wait "$weston_pid" 2>/dev/null || true; rm -rf "$runtime"' EXIT
    # Waits for weston's socket, failing at once if weston exits and after 30 seconds otherwise.
    deadline=$((SECONDS + 30))
    until [ -S "$runtime/$socket" ]; do
      if ! kill -0 "$weston_pid" 2>/dev/null || [ "$SECONDS" -ge "$deadline" ]; then
        echo "weston did not open its socket within 30 seconds; its log follows" >&2
        cat "$log" >&2
        exit 1
      fi
      sleep 0.1
    done
    export XDG_RUNTIME_DIR="$runtime"
    export WAYLAND_DISPLAY="$socket"
    unset DISPLAY
    "$@"
    ;;
  x11)
    unset WAYLAND_DISPLAY
    # The remote endpoint's default socket lives in the runtime directory, which a CI runner
    # without a login session lacks.
    if [ -z "${XDG_RUNTIME_DIR:-}" ]; then
      runtime="$(mktemp -d)"
      chmod 700 "$runtime"
      trap 'rm -rf "$runtime"' EXIT
      export XDG_RUNTIME_DIR="$runtime"
    fi
    xvfb-run -a "$@"
    ;;
  *)
    usage
    ;;
esac
