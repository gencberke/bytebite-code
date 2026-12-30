#!/usr/bin/env bash
# Run the acceptance-only Linux binary on an authenticated, private display.
# Usage: linux-flow.sh RELEASE_DIRECTORY STEPS_JSON [JOURNEY_OR_SCRIPTED_SCENARIO]
set -euo pipefail
umask 077
[[ $# -ge 2 && $# -le 3 && $(id -u) != 0 ]] || exit 2
export TMPDIR=/tmp
release=$(realpath "$1")
steps=$(realpath "$2")
journey=${3:-streamed}
root=$(mktemp -d /tmp/bytebite-native-XXXXXXXX)
echo "$root"
mkdir "$root"/{home,bin,control,trace,runtime,template}
cp "$steps" "$root/steps.json"
parts=(native scripted-codex launcher)
case "$journey" in
  session-keys|session-preview|window-commands|settings-retry|local-log|screens|welcome)
    printf '{"platform":"linux","options":{"case":"%s"}}\n' "$journey" >"$root/run.json"
    ;;
  *) parts+=(native-page) ;;
esac
for name in "${parts[@]}"; do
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
grep -aFq 'BYTEBITE_CODE_CODEX_SCENARIO' "$root/bin/bytebite-code-scripted-codex" || {
  echo 'This test needs the scripted Codex peer.' >&2
  exit 2
}
for key in "${!GIT_@}" "${!BYTEBITE_CODE_@}" "${!CODEX_@}" "${!OPENAI_@}" "${!ANTHROPIC_@}" "${!OPENCODE_@}" "${!GEMINI_@}" "${!GOOGLE_@}" "${!CLAUDE_@}"; do
  unset "$key"
done
export HOME="$root/home" XDG_RUNTIME_DIR="$root/runtime" XAUTHORITY="$root/Xauthority"
export XDG_STATE_HOME="$HOME/.local/state" GDK_BACKEND=x11
export XDG_CACHE_HOME="$HOME/.cache" XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share"
export CODEX_HOME="$root/store/codex-home" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS XDG_SESSION_TYPE
project="$root/workspace"
if [[ $journey == activity-worktree ]]; then project="$root/repository"; fi
git init -qb main --template="$root/template" "$project"
git -C "$project" -c user.name=QA -c user.email=local@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m initial
if [[ $journey == activity-worktree ]]; then
  git -C "$project" worktree add -q -b activity-check "$root/workspace"
fi
touch "$root/control/more" "$root/control/interrupt-terminal" "$XAUTHORITY"
# Mirror the inputs in screens.mjs and journeys.mjs without Node in the image.
scenario=streamed
case "$journey" in
  onboarding) export BYTEBITE_CODE_NATIVE_FIRST_RUN=1 ;;
  screens|welcome)
    scenario=measure-stream
    printf '%s' '{"reply":" The project is ready for review.","fragments":1,"perTick":1}' >"$root/control/measure-stream.json"
    ;;
  measure-stream)
    scenario=measure-stream
    printf '%s' '{"totalBytes":448,"fragments":64,"perTick":1,"intervalMs":75}' >"$root/control/measure-stream.json"
    ;;
  initial-provider|initial-provider-edit|initial-provider-permissions|initial-provider-checkout|initial-provider-model|initial-provider-busy|archive-refresh|archive-offline|archive-restore-offline|archive-restore-race|activity-idle|activity-archive|activity-worktree|archive-tray|archive-undo|attachments|extensions|workspace-notice|idle-composer|recall-message|recall-text|history-race|offline-followup|offline-recovery|offline-history|offline-selection|panel-button-keys|panel-workspace-keys|extension-button-keys|sidebar-peek|session-menu-keys|session-keys|session-preview|window-commands)
    if [[ $journey == initial-provider* ]]; then touch "$root/control/primary-signed-out"; fi
    if [[ $journey == initial-provider-* ]]; then touch "$root/control/hold-second"; fi
    if [[ $journey == activity-idle ]]; then touch "$root/control/idle-filter"; fi
    if [[ $journey == offline-history ]]; then touch "$root/control/unavailable-main-history"; fi
    if [[ $journey == panel-workspace-keys ]]; then
      for file in alpha.txt baker.txt bravo.txt romeo.txt; do
        printf '%s\n' "$file" >"$root/workspace/$file"
      done
    fi
    scenario=measure-reply
    reply=Completed
    if [[ $journey == archive-tray ]]; then reply='## Result\n\n- Saved locally\n\n```rust\nlet total = 42;\n```'; fi
    if [[ $journey == attachments ]]; then reply='Scripted answer.'; fi
    printf '{"reply":"%s","fragments":1,"perTick":1}' "$reply" >"$root/control/measure-stream.json"
    touch "$root/control/continue"
    ;;
  stream-reply) scenario=$journey ;;
  tail-reply) scenario=stream-reply; touch "$root/control/partial-tail" ;;
  delta-reply) scenario=stream-reply; touch "$root/control/stream-deltas" ;;
  large-diff) scenario=$journey; touch "$root/control/continue" ;;
  long-reply)
    scenario=large-content
    LC_ALL=C awk 'BEGIN {
      printf "%-62s\n\n", "[Report](report.html)"
      for (p = 1; p <= 128; p++) {
        letter = p == 1 ? "A" : (p == 2 ? "B" : "C")
        line = ""
        for (i = 0; i < 63; i++) line = line letter
        for (i = (p == 1); i < 256; i++) print line
      }
      printf "%s", "🦈"
    }' >"$root/workspace/large-reply-source.md"
    [[ $(wc -c <"$root/workspace/large-reply-source.md") == 2097156 ]]
    printf '%s' 'Completed' >"$root/workspace/large-command-source.txt"
    printf '%s' '<!doctype html><title>Local report</title>' >"$root/workspace/report.html"
    touch "$root/control/continue"
    ;;
  large-output|archive-session)
    scenario=large-output
    LC_ALL=C awk 'BEGIN {
      for (p = 1; p <= 4; p++) {
        line = ""
        for (i = 0; i < 63; i++) line = line substr("ABCD", p, 1)
        for (i = 0; i < 255; i++) print line
        if (p == 1) printf "%sA", line
        else print line
      }
    }' >"$root/workspace/large-command-source.txt"
    ;;
  question-pair) scenario=$journey; touch "$root/control/long-question" ;;
  question-receipt) scenario=question-pair; touch "$root/control/long-receipt" ;;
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
  remote-offline-grant|remote-offline-write-error)
    touch "$root/control/offline-grant"
    # Remote acceptance requires noninteractive streams for keyring isolation.
    exec </dev/null
    ;;
  import-session|import-read-only|export-session|launch-menus|whats-new|palette-accents|remote-pairing-focus|escape-stop|queue-remove|offline-stop|offline-first-stop|settings-retry|local-log) ;;
  *) scenario=$journey ;;
esac
number=$((200 + RANDOM % 25000))
[[ ! -e /tmp/.X11-unix/X$number && ! -e /tmp/.X$number-lock ]] || exit 2
export DISPLAY=":$number"
cookie=$(mcookie)
[[ $cookie =~ ^[[:xdigit:]]{32}$ ]] || exit 2
printf 'add %s MIT-MAGIC-COOKIE-1 %s\n' "$DISPLAY" "$cookie" | xauth -q -f "$XAUTHORITY"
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
if [[ $journey == workspace-notice ]]; then
  unset BYTEBITE_CODE_WORKSPACE
  touch "$root/control/managed-workspace"
fi
export BYTEBITE_CODE_CODEX_EXECUTABLE="$root/bin/bytebite-code-scripted-codex"
export BYTEBITE_CODE_CODEX_TRACE_DIR="$root/trace" BYTEBITE_CODE_CODEX_CONTROL_DIR="$root/control"
export BYTEBITE_CODE_CODEX_SCENARIO="$scenario"
export RUST_BACKTRACE=1
cd "$root"
if [[ $journey == initial-provider-* || $journey == main-stop || $journey == side-stop || $journey == offline-history || $journey == remote-offline-write-error || $scenario == large-output || $scenario == stream-reply || $scenario == question-pair || $scenario == usage-limit-superseded ]]; then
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
      remote-offline-write-error)
        for change in controls access; do
          await_marker evidence/events.jsonl '"name":"block-'"$change"'"'
          [[ -f store/remote-host.json && ! -L store/remote-host.json ]]
          mv store/remote-host.json control/before-change.json
          mkdir store/remote-host.json
          touch "control/$change-blocked"
          await_marker evidence/events.jsonl '"name":"restore-'"$change"'-file"'
          rmdir store/remote-host.json
          mv control/before-change.json store/remote-host.json
          touch "control/$change-writable"
        done
        ;;
      initial-provider-*)
        await_marker evidence/events.jsonl '"name":"release-check"'
        touch control/release-check
        ;;
      main-stop|side-stop)
        # Working can precede dispatch. Wait for each expected turn to stream.
        streams=1
        if [[ $journey == side-stop ]]; then streams=2; fi
        await_marker control/peer.jsonl '"stage":"streamed-more"' "$streams"
        touch control/provider-streaming
        ;;
      large-output|archive-session|stream-reply|delta-reply|tail-reply)
        if [[ $journey == delta-reply ]]; then
          await_marker evidence/events.jsonl '"name":"delta-prefix-ready"'
          touch control/delta-prefix-ready
        fi
        for marker in append-output-1 append-output-2; do
          await_marker evidence/events.jsonl "\"name\":\"$marker\""
          touch "control/$marker"
        done
        if [[ $journey != large-output ]]; then
          await_marker evidence/events.jsonl '"name":"continue"'
          touch control/continue
        fi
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
      question-pair|question-receipt)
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
if [[ $journey == remote-offline-grant || $journey == remote-offline-write-error ]]; then
  # The driver checked the complete sample before quitting. Shutdown must
  # leave the same permissions on disk.
  [[ -f store/remote-host.json && ! -L store/remote-host.json ]]
  cmp evidence/saved-access.json store/remote-host.json
  [[ -s trace/codex.jsonl ]]
  [[ $(grep -Ec '"method":"(thread|turn)/' trace/codex.jsonl) == 0 ]]
fi
if [[ $journey == main-stop || $journey == side-stop ]]; then
  [[ -f control/provider-streaming ]]
fi
case "$journey" in
  large-output|archive-session) captures=6 ;;
  # Undo also captures three draft frames without a selected Session.
  question-receipt|archive-undo|archive-tray) captures=3 ;;
  # One capture has no selected session.
  activity-archive|archive-restore-race) captures=2 ;;
  activity-worktree) captures=1 ;;
  stream-reply|delta-reply) captures=5 ;;
  tail-reply) captures=6 ;;
  long-reply|large-diff|sidebar-peek) captures=4 ;;
  *) captures=0 ;;
esac
if (( captures > 0 )); then
  # The Linux-only runner also works on images without Node. The host
  # verifies complete provider payloads with checkDelivery after collection.
  stops=0
  if [[ $journey == large-output ]]; then stops=1; fi
  [[ $(grep -Fc '"method":"turn/start"' trace/codex.jsonl) == 1 ]]
  [[ $(grep -Fc '"method":"turn/completed"' trace/codex.jsonl) == 1 ]]
  [[ $(grep -Fc '"method":"turn/interrupt"' trace/codex.jsonl) == "$stops" ]]
  [[ $(grep -Ec '"method":"(turn/steer|thread/inject_items)"' trace/codex.jsonl) == 0 ]]
  [[ $(grep -Ec '"pages":\{[^}]*"(hosts|children|reading|failed)":[1-9]' evidence/events.jsonl) == 0 ]]
  for field in session_id turn_id; do
    ids=$(grep -F '"capture":{' evidence/events.jsonl | grep -oE "\"$field\":\"[^\"]+\"")
    [[ $(wc -l <<<"$ids") == "$captures" && $(sort -u <<<"$ids" | wc -l) == 1 ]]
  done
  if [[ $journey == activity-archive || $journey == archive-tray ]]; then
    [[ $(grep -Fc '"capture":{' evidence/events.jsonl) == "$((captures + 1))" ]]
    session=$(grep -F '"capture":{' evidence/events.jsonl | grep -oE '"session_id":"[^"]+"' | sort -u)
    grep -F '"op":"wait"' evidence/events.jsonl | grep -F '"archive_open":true' | grep -F "${session/session_id/archived_id}" >/dev/null
  fi
  if [[ $journey == archive-undo ]]; then
    session=$(grep -F '"capture":{' evidence/events.jsonl | grep -oE '"session_id":"[^"]+"' | sort -u)
    [[ $(grep -Fc '"capture":{' evidence/events.jsonl) == 6 ]]
    [[ $(grep -F '"capture":{' evidence/events.jsonl | grep -Fc "${session/session_id/archive_undo_id}") == 2 ]]
    [[ $(grep -Fc '"sidebar_action":"undo"' evidence/events.jsonl) == 2 ]]
  fi
fi
if [[ $scenario == large-output || $scenario == stream-reply ]]; then
  # Compare the peer's own thread/turn payloads for both appends and Stop.
  payload() {
    grep -F "\"stage\":\"$1\"" control/peer.jsonl | sed 's/^.*"value"://'
  }
  target=$(payload append-output-1)
  [[ -n $target && $target == *'"turnId":'* && $target == *'"threadId":'* ]]
  if [[ $journey == delta-reply ]]; then
    [[ $(payload delta-prefix-ready) == "$target" ]]
    [[ $(grep -Fc '"method":"item/agentMessage/delta"' trace/codex.jsonl) == 42 ]]
  fi
  if [[ $journey == tail-reply ]]; then
    [[ $(grep -Fc '"method":"item/agentMessage/delta"' trace/codex.jsonl) == 2 ]]
  fi
  [[ $(payload append-output-2) == "$target" ]]
  if [[ $journey != large-output ]]; then
    [[ -f control/continue && $(grep -Fc '"stage":"terminal"' control/peer.jsonl) == 1 ]]
    [[ $(grep -Fc '"stage":"interrupt"' control/peer.jsonl) == 0 ]]
  else
    [[ $(payload interrupt) == "$target" ]]
  fi
fi
if [[ $journey == question-receipt ]]; then
  mapfile -t answers < <(grep -F '"stage":"answer"' control/peer.jsonl)
  [[ ${#answers[@]} == 2 ]]
  [[ ${answers[0]} == *'"id":7,'* && ${answers[0]} == *'"color":{"answers":["Violet"]}'* ]]
  [[ ${answers[0]} == *'"shape":{"answers":["Square"]}'* ]]
  [[ ${answers[1]} == *'"id":"7"'* && ${answers[1]} == *'"answers":{"color":{"answers":["Blue"]}}'* ]]
fi
if [[ $scenario == question-pair ]]; then
  [[ -f control/resolution && -f control/second-resolution && -f control/continue ]]
fi
