#!/usr/bin/env bash
# Run the acceptance-only Linux binary on an authenticated, private display.
# Usage: linux-flow.sh RELEASE_DIRECTORY STEPS_JSON [JOURNEY_OR_SCRIPTED_SCENARIO]
set -euo pipefail
umask 077
[[ $# -ge 2 && $# -le 3 && $(id -u) != 0 ]] || exit 2
release=$(realpath "$1")
steps=$(realpath "$2")
root=$(mktemp -d /tmp/bytebite-native-XXXXXXXX)
echo "$root"
mkdir "$root"/{home,bin,control,trace,runtime,template}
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
for key in "${!GIT_@}" "${!BYTEBITE_CODE_@}" "${!CODEX_@}" "${!OPENAI_@}" "${!ANTHROPIC_@}"; do
  unset "$key"
done
export HOME="$root/home" XDG_RUNTIME_DIR="$root/runtime" XAUTHORITY="$root/Xauthority"
export XDG_CACHE_HOME="$HOME/.cache" XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share"
export CODEX_HOME="$root/store/codex-home" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS XDG_SESSION_TYPE
git init -qb main --template="$root/template" "$root/workspace"
git -C "$root/workspace" -c user.name=QA -c user.email=local@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m initial
touch "$root/control/more" "$root/control/interrupt-terminal" "$XAUTHORITY"
# Mirror the inputs in screens.mjs and journeys.mjs without Node in the image.
journey=${3:-streamed}
scenario=streamed
case "$journey" in
  screens|measure-stream)
    scenario=measure-stream
    printf '%s' '{"totalBytes":448,"fragments":64,"perTick":1,"intervalMs":75}' >"$root/control/measure-stream.json"
    ;;
  attachments|recall-message|recall-text|history-race|offline-followup|offline-recovery|offline-history|offline-selection)
    if [[ $journey == offline-history ]]; then touch "$root/control/unavailable-main-history"; fi
    scenario=measure-reply
    reply=Completed
    if [[ $journey == attachments ]]; then reply='Scripted answer.'; fi
    printf '{"reply":"%s","fragments":1,"perTick":1}' "$reply" >"$root/control/measure-stream.json"
    touch "$root/control/continue"
    ;;
  question-pair) scenario=$journey; touch "$root/control/long-question" ;;
  main-retry|main-retry-text|main-retry-empty) scenario=usage-limit-superseded ;;
  main-stop) touch "$root/control/unavailable-main-history" ;;
  side-stop) touch "$root/control/unavailable-side-history" ;;
  live-card|measure-reply)
    scenario=measure-reply
    printf '%s' '{"reply":"Local chart\n\n[Report](report.html)","fragments":1,"perTick":1}' >"$root/control/measure-stream.json"
    touch "$root/control/continue"
    cat >"$root/workspace/report.html" <<'HTML'
<!doctype html><html><meta charset="utf-8">
      <style>body{font:18px system-ui;background:#18354b;color:#eef8fa}main{margin:30px}
      button{font:inherit;padding:8px 20px;border:0;background:#bfe5fc;color:#123;border-radius:9px}</style>
      <main><h2>Local preview</h2><p id="status">Opening…</p><button>Add one</button></main>
      <script>
        let n = 0
        function show(){document.querySelector('#status').textContent='Running locally · count '+n}
        document.querySelector('button').onclick=()=>{n++;show()}
        show()
      </script></html>
HTML
    ;;
  draft-branch)
    head=$(git -C "$root/workspace" rev-parse HEAD)
    printf "create refs/heads/topic%s $head\n" {00..31} | git -C "$root/workspace" update-ref --stdin
    ;;
  import-session|import-read-only|export-session|launch-menus|escape-stop|queue-remove|offline-stop|offline-first-stop) ;;
  *) scenario=$journey ;;
esac
number=$((200 + RANDOM % 25000))
export DISPLAY=":$number"
printf 'add %s MIT-MAGIC-COOKIE-1 %s\n' "$DISPLAY" "$(mcookie)" | xauth -q -f "$XAUTHORITY"
Xvfb "$DISPLAY" -auth "$XAUTHORITY" -screen 0 1560x1040x24 -nolisten tcp -noreset >"$root/display.log" 2>&1 &
server=$!
watcher=
cleanup() {
  if [[ -n $watcher ]]; then
    kill "$watcher" 2>/dev/null || true
    wait "$watcher" 2>/dev/null || true
  fi
  kill "$server" 2>/dev/null || true
  wait "$server" 2>/dev/null || true
}
trap cleanup EXIT
for _ in {1..100}; do
  kill -0 "$server" || { cat "$root/display.log" >&2; exit 1; }
  [[ -S /tmp/.X11-unix/X$number ]] && break
  sleep 0.05
done
[[ -S /tmp/.X11-unix/X$number ]] || { cat "$root/display.log" >&2; exit 1; }
echo "Private Xvfb process $server is $(readlink "/proc/$server/exe")"
export BYTEBITE_CODE_DRIVER_XVFB_PID="$server"
export BYTEBITE_CODE_DATA_DIR="$root/store" BYTEBITE_CODE_WORKSPACE="$root/workspace"
export BYTEBITE_CODE_CODEX_EXECUTABLE="$root/bin/bytebite-code-scripted-codex"
export BYTEBITE_CODE_CODEX_TRACE_DIR="$root/trace" BYTEBITE_CODE_CODEX_CONTROL_DIR="$root/control"
export BYTEBITE_CODE_CODEX_SCENARIO="$scenario"
export RUST_BACKTRACE=1
cd "$root"
if [[ $journey == main-stop || $journey == side-stop || $journey == offline-history || $journey == question-pair || $scenario == usage-limit-superseded ]]; then
  (
    deadline=$((SECONDS + 245))
    await_marker() {
      local journal=$1 marker=$2 count=${3:-1}
      while (( SECONDS < deadline )); do
        if [[ -f $journal && $(grep -Fc -- "$marker" "$journal") -ge $count ]]; then
          return
        fi
        sleep 0.05
      done
      echo "Timed out waiting for $count occurrences of $marker in $journal." >&2
      exit 1
    }
    case "$journey" in
      main-stop|side-stop)
        # Working can precede dispatch. Wait for each expected turn to stream.
        streams=1
        if [[ $journey == side-stop ]]; then streams=2; fi
        await_marker control/peer.jsonl '"stage":"streamed-more"' "$streams"
        touch control/provider-streaming
        ;;
      offline-history)
        await_marker evidence/events.jsonl '"name":"read-failed"'
        rm -- control/unavailable-main-history
        touch control/read-available
        ;;
      main-retry*)
        await_marker evidence/events.jsonl '"name":"release-retry"'
        touch control/continue
        ;;
      question-pair)
        await_marker control/peer.jsonl '"stage":"answer"'
        await_marker evidence/events.jsonl '"name":"reviewed-answer"'
        touch control/resolution
        await_marker control/peer.jsonl '"stage":"answer"' 2
        touch control/second-resolution control/continue
        ;;
    esac
  ) &
  watcher=$!
fi
rc=0
timeout --kill-after=10s 265s dbus-run-session -- "$root/bin/bytebite-code-native" --acceptance-steps "$root/steps.json" >"$root/driver.log" 2>&1 || rc=$?
tail -20 "$root/driver.log"
[[ $rc == 0 ]] || exit "$rc"
tail -1 "$root/evidence/events.jsonl" | grep -q '"result":"passed"'
if [[ $journey == draft-branch ]]; then
  [[ $(git -C "$root/workspace" branch --show-current) == main ]]
fi
if [[ $journey == main-stop || $journey == side-stop ]]; then
  [[ -f control/provider-streaming ]]
fi
if [[ $journey == question-pair ]]; then
  [[ -f control/resolution && -f control/second-resolution && -f control/continue ]]
fi
