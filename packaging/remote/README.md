# Operate a ByteBite gateway on Linux

These units target a single unprivileged Linux account with systemd user services.
The pilot used Debian 13 x86_64, bubblewrap, passt/pasta and Tailscale in userspace
mode. This service layout has separate prerequisites from the desktop packages.
See [Remote access](../../docs/remote-access.md) for the user flow. Never expose
the desktop IPC bridge, WebDriver, a test endpoint or a development server.

## Build and stage

Use the repository's pinned Rust and Node tools, the Linux build dependencies
in [Platforms](../../docs/platforms.md#building-on-linux), Clang with a wasm32
backend and `wasm-bindgen-cli` matching `apps/remote/transport/Cargo.toml`.
Run the following commands in the repository root.

~~~sh
pnpm install --frozen-lockfile
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.131
pnpm remote:build
~~~

The web client has a separate locked Rust build. The build generates its bridge
and precompresses static files. Stage the release as the account running the
services. The following example assumes a fresh installation.

~~~sh
set -eu
umask 077
base="$HOME/.local/share/bytebite-gateway"
rel="$base/releases/$(date -u +%Y%m%dT%H%M%SZ)"
install -d -m700 "$base" "$base/releases" "$rel" "$base/data" "$base/bin" "$base/tailscale"
install -m700 target/release/bytebite-code-directory packaging/remote/run-gateway "$rel/"
cp -R apps/remote/dist "$rel/web"
ln -s "$rel" "$base/current"
install -d "$HOME/.config/systemd/user"
install -m600 packaging/remote/bytebite-*.service "$HOME/.config/systemd/user/"
systemctl --user daemon-reload
~~~

An extracted gateway bundle already contains the directory executable, `web/`,
`run-gateway` and the service files. Copy the first three to a new release
directory and install the units as above. Keep the release read-only to the
sandbox. Never pack live settings, accounts, recovery codes, browser data,
OAuth secrets or tunnel keys into a release.

## Configure the public entry

Use verified packages from [Tailscale](https://pkgs.tailscale.com/stable/) and
your distribution. The entry point expects `/usr/bin/bwrap` with user namespaces,
a system CA bundle, and `tailscale`, `tailscaled` and `pasta` in `$base/bin`.
Include the distribution's matching `pasta.avx2` companion if present. Allow
execution only by the service user. The node runs in a separate network
namespace with host port forwarding disabled. Keep its state outside `web/`.

The tunnel service wants the gateway unit. To discover a new node's DNS name
before configuring the directory, start the tunnel with an empty private runtime
directory and a temporary, closed HTTPS origin. No Funnel is published yet.

~~~sh
printf '%s\n' 'BYTEBITE_ORIGIN=https://unconfigured.invalid' >"$base/gateway.env"
systemctl --user enable --now bytebite-gateway.service bytebite-tunnel.service
ts="$base/bin/tailscale"
control="$XDG_RUNTIME_DIR/bytebite-tunnel/tailscaled.sock"
"$ts" --socket="$control" up --hostname=bytebite-gateway --ssh=false --accept-dns=false --accept-routes=false
"$ts" --socket="$control" status --json | python3 -c 'import sys,json; print(json.load(sys.stdin)["Self"]["DNSName"].rstrip("."))'
~~~

Authenticate the new node in the system browser. Enable HTTPS and Funnel only
for the intended node in the tailnet policy. Use the exact MagicDNS name
printed above. Replace the example in the next block. Check
[Funnel requirements and limits](https://tailscale.com/docs/features/tailscale-funnel)
and [plan eligibility](https://tailscale.com/pricing). The free Personal plan
covers non-commercial use. This route uses a third-party ingress and a
machine that must stay awake and online. No purchased domain is needed.

~~~sh
origin=https://replace-with-the-node-name.example.ts.net
printf 'BYTEBITE_ORIGIN=%s\nBYTEBITE_PUSH_CONTACT=%s\n' "$origin" "$origin" >"$base/gateway.env"
chmod 600 "$base/gateway.env"
systemctl --user restart bytebite-gateway.service
sock="$XDG_RUNTIME_DIR/bytebite-gateway/entry.sock"
curl --fail --silent --show-error --unix-socket "$sock" --retry 12 \
  --retry-all-errors --retry-delay 1 --max-time 3 --output /dev/null \
  -H "Host: ${origin#https://}" -H "Origin: $origin" http://localhost/generate_204
"$ts" --socket="$control" funnel --bg --yes "unix:$sock"
"$ts" --socket="$control" funnel status
curl --fail --silent --show-error --output /dev/null --write-out '%{http_code}\n' "$origin/"
~~~

Only the HTTPS website and authenticated protocol should be routed to
`entry.sock`. Registration is open within resource limits. Every device needs a
separate proof and explicit local approval before controlling a workspace. The
random loopback listener accepts only encrypted relay traffic for local peers.
The rotating `route.json` capability and both sockets must remain private.

To run the units after logout and at boot, `loginctl enable-linger "$USER"`
also changes the lifetime of other enabled services for this user. Confirm the
account owner wants that behavior first. Verify with
`loginctl show-user "$USER" -p Linger`. The graphical desktop app still needs a
session and an unlocked keyring. After boot check DNS, node authentication,
key expiry and the HTTPS response from another network.

- **Push.** Omit `BYTEBITE_PUSH_CONTACT` to disable dispatch. A valid HTTPS or
  mailto contact enables VAPID. Keep the persistent directory and backups
  private. Only approved Google, Mozilla and Apple push origins are accepted.
- **Google.** Optional. Configure a Web OAuth client with the one exact
  redirect URI `https://<node>/auth/google/callback`. Store the client ID in
  `BYTEBITE_GOOGLE_CLIENT_ID` in `gateway.env` and the secret in
  `$base/google-secret` with mode 0600. Restart the gateway. Link Google in
  account settings using the account password. Unconfigured servers use
  username, password and recovery code.
- **Desktop default.** Set `VITE_BYTEBITE_GATEWAY` to the approved public HTTPS
  origin when building a site-specific desktop package. It is a public
  prefill, never a secret. The user can select a different gateway.

## Maintain and recover

Check `systemctl --user status bytebite-gateway bytebite-tunnel`, the private
tunnel CLI's `funnel status` and HTTPS together. An active process alone does
not establish connectivity. The units have CPU, memory and task limits.
Monitor restarts and cgroup pressure. Avoid logging bearer tokens, invitation
URLs, account responses, push subscriptions and project content.

For an update stage a complete sibling release, keep the previous one, then
replace the link atomically. Update the gateway before the desktops. Current
desktops use `/api/v2` and ask for a gateway update when it is missing. Older
desktops keep working through `/api/v1`, but a current computer no longer
creates the pairing codes they need for a new connection. Device names and
groups raise the database schema to version 4, which older gateways refuse to
open. Back up the data directory first if you may need to go back. A directory restart invalidates temporary proofs
and requests. Established clients must reauthenticate. Monitor a paired
client after reconnect and verify a fresh sign-in before removing old builds.

~~~sh
ln -s "$rel" "$base/next"
mv -T "$base/next" "$base/current"
systemctl --user restart bytebite-gateway.service
systemctl --user show -p ActiveState,NRestarts,MemoryCurrent bytebite-gateway.service bytebite-tunnel.service
~~~

To withdraw this HTTPS listener use
`"$ts" --socket="$control" funnel --https=443 off`. Stop the tunnel and
gateway units for an incident or an offline backup. Preserve private modes,
encrypt backups and handle the node identity separately. Restore only with
public access disabled. A stale backup can reverse account and revocation
changes. Reconcile suspensions, credentials and device trust before bringing
the service back. To roll back binaries, switch to a known compatible
release using the same link procedure. Do not downgrade a newer database
schema or discard a user's recent work.

## Verify the integrated application

On macOS, use the pinned Rust toolchain, the browser build tools above and
Chrome. The test opens two desktop windows, uses temporary accounts with
macOS Keychain and signs them out before removing its private stage.
Keep ports 4445 and 4446 free. The gateway binds only to loopback.

~~~sh
rustup component add llvm-tools
pnpm remote:build
pnpm native:build --release
CHROME_BIN="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" pnpm test:connected:macos --release
~~~

On Linux, after building the web client, build the test directory and the desktop
acceptance executable. Use a Linux desktop test environment with Xvfb,
Xauth, Xfwm4, D-Bus, GNOME Keyring and Chromium. Reserve WebDriver ports
4445 and 4446. No provider credentials or public gateway are used.

~~~sh
cargo build --locked -p bytebite-code-directory
pnpm native:build
CHROME_BIN="$(command -v chromium)" pnpm test:connected:linux
~~~

To include a WebKitGTK browser, put `WebKitWebDriver` on `PATH` and set the
absolute MiniBrowser path for the same run. For example, on Debian x86_64

~~~sh
WEBKIT_BIN=/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser \
  CHROME_BIN="$(command -v chromium)" pnpm test:connected:linux
~~~

WebKitGTK exercises browser sign-in and device restoration. Use the exact
loopback origin reported by the test directory. Switching between
`127.0.0.1` and `localhost` changes the origin and breaks the same-origin
checks. This browser run does not qualify iOS or Safari.

The Linux harness creates isolated profiles, a loopback gateway, two desktop
processes and browser contexts. It exercises the shared workspace, checks the
host history and removes its private test directory on exit.
