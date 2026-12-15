#!/usr/bin/python3
"""Acceptance-only transparent wire recorder; the Antigravity CLI behind it remains real."""
import json
import os
import subprocess
import sys
import threading

target = os.environ['BYTEBITE_CODE_ANTIGRAVITY_TARGET']
trace = os.environ['BYTEBITE_CODE_ANTIGRAVITY_TRACE']

# Only the protocol server is recorded; `--version` and `models` run untouched.
if sys.argv[1:2] != ['acp']:
    os.execv(target, [target, *sys.argv[1:]])

lock = threading.Lock()


def record(direction, message):
    with lock, open(trace, 'a') as stream:
        stream.write(json.dumps({'direction': direction, 'message': message}) + '\n')


def without_account(value):
    """Drop the agent's `_meta` blocks: they describe the signed-in account."""
    if isinstance(value, dict):
        return {key: {'redacted': True} if key == '_meta' else without_account(item) for key, item in value.items()}
    if isinstance(value, list):
        return [without_account(item) for item in value]
    return value


child = subprocess.Popen([target, *sys.argv[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
record('spawn', {'pid': child.pid, 'wrapperPid': os.getpid(), 'args': sys.argv[1:]})


def copy(source, destination, direction):
    try:
        for line in iter(source.readline, b''):
            try:
                message = json.loads(line)
                if isinstance(message, dict):
                    record(direction, without_account(message))
            except ValueError:
                pass
            destination.write(line)
            destination.flush()
    except (BrokenPipeError, OSError):
        pass
    finally:
        if direction == 'out':
            try:
                destination.close()
            except (BrokenPipeError, OSError):
                pass


threading.Thread(target=copy, args=(sys.stdin.buffer, child.stdin, 'out'), daemon=True).start()
copy(child.stdout, sys.stdout.buffer, 'in')
sys.exit(child.wait())
