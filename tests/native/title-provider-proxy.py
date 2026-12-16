#!/usr/bin/env python3
"""Acceptance-only argument/response evidence for one authorized real title request."""
import json
import os
import re
import subprocess
import sys
import threading

provider = os.environ["BYTEBITE_CODE_TITLE_PROVIDER"]
target = os.environ["BYTEBITE_CODE_TITLE_TARGET"]
evidence = os.environ["BYTEBITE_CODE_TITLE_EVIDENCE"]
args = sys.argv[1:]


def record(event, **fields):
    with open(evidence, "a") as trace:
        trace.write(json.dumps({"event": event, **fields}) + "\n")


def has(flag, value):
    return any(pair == (flag, value) for pair in zip(args, args[1:]))


def title_request():
    if provider == "codex":
        permitted = (
            has("--model", "gpt-6-luna")
            and has("--config", 'model_reasoning_effort="medium"')
            and has("--sandbox", "read-only")
            and "--ignore-user-config" in args
            and "--ephemeral" in args
        )
        model = "gpt-6-luna"
    else:
        permitted = (
            has("--model", "haiku")
            and has("--effort", "medium")
            and has("--tools", "")
            and "--no-session-persistence" in args
        )
        model = "haiku"
    if not permitted:
        sys.exit("Title request differs from the authorized model, effort or isolation")
    # Exclusively claim the one authorized title call before executing it.
    claim = os.open(evidence + ".claimed", os.O_CREAT | os.O_WRONLY | os.O_EXCL, 0o600)
    os.close(claim)
    record("title-start", model=model, effort="medium")
    child = subprocess.Popen([target, *args], stdout=subprocess.PIPE)
    output = bytearray()
    for piece in iter(lambda: child.stdout.read1(4096), b""):
        sys.stdout.buffer.write(piece)
        sys.stdout.buffer.flush()
        # Match the real title reader's bound while continuing to forward stdout.
        if len(output) <= 65536:
            output.extend(piece[:65537 - len(output)])
    status = child.wait()
    try:
        payload = json.loads(output) if len(output) <= 65536 else {}
        value = payload if provider == "codex" else payload.get("structured_output", {})
        title = value.get("title")
        models = list(payload.get("modelUsage") or {})
    except (ValueError, AttributeError, TypeError):
        title = None
        models = []
    record("title-end", exit=status, title=title, models=models)
    sys.exit(status)


if args == ["--version"]:
    version_result = subprocess.run([target, *args], stdout=subprocess.PIPE, check=False)
    sys.stdout.buffer.write(version_result.stdout)
    sys.stdout.buffer.flush()
    match = re.search(rb"\b\d+\.\d+\.\d+\b", version_result.stdout)
    if match and version_result.returncode == 0:
        record("version", version=match.group(0).decode("ascii"))
    sys.exit(version_result.returncode)

if provider == "codex" and args and args[0] == "exec":
    title_request()
if provider == "claude" and has("--output-format", "json") and "--json-schema" in args:
    title_request()

def passive_input(child):
    try:
        for line in sys.stdin.buffer:
            message = json.loads(line)
            if provider == "codex":
                permitted = message.get("method") in {
                    "initialize", "initialized", "account/read", "account/rateLimits/read",
                    "config/read", "model/list"
                }
            else:
                request = message.get("request", {})
                permitted = message.get("type") == "control_request" and (
                    request.get("subtype") == "initialize"
                    or (request.get("subtype") == "get_usage" and request.get("skip_behaviors") is True)
                )
            if not permitted:
                record("blocked-live-work")
                break
            child.stdin.write(line)
            child.stdin.flush()
    except (BrokenPipeError, ValueError, AttributeError):
        pass
    finally:
        child.stdin.close()


if (
    (provider == "codex" and "app-server" in args)
    or (provider == "claude" and has("--input-format", "stream-json"))
):
    # Forward only passive inspection requests. Retain no account or config data.
    child = subprocess.Popen([target, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    threading.Thread(target=passive_input, args=(child,), daemon=True).start()
    for line in child.stdout:
        if provider == "claude":
            try:
                frame = json.loads(line)
                if frame.get("type") == "control_response":
                    models = frame.get("response", {}).get("response", {}).get("models", [])
                    for model in models:
                        if model.get("value") == "haiku":
                            record(
                                "catalog",
                                resolved=model.get("resolvedModel"),
                                medium="medium" in model.get("supportedEffortLevels", []),
                            )
            except (ValueError, AttributeError, TypeError):
                pass
        sys.stdout.buffer.write(line)
        sys.stdout.buffer.flush()
    sys.exit(child.wait())

if provider == "claude" and args == ["auth", "status", "--json"]:
    os.execv(target, [target, *args])

sys.exit("Unexpected installed provider invocation")
