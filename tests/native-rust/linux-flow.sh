#!/usr/bin/env bash
# Run the acceptance-only Linux binary on an authenticated, private display.
# Usage: linux-flow.sh RELEASE_DIRECTORY STEPS_JSON [SCRIPTED_SCENARIO]
set -euo pipefail
umask 077
[[ $# -ge 2 && $# -le 3 && $(id -u) != 0 ]] || exit 2
release=$(realpath "$1")
steps=$(realpath "$2")
root=$(mktemp -d /tmp/bytebite-native-XXXXXXXX)
echo "$root"
mkdir "$root"/{home,bin,control,trace,runtime}
cp "$steps" "$root/steps.json"
for name in native scripted-codex launcher native-page; do
  cp --reflink=auto "$release/bytebite-code-$name" "$root/bin/"
done
(
  cd "$root/bin"
  sha256sum bytebite-code-* >"$root/binaries.sha256"
)
grep -aFq 'BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1' "$root/bin/bytebite-code-native" || {
  echo 'This test needs a release driver build.' >&2
  exit 2
}
export HOME="$root/home" XDG_RUNTIME_DIR="$root/runtime" XAUTHORITY="$root/Xauthority"
export XDG_CACHE_HOME="$HOME/.cache" XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share"
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS XDG_SESSION_TYPE
git init -qb main "$root/workspace"
git -C "$root/workspace" -c user.name=QA -c user.email=local@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m initial
touch "$root/control/more" "$root/control/interrupt-terminal" "$XAUTHORITY"
number=$((200 + RANDOM % 25000))
export DISPLAY=":$number"
printf 'add %s MIT-MAGIC-COOKIE-1 %s\n' "$DISPLAY" "$(mcookie)" | xauth -q -f "$XAUTHORITY"
Xvfb "$DISPLAY" -auth "$XAUTHORITY" -screen 0 1560x1040x24 -nolisten tcp -noreset >"$root/display.log" 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true' EXIT
for _ in {1..100}; do
  kill -0 "$server" || { cat "$root/display.log" >&2; exit 1; }
  [[ -S /tmp/.X11-unix/X$number ]] && break
  sleep 0.05
done
echo "Private Xvfb process $server is $(readlink "/proc/$server/exe")"
export BYTEBITE_CODE_DRIVER_XVFB_PID="$server"
export BYTEBITE_CODE_DATA_DIR="$root/store" BYTEBITE_CODE_WORKSPACE="$root/workspace"
export BYTEBITE_CODE_CODEX_EXECUTABLE="$root/bin/bytebite-code-scripted-codex"
export BYTEBITE_CODE_CODEX_TRACE_DIR="$root/trace" BYTEBITE_CODE_CODEX_CONTROL_DIR="$root/control"
export BYTEBITE_CODE_CODEX_SCENARIO="${3:-streamed}"
export RUST_BACKTRACE=1
cd "$root"
rc=0
timeout --kill-after=10s 265s dbus-run-session -- "$root/bin/bytebite-code-native" --acceptance-steps "$root/steps.json" >"$root/driver.log" 2>&1 || rc=$?
tail -20 "$root/driver.log"
[[ $rc == 0 ]] || exit "$rc"
grep -q '"result":"passed"' "$root/evidence/events.jsonl"
