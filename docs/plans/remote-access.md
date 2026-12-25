# Control ByteBite Code from another device

Status: draft. [GEN-380](https://linear.app/gencberke/issue/GEN-380) · [Research, alternatives and capacity model](../reference/remote-access-findings.md)

The owner requested research and planning for **all thirteen capabilities in the first release**. Build order below does not divide them into releases. The [current non-goals](../product.md#non-goals) still describe the shipping product. Reconcile both remote access and the user-operated terminal with the product and security model before implementation. This assignment authorizes documentation only. No infrastructure, dependency, domain, account provider, test spend, installation, publication or release date is approved here.

## Outcome

A developer leaves ByteBite running on a computer, opens a paired phone, reviews a change, answers a Request, uses a shell and exchanges files. Another computer can control the same host. Local control remains available throughout. Remote uses an invite-only account in this proposal. Local use stays account-free. Use the owner's Linux machine for directory, relay and push dispatch if it passes the network checks.

Each host owns its own Projects, Sessions, provider access, workspace and PTYs. Multiple devices synchronize against that host. The proposal excludes copying a repository or SQLite database between computers, cloud execution, team sharing, unattended wake and new native mobile binaries. A second computer running a different checkout is a different host even when its Git remote matches.

## Required access paths

Both directions below are first-release requirements. Each destination is a computer running ByteBite Code. Access covers the ByteBite workspace, including its terminal and files. General OS screen sharing is outside this proposal.

| Source → destination | Proposed entry | Required demonstration |
| --- | --- | --- |
| Mobile → PC | Installable web app (PWA) on iOS and Android | Pair with PC B, review a diff from cellular data, answer a Request and reconnect after a network switch. |
| PC → another PC | ByteBite Desktop on PC A with a host switcher, plus the browser client | Keep a local Session running on A. Pair without a camera, select B, run a command in B's terminal and transfer a file in each direction. Return to A with its draft, selection and work intact. |

The two access paths are settled. The Desktop entry is a proposed interface. Identify the active host beside the composer, terminal and file destination. Bind operations to that host when initiated. If B goes offline, never redirect work to A. Client mode on A does not enable incoming access to A. Pair the reverse direction separately. A paired phone and PC A must be able to view PC B concurrently.

## First-release acceptance

Run the matrix separately for mobile → PC and PC → PC on assembled, versioned builds. Record the client used for each case. Record transport, route, actual devices, host OS and service revisions. Every row must pass. A partial prototype or fixture cannot close this issue.

| Capability | Observable success | Required negative or recovery case |
| --- | --- | --- |
| 1. QR pairing | Sign in on both ends, scan inside the installed app, compare the displayed devices and approve locally. Reopen without re-pairing. | Expired, reused, wrong-account or substituted invitations fail. A denied attempt never appears as trusted. |
| 2. Devices and revocation | Desktop shows trusted devices, scopes, activity and a revoke action. The account can also suspend a lost device globally. | Revoke during a live shell and transfer. Cut future access, cancel streams and prevent reconnect. Offline hosts reconcile before accepting calls. |
| 3. Projects and Sessions | Browse available Projects and Sessions, search and page into long history. Show which host owns the view. | Opening on the phone never changes desktop selection, drafts or window focus. Empty, archived and unavailable states remain distinct. |
| 4. Live agent output | Follow Turn progress, text, tool results and settlement on two clients. | Drop or duplicate events and pause one reader. State converges without duplicate text, frozen desktop or unbounded buffering. |
| 5. Send | Send to a selected Session. Show pending, admitted, queued where supported, refused and uncertain outcomes. | Lose the receipt, reload and reconcile the original ID. Exactly one accepted message or queue entry and one intended execution. |
| 6. Stop | Interrupt the displayed Turn and show Stopping until authoritative settlement. | Completion racing Stop stays complete. An old Stop never interrupts a later Turn or a distinct background task. |
| 7. Approvals and questions | Display the actual prompt, options and supported answer form. Allow once, deny or answer from either trusted client. | Race desktop and phone replies. One host decision wins. Expired Requests cannot be answered. Ambiguous or persistent grants stay local. |
| 8. Changed files and diffs | Inspect current Git layers and available Turn changes. Open a patch on demand with path and context. | Change the checkout while reading. Discard stale results and label binary, large, unavailable or non-Git cases without invented patches. |
| 9. Reconnect | Resume after Wi-Fi to cellular, backgrounding, host restart and relay restart. Show stale state until refreshed. | Never replay writes automatically, redirect to another host, or silently mark a missing receipt as rejection. |
| 10. Push | Opt in per device. Receive completion, failure, limit, approval and question notifications with the app closed. Tap into the correct host and Session. | Denial, expired subscription, delayed duplicate, logout, revoke and an already answered Request all have safe outcomes. |
| 11. Full terminal | Open a real interactive PTY in the chosen workspace. Use a shell, a full-screen editor, Ctrl-C, Tab, Esc, arrows, paste, IME, resize, detach, reattach and close. | Losing a socket never resends input. A second viewer cannot steal input or resize. Revocation removes control. Check process cleanup and screen restoration. |
| 12. Upload and download | Pick a local file, select a workspace destination, transfer binary and text in both directions, see progress, cancel, resume and verify bytes. | Test conflict, disk full, interrupted transfer, moved root, unsafe link, device revoke and changed source. Preserve the original file on every failed replacement. |
| 13. Account and multi-device sync | One account lists two hosts and paired clients. Two clients see the same host's messages, work state, answers and read progress. Device preferences and shared preferences have clear owners. | Account switch, lost device, stale host and two users with matching Session IDs never cross data or authority. Recovery does not silently authorize another key. |

## Proposed boundaries

~~~text
PWA or Desktop ── HTTPS ── directory, login and notification settings ── Linux
       │                       │                                      │
       │                       └── short-lived route admission         └── Web Push service
       │                                                                      │
       └─ encrypted streams via private relay ── desktop remote gateway       └─ web service worker
                                                       │
                                       host authorization and dispatch
                                         ├─ engine subscription and reads
                                         ├─ supervised terminal processes
                                         └─ workspace transfer operations
~~~

The relay forwards opaque application traffic. It can observe addresses, endpoint identifiers, timing, sizes and connection status. Directory authentication, revocation, the web software supply chain and notification delivery remain trust dependencies. Avoid blanket claims that the service learns nothing.

| Owner | Durable data | Lifetime and isolation |
| --- | --- | --- |
| Linux directory | Invite and stable account subject, host and device public IDs, labels, membership revisions, suspensions, shared preferences, protected push subscriptions and short-lived opaque notification references | Keep presence transient. Expire unused invitations, push jobs and routing references. Scope every lookup and subscription to its account. On account removal invalidate connections and clean directory data without deleting local work. |
| Linux relay | No application payload at rest | Restrict admission by registered endpoint, cap connections, frames and byte rates per account and endpoint. No anonymous relay. Keep only bounded operational counters and redacted security events. |
| Desktop host | Existing engine store, local trust records, grant versions, device intent receipts, shared read cursor and transfer staging metadata | Keep secrets in OS-backed storage. Retain PTY output in bounded memory. Separate remote metadata from provider credentials. Restore never revives revoked trust. |
| PWA installation | Device credential, pending intent identity, local drafts and viewport, per-device notification choices | Protect credential use. Cache static assets separately from sensitive responses. Clear credentials, subscriptions and account-scoped caches on logout. Lost browser storage requires re-pairing. |

### Enrollment, permission and recovery

1. Use an established OpenID Connect provider with invitation checks on the server, authorization code flow with PKCE and strict callbacks. Key accounts by issuer and subject. Browser sessions use secure HTTP-only cookies with origin and CSRF checks. Use a system browser for desktop login. Provider credentials for coding agents remain local.
2. The host registers its identity. Its QR carries the expected host identity and one-use invitation bound to the account and expiry (proposed two minutes). Scan within the signed-in PWA. Provide an equivalent short code with attempt limits for Desktop and browsers without a camera. Keep secrets out of URL requests, logs and analytics.
3. The host checks possession of the client key and displays the same verification value on both devices using the selected protocol's authenticated pairing mechanism. Show requested powers and require explicit local confirmation. Persist trust only after successful redemption. A pending device can reach enrollment only. Use a separate durable device identity and temporary transport identity if browser key custody requires it. Prove the binding before accepting real commands.
4. Require both current directory membership and a host-approved key on connect. Recheck host authorization for each operation and ongoing stream. Host-local revocation is immediate. Account suspension invalidates routes and signals hosts. Use a short, renewable membership lease (proposed maximum 60 seconds) so an isolated host fails closed. Reconcile before resuming after sleep. State clearly when a remote revoke is awaiting host confirmation.
5. Disable Remote locally even during a directory outage. Close streams, discard uncommitted transfers and end remote-owned shells under the agreed cleanup policy. Preserve admitted agent work and local Sessions. Previously downloaded data, prior shell effects and already delivered pushes cannot be recalled.

Start with separate read, agent operation, Request answer, file read, file write and terminal permissions. **Treat agent operation, approval, arbitrary workspace writes and shell access as potentially equivalent to executing code as the OS user.** A shell can also read outside a selected project. These controls prevent accidental delegation and limit API reach. They cannot sandbox an OS account. Require fresh local consent to add those powers, display a persistent desktop indicator and offer an immediate disconnect. Keep provider sign-in, permanent grants, permission escalation, destructive Session administration and device enrollment confirmation out of remote RPC. A stronger isolation promise would require a separate OS security boundary.

### Ordering and synchronization

- Pin host identity and negotiate protocol version and capabilities before state transfer. Old clients with incompatible write semantics must update. Never expose the generic Tauri invoke surface. Generate remote types from Rust and map only permitted operations.
- Use one connection supervisor per host. Create a host subscription independently of the renderer. Send a filtered summary snapshot followed by contiguous stream updates. Couple the last applied cursor to its view. On gaps, a changed epoch or buffer overflow, resnapshot that view and reread live control plus the visible history window. On offline hosts disable writes, retain unsent drafts and never schedule delayed commands. Use capped backoff with jitter. Probe on resume and stop retrying denied credentials.
- Preserve independent selection and drafts. Store a monotonic per-Session read position at the host only after content is displayed. Newer activity stays unread. Use versioned writes and explicit conflict refresh for shared account preferences. Device notification permission and terminal geometry remain local. Keep a revocation tombstone through stale updates and backup recovery.
- Persist a pending intent ID before Send. Bind account, host, device, operation and unchanged request to the engine command ID. Reject changed content under the same ID. Reconcile lost replies against host receipts across process restart, covering the crash between engine commit and gateway response. Reuse the engine's durable transaction or recover by its stable ID. No blind retry of a missing result. Fence Stop by Turn and answers by the still-live Request. Reject stale commands at the host's actual admission boundary.
- Prioritize control over bulk data. Use independent bounded streams with byte credits. Coalesce replaceable state, never terminal input or accepted commands. Test the shared underlying socket under loss even when logical streams are separate.

## Build order and ownership

One integration lead owns delivery of GEN-380, spec reconciliation, combined evidence, independent QA and owner review. The following are proposed path responsibilities. Existing engine and adapter dependency rules remain in force. New directories are proposals. No parallel checkout or assignment is implied.

| Order | Owner and paths | Dependency and exit |
| --- | --- | --- |
| 1. Establish feasibility | Integration lead, disposable transport harness and infrastructure inventory | Record actual Linux connectivity and run the transport comparison below using synthetic traffic. Select one route and document the trust boundary, recurring costs, platform matrix and fallback deployment. No public shell during this test. |
| 2. Agree controls and screens | Product owner and design lead, docs/specs, docs/design and Desktop and PWA previews | Resolve the choices below. Map pairing, access, lost-device handling, host switcher, Session, Requests, diff, terminal, transfers and notification onboarding using [existing surfaces](../design/surfaces.md). Obtain independent design review for new surfaces before visual acceptance. |
| 3. Connect trusted devices | Service owner, proposed services/remote and deployment configuration. Host owner, proposed Rust gateway outside the engine and desktop startup | Implement directory, admission, leases, QR, revocation, version negotiation and a harmless status read. Prove wrong-user denial, logout, rotation, stale backup and an offline host before enabling writes. |
| 4. Share live work | Engine owner, crates/bytebite-code-engine and crates/bytebite-code-contracts. Client owner, apps/desktop, proposed apps/remote and shared UI boundaries | Build a separate subscription and bounded reads. Route local and remote sources separately. Prove simultaneous host, second computer and phone use, shared read position, filtered resync, long history and Git diffs. Keep Tauri-only actions out of shared views. |
| 5. Control work and deliver push | Gateway and client owners with service worker and notification worker | Add Send, Queue where supported, Stop, approval and question handling, then event-driven delivery. Demonstrate lost replies, simultaneous decisions, no duplicate provider work and closed-app push on real phones. |
| 6. Operate terminal and files | Host platform owner, separate PTY and transfer modules. Client owner, terminal and transfer views | Require verified permission and stream controls from steps 3–5. Prove interactive use during transfers, cancellation, recovery, data integrity, revoke and shutdown safety on target platforms. |
| 7. Qualify all thirteen together | Integration lead on the combined build | Run the scenarios below, independent security and work-preservation QA, design comparison, rollback rehearsal and owner trial. Leave the release blocked for any missing capability. |

### Terminal, transfer and push details

**Terminal.** Create a host-owned PTY with explicit workspace, shell, dimensions and terminal ID. Evaluate a portable PTY implementation with Unix PTYs and Windows ConPTY. Give one attached client a renewable input and resize lease. Other viewers must request control. Keep sequenced output and a bounded screen snapshot. On reconnect, restore the screen without replaying query responses or pasting pending input. Display an explicit gap if history was evicted. Show detached processes locally. Propose a 15-minute reconnect window, warn before ending a detached shell and allow the desktop owner to take it over. Include active PTYs and incomplete transfers in the existing close and Quit safeguards. Exercise full-screen alternate buffers, Unicode and mobile key controls. Isolate terminal rendering, disable automatic clipboard and unsafe escape actions, and never load unrelated third-party scripts into that surface. Verify process-tree cleanup after cancellation, revocation, window close and Quit. Never promise that disconnect undoes prior commands.

**Files.** Resolve paths relative to a host-issued workspace handle. Validate at open and commit against traversal, symlinks, Windows junctions, reserved names and root swaps. Use handle-relative file operations where available. Reject unsupported unsafe targets. Stream bounded chunks with a transfer ID, offset, source version and content integrity check. Stage outside executable or watched paths on the same filesystem, enforce quotas and a cleanup deadline, confirm replacement against the original destination version and commit atomically. Resume only after verifying identity, grant, source and offset. A browser may require the user to reselect a file. Test the real iOS save path and an explicit size ceiling. Keep file transfer separate from attaching a file to a message.

**Push.** Register the service worker on a secure origin. On iOS/iPadOS 16.4+ guide the user through Home Screen installation before enrollment and request permission from a button in that installed context. On Android and desktop check support and permission. Keep subscriptions secret, validate their destination before outbound requests and protect the sender's VAPID key. Let host events enqueue only an opaque reference, category and stable deduplication key per device. Use a generic lock-screen message, bounded retry and short expiry. On tap, authenticate, recheck access and fetch current state. Never perform an approval from a notification. Suppress duplicate jobs, remove expired subscriptions and keep an in-app attention list when push is unavailable. Delivery is best effort.

## Decision experiments and release evidence

These are proposed targets to calibrate with the owner, not measured results or permission to run live infrastructure. Use scripted providers and synthetic files. Record first-load bytes, actual route, RTT, losses, reconnect times, CPU, peak and steady memory, egress, queue depth, dropped events and provider invocation counts.

1. **Location and ingress.** Inventory CPU, RAM, storage, upload over time, data cap, DNS, public reachability, CGNAT, ports, power and maintenance windows. Test from an unrelated cellular network. Try the actual reverse proxy, authenticated relay admission, restart, denied endpoints and a sustained socket. Use a reachable VPS if ingress or reliability fails. Select the production ingress only after reviewing cost and trust.
2. **Browser viability.** Compare Iroh WASM with an outbound WSS baseline carrying identical synthetic frames. Test cold open, app update, storage eviction and 30 wake cycles each after 15 seconds and two minutes on an installed iPhone PWA and Android Chrome. Record mobile versions, bundle size, first usable view and p95 resume after the network is available. Target three seconds for warm resync on a healthy route. Reject any implementation that leaks key material, needs an open relay or loses pairing during ordinary restarts. No production WSS path without reviewed end-to-end protection.
3. **Interactive contention.** Run two clients against one host, then 20 viewers with a 50 MiB transfer. Exercise clean Wi-Fi, 150 ms RTT with 1–2% loss, cellular handover and an uplink limited to 20 Mbps. Target p95 echo below 500 ms and Stop admission below one second on the impaired route, excluding provider shutdown. Reduce bulk credits and retest if missed. If relay bandwidth dominates, measure direct WebRTC success and forced TURN before paying for another architecture.
4. **Correctness under failure.** Seed a 100,000-item Session. Verify bounded first-page traffic and stable memory over an hour with a paused reader. Drop the connection before admission, after commit, during Stop and after an answer. Restart each process independently. Require zero duplicate effects, cross-account disclosures, silently lost accepted work or corrupted files. A control-plane outage must not block local use.
5. **Real devices and operations.** Run the complete table with macOS and Windows hosts, installed iOS and Android clients and a second physical computer using Desktop and a browser. Exercise macOS → Windows and Windows → macOS with separate grants. Record version-specific limitations and repeat OS-dependent checks on Linux if promoted to a host. Linux service hosting is a separate concern. Test certificate renewal, push key rotation, database restore, revoked devices and alerting for saturation, redelivery and reconnect storms. Verify redacted logs after every failure.

For implementation, follow [check selection](../testing.md#change-to-check-selection). Choose targeted Rust integration checks for receipt and authorization races, browser checks for client state and native assembled checks for PTYs, files and coupled behavior. Use the [visual workflow](../workflows/ui-parity.md) for approved states. Keep evidence tied to one integrated revision and record unverified platforms. Do not spend provider quota to simulate traffic.

**Rollback.** Ship Remote disabled by default. A local kill switch cuts remote admission and ongoing streams without blocking desktop control. Disable new directory leases and push dispatch centrally during an incident. Expire staging data, reconcile active shells locally, and preserve committed work. Version directory migrations and the client protocol. Rehearse an old cached PWA with a newer host, a service rollback and restoration without reactivating suspended devices.

## Choices before implementation

- Confirm the mobile PWA and desktop host switcher, including iOS Home Screen installation, and the proposed host-online sync boundary. Offline access to historic work would add a replicated encrypted store and a separate deletion policy.
- Confirm the OS-user trust model for full terminal and agent control, fresh local approval for high-impact grants, and the detached shell lifetime. A project sandbox would require an isolation design before exposing the terminal.
- Choose identity provider, hosting region and operating budget after verifying the Linux machine. Approve any third-party processing and hosting commitment separately.

**Next action after authorization:** inventory the Linux network and compare two authenticated synthetic clients over the intended public ingress. Keep application code and real user content out of the experiment until route and trust checks pass.

## Implementation review

- **State:** not reviewed.
- **Last review:** none. Gemini Neon (high) provided design consultation only. No implementation exists in this assignment.
- **Open findings:** not assessed.
