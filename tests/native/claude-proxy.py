#!/usr/bin/python3
"""Acceptance-only transparent wire recorder; the installed CLI remains real."""
import json
import os
import subprocess
import sys
import threading

target = os.environ['BYTEBITE_CODE_CLAUDE_TARGET']
trace = os.environ['BYTEBITE_CODE_CLAUDE_TRACE']
lock = threading.Lock()


def record(direction, message):
    with lock, open(trace, 'a') as stream:
        stream.write(json.dumps({'direction': direction, 'message': message}) + '\n')


child = subprocess.Popen([target, *sys.argv[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
record('spawn', {'pid': child.pid, 'wrapperPid': os.getpid(), 'args': sys.argv[1:]})


def copy(source, destination, direction):
    try:
        for line in iter(source.readline, b''):
            try:
                message = json.loads(line)
                # Do not retain auth status/account details from the passive probe.
                if isinstance(message, dict) and 'type' in message:
                    result = message.get('response', {}).get('response')
                    if isinstance(result, dict) and 'account' in result:
                        result['account'] = {'redacted': True}
                    record(direction, message)
            except ValueError:
                pass
            destination.write(line)
            destination.flush()
    except (BrokenPipeError, OSError):
        pass
    finally:
        if direction == 'out':
            destination.close()


threading.Thread(target=copy, args=(sys.stdin.buffer, child.stdin, 'out'), daemon=True).start()
copy(child.stdout, sys.stdout.buffer, 'in')
sys.exit(child.wait())
