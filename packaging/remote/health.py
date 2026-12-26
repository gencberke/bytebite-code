"""User timer for the Linux gateway. No public management endpoint."""

import datetime as dt
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import ssl
import subprocess
import time
from contextlib import closing
from urllib.parse import urlsplit

BASE = Path.home() / ".local/share/bytebite-gateway"
GATEWAY = "bytebite-gateway.service"
TUNNEL = "bytebite-tunnel.service"
DAY = 86400


def run(*args, timeout=5):
    try:
        return subprocess.run(args, capture_output=True, timeout=timeout,
                              check=True, text=True).stdout.strip()
    except (OSError, subprocess.SubprocessError, UnicodeError):
        return ""


def status(unit):
    raw = run("systemctl", "--user", "show", "-p", "ActiveState", "-p", "InvocationID",
              unit, timeout=2)
    fields = dict(line.split("=", 1) for line in raw.splitlines() if "=" in line)
    return fields.get("ActiveState"), fields.get("InvocationID")


def local_status(runtime, origin):
    # Unlike a static probe this takes the same directory mutex as renewals.
    output = run("curl", "-q", "--silent", "--noproxy", "*", "--max-time", "3",
                 "--unix-socket", str(runtime / "bytebite-gateway/entry.sock"),
                 "--write-out", "\n%{http_code}", "-H", "Host: " + urlsplit(origin).netloc,
                 "-H", "Origin: " + origin,
                 "--json", '{"kind":"googleStatus"}', "http://localhost/api/v1")
    if not output:
        return "unresponsive"
    try:
        if json.loads(output.rpartition("\n")[0])["kind"] == "googleStatus":
            return "ready"
    except (ValueError, KeyError, TypeError):
        pass
    return "rejected"


def public(origin):
    challenge = secrets.token_hex(12)
    output = run("curl", "-q", "--silent", "--noproxy", "*", "--proto", "=https",
                 "--max-time", "9", "-H", "X-Iroh-Challenge: " + challenge,
                 "-H", "Origin: " + origin, "--output", "/dev/null",
                 "--write-out", "%{http_code} %{time_total} %header{x-iroh-response}\\n%{certs}",
                 origin + "/generate_204", timeout=11)
    fields = output.partition("\n")[0].split()
    if len(fields) < 2:
        return False, None, None
    expiry = None
    for line in output.splitlines():
        if line.startswith("Expire date:"):
            try:
                expiry = ssl.cert_time_to_seconds(line.removeprefix("Expire date:").strip())
            except ValueError:
                pass
            break
    ok = fields[0] == "204" and fields[2:] == ["response", challenge]
    return ok, round(float(fields[1]) * 1000) if ok else None, expiry


def node(runtime):
    control = runtime / "bytebite-tunnel/tailscaled.sock"
    raw = run(str(BASE / "bin/tailscale"), "--socket=" + str(control), "status", "--json")
    try:
        info = json.loads(raw)
        device = info.get("Self") or {}
        expiry = device.get("KeyExpiry")
        return (info["BackendState"], device.get("Online", False),
                dt.datetime.fromisoformat(expiry).timestamp() if expiry else None)
    except (ValueError, KeyError, TypeError, AttributeError):
        return "unreachable", False, None


def recovery(state, now, local, external, backend, online, network):
    # Persist consecutive failures in the runtime directory only. An ISP
    # outage must never cycle the directory or keep bouncing the tunnel.
    if local == "unresponsive" and not external:
        fault = GATEWAY
    elif local != "ready":
        fault = local
    elif external:
        fault = None
    elif backend == "unreachable" or (backend == "Running" and not online and network):
        fault = TUNNEL
    else:
        fault = "ingress"
    if fault != state.get("fault") or now - state.get("checked", 0) > 150:
        state["failures"] = 0
    state["fault"] = fault
    state["checked"] = now
    state["failures"] = state.get("failures", 0) + 1 if fault else 0
    for unit, recovered in ((GATEWAY, local == "ready"), (TUNNEL, external)):
        if recovered and unit in state.get("attempted", []):
            state["attempted"].remove(unit)
    if fault not in (GATEWAY, TUNNEL) or state["failures"] < 3:
        return None
    cooldown = state.setdefault("cooldown", {})
    if fault in state.get("attempted", []) or now < cooldown.get(fault, 0):
        return None
    state.setdefault("attempted", []).append(fault)
    cooldown[fault] = now + 900
    return fault


def save(path, data):
    temp = path.with_suffix(".tmp")
    temp.write_text(json.dumps(data, sort_keys=True) + "\n")
    temp.replace(path)


def load(path):
    try:
        return json.loads(path.read_text())
    except FileNotFoundError:
        return {}


def record(folder, now, ok, latency, restarted):
    # Coarse daily counters only. Do not persist user, endpoint or network IDs.
    path = folder / "daily.json"
    today = int(now // DAY)
    saved = BASE / "ops/daily.json"
    previous = load(path) if path.exists() else load(saved)
    days = {k: v for k, v in previous.items() if today - 39 <= int(k) <= today}
    row = days.setdefault(str(today), dict(checks=0, reachable=0, slow=0,
                                          total_ms=0, max_ms=0, recoveries=0))
    row["checks"] += 1
    row["reachable"] += int(ok)
    row["slow"] += int((latency or 0) > 1000)
    row["total_ms"] += latency or 0
    row["max_ms"] = max(row["max_ms"], latency or 0)
    row["recoveries"] += int(restarted)
    source = BASE / "data/directory.sqlite3"
    try:
        with closing(sqlite3.connect(source.as_uri() + "?mode=ro", uri=True, timeout=0.2)) as db:
            db.execute("PRAGMA trusted_schema=OFF")
            hosts, clients, accounts = db.execute(
                "SELECT count(*) FILTER (WHERE host=1), count(*) FILTER (WHERE host=0), "
                "count(DISTINCT account) FROM devices WHERE signed_in AND NOT suspended "
                "AND last_seen BETWEEN ? AND ?", (int((now-360)*1000), int(now*1000))).fetchone()
        for key, value in (("peak_recent_hosts", hosts), ("peak_recent_clients", clients),
                           ("peak_recent_accounts", accounts)):
            row[key] = max(row.get(key, 0), value)
    except sqlite3.Error:
        pass
    save(path, days)
    if not saved.exists() or now - saved.stat().st_mtime >= 900:
        save(saved, days)


def notify(message):
    print(message, flush=True)
    if shutil.which("notify-send"):
        run("notify-send", "--app-name=ByteBite", "--urgency=critical",
            "ByteBite Remote", message, timeout=3)


def main():
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    path = runtime / "bytebite-health/state.json"
    origin = os.environ["BYTEBITE_ORIGIN"]
    before = {unit: status(unit) for unit in (GATEWAY, TUNNEL)}
    units = [value[0] for value in before.values()]
    if "inactive" in units or "deactivating" in units:
        # Respect a deliberate stop, including offline recovery and maintenance.
        return
    state = load(path)
    ids = [value[1] for value in before.values()]
    if ids != state.get("invocations") and units == ["active", "active"]:
        state["failures"] = 0
        state["invocations"] = ids
    if units == ["active", "active"]:
        local = local_status(runtime, origin)
        backend, online, key = node(runtime)
        external, latency, cert = public(origin)
    else:
        local, backend, online, key = "starting", "", False, None
        external, latency, cert = False, None, None
    now = time.time()
    warnings = []
    if key and key - now < 21 * DAY:
        warnings.append("Tunnel authentication expires soon.")
    if external and (not cert or cert - now < 14 * DAY):
        warnings.append("Check HTTPS certificate renewal.")
    if backend in ("NeedsLogin", "NeedsMachineAuth", "Stopped"):
        warnings.append("Tunnel requires attention.")
    newest = max((p.stat().st_mtime for p in (BASE / "backups").glob("directory-*.sqlite3.gpg")),
                 default=0)
    if now - newest > 8 * 3600:
        warnings.append("No recent verified backup.")
    network = bool(run("ip", "route", "show", "default", timeout=2)) if not external else True
    target = recovery(state, time.monotonic(), local, external, backend, online, network)
    if state["failures"] >= 3:
        warnings.append({
            "starting": "Service startup failed. Check the user journal.",
            "rejected": "Local probe rejected. Check capacity and configuration.",
            "unresponsive": "Local API not responding.",
            "ready": "Public ingress unavailable.",
        }.get(local, "Directory unavailable."))
    message = " ".join(warnings)
    changed = message != state.get("warning", "")
    alert = message and (changed or now - state.get("alerted", 0) >= DAY)
    if alert:
        state["alerted"] = now
    state["warning"] = message
    if target and (not all(ids) or any(status(unit) != prev for unit, prev in before.items())):
        return
    save(path, state)
    if target:
        print("Requesting recovery of", target, flush=True)
        subprocess.run(["systemctl", "--user", "--no-block", "--job-mode=fail",
                        "try-restart", target], check=True, timeout=4)
    if alert:
        notify(message)
    elif changed and not message:
        print("Gateway checks recovered.", flush=True)
    record(path.parent, now, external, latency, bool(target))


if __name__ == "__main__":
    main()
