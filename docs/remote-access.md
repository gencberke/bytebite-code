# Remote access

Remote is optional. A **host** is an open ByteBite desktop app with incoming access enabled. A **client** is a paired browser or another desktop. The **gateway** serves the web app, accounts and encrypted relay. It can run on the same Linux machine as a host. An account on the gateway by itself grants no access to that computer.

## Pair a device

1. Leave the destination computer awake with ByteBite running. Open **Settings → Remote access**. Enter the operator’s HTTPS address, create an account or sign in and give the computer a recognizable name. On Linux, unlock a Secret Service keyring first. Store the recovery code separately. Anyone with this code can reset the account.
2. On a phone open the same HTTPS address in a browser. On a second desktop use the computer selector beside **Import session** under the New Session composer. Sign in to the same account. Enabling incoming access on this second computer is a separate decision.
3. Create a pairing code on the host. Scan the QR in the web app, choose a QR image or type the code into the client. A fresh code replaces the previous one. Codes expire after two minutes. Treat the entire QR, including its URL fragment, as private.
4. Review the requested permissions. Check the device labels and compare all eight verification digits on both devices. If anything differs, deny the request. Approve on the host only. Requests also expire after two minutes.
5. Open the paired computer. On mobile, tap a Session to read it full screen. Search, filter and open the side panels from the same workspace. On desktop choose **This computer** to return to local work. The host remains responsible for already accepted work when the client leaves.

The host must have a configured provider. A new remote Session reuses a reviewed Session’s project and provider settings. Start the first suitable Session locally. A remote send can use that provider’s allowance. Opening the app, pairing and transport checks require no model calls.

## Permissions and ownership

| Grant | What the client can do |
| --- | --- |
| Read | See Projects, Sessions, archived history, Requests, tool output and changes. Update read progress on active Sessions. Treat these contents as confidential. |
| Operate | Start Sessions, send or queue messages and stop the targeted Turn. Agent tools run with the host’s configured permissions. |
| Respond | Answer pending questions and decide supported one-time approvals. Persistent rules stay local. |
| Import | Review and import compatible provider history in an existing host project. Requires Operate. |
| File read / write | Browse and download, or stage and publish uploads inside a Session workspace. These grants are independent. |
| Terminal | Start a real shell as the logged-in OS user. It can access and delete files outside the project and run programs with the user’s privileges. |

Grant the minimum needed. Remote is for your own trusted devices. Paired peers can see sensitive data even with read-only access. An agent with execution rights, a file replacement or a shell command can have effects that outlive revocation.

- **Lost device.** Revoke its grant on the host or suspend it across the account. Check **Remote activity** and end any unwanted shells or transfers. Turning off Remote stops host admission. Signing out removes that installation’s enrollment. Review any already accepted work separately. Account recovery invalidates existing device sign-ins. Pair new keys explicitly.
- **Connection lost.** The selected computer stays pinned. Reconnection checks the grant, restores a snapshot if changes were missed and reconciles pending sends by their original IDs. Repeat the same action to check delivery without sending the message again. If the host never received it, that attempt is closed against late delivery and the draft stays available. If the host already reserved the ID but cannot confirm the result, check the host before sending again. Queued terminal input is discarded. Reattach explicitly and check the current screen before typing.
- **Files.** The limit is 32 MiB per file. A transfer carries a size, an offset and a SHA-256 digest. For large files, one outstanding block adapts from 48 to 192 KiB based on response time. Replacement needs confirmation against the previous file version. Unsafe paths, changed roots and unsupported publication paths fail closed. The host retains incomplete snapshots in memory for up to 15 minutes of inactivity. Reselect the original upload if prompted. Cancellation stops a pending publication until its final admission. After a lost commit response, inspect the destination before retrying. Restarting the host discards incomplete snapshots.
- **Terminal.** One attachment controls input and resizing. A disconnected shell can survive up to 15 minutes after detachment. History is bounded to 1 MiB. A gap is reported if older bytes are gone. End processes explicitly before closing the host.
- **Notifications.** Push is optional per browser. On iOS use the Home Screen installation and opt in there. Notification payloads carry an opaque reference and category. Tapping one rechecks access. A stale notice cannot authorize an action.

## Data and routing

The directory stores password hashes, recovery verifiers, public device IDs, labels, permissions, activity and preferences. Optional Google subjects, push endpoints, sender keys and delivery records are sensitive. Protect the whole data directory. Active tokens, challenges and routes expire in memory. Last-seen timestamps are checkpointed every five minutes and on lease retirement. Only presence history can lag after a crash.

The host stores durable work and local grant decisions. The OS credential store protects desktop keys. Browser site data holds a device key wrapped with a non-exportable Web Crypto key, local drafts and display choices. Clearing site data loses enrollment. Never share the browser profile. Protect access to the web origin since it delivers the client software.

### Optional usage counters

Sharing is off by default. To participate, the computer owner can start an
updated desktop with `BYTEBITE_REMOTE_USAGE_HOST` set to the exact public
host ID shown under **Settings → Remote access → This computer**. This is
specific to that enrollment. Only opt in if the gateway operator may see
your counts. Quit and relaunch without the variable to stop sharing. A
successful host logout, suspension or account recovery deletes its live totals.

While incoming access runs, the host counts new completed ByteBite Turns
with complete main-agent reports, including local and remote work. It skips
Side chats and never scans transcripts or calls a model. It sends cumulative
UTC-day totals per public model name (unknown names become `other`), completed
Turns, input tokens including cache, and output tokens including reasoning.
No prompts, paths, project names, Session IDs or Turn IDs are sent. The
gateway ties these counters to the authenticated host and its account.
Random run IDs keep retries from adding the same totals twice.

Counts are best effort. An offline host, app exit, missing usage report or
overload can leave them incomplete. Never use them for billing. The gateway
keeps today and six prior UTC days, sweeping hourly and at startup. The
packaged online backup excludes these counters.

### Transport

Both peers authenticate over Iroh using pinned endpoint IDs. The per-account relay forwards encrypted streams. It can observe routing identifiers, sizes, timing and addresses. Public HTTPS uses [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel). Its bandwidth limits and availability apply. A same-user Linux host can take a private loopback shortcut to its own relay. Authentication and renewal still use HTTPS. There is no dependency on a public Iroh development relay.

See [Linux gateway operation](../packaging/remote/README.md) for setup and recovery and the [qualification plan](plans/remote-access.md) for outstanding evidence.
