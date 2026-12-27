# Remote access research

2026-12-25 · [GEN-380](https://linear.app/gencberke/issue/GEN-380) · [Delivery and acceptance plan](../plans/remote-access.md)

The first release target includes all thirteen capabilities in the plan. This is a technical proposal. No service was provisioned, no reference application was run and no capacity or interoperability result was measured. Repository observations refer to ByteBite Code at `81df263a`. External links describe the upstream behavior reviewed on this date.

For later implementation results, see [integrated evidence](../plans/remote-access.md#evidence-so-far).

## What actually has to cross the network?

Consider a developer who leaves a Mac running, receives an approval notification on a phone and reviews a patch before answering. The Mac owns the checkout, provider credentials, running processes, history and pending Request. The phone needs an authenticated route, a small current view and the selected patch. Its answer must reach the live Request on that Mac exactly once in effect. If the laptop sleeps, no server copy can answer on its behalf.

The Linux machine can do three separate jobs. The **directory** maps an authenticated account to hosts and devices. **Signaling** introduces two live endpoints. A **relay** forwards bytes when the endpoints need it. A direct connection can bypass the third job while still depending on the first two. Push delivery is a fourth, asynchronous path. An account reset, notification or relay connection alone must never authorize a shell.

## What T3 Code does

The [reference pin](README.md) is `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`. The local checkout had moved to `469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5` (Dec 22). Read both revisions without moving the pin. The [pinned Connect notes](https://github.com/pingdotgg/t3code/blob/bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41/docs/internals/t3-connect.md) and [later Connect notes](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/docs/internals/06_t3-connect.md) agree on the ordinary data path. The following details use the later checkout unless marked.

| Boundary | Evidence and consequence |
| --- | --- |
| Discovery | [Remote architecture](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/docs/internals/05_remote.md) separates persistent environment identity from LAN, Tailscale, SSH and Connect addresses. An address is a route hint. Two clones of one Git repository can have entirely different Sessions. |
| Enrollment | [Setup](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/docs/operations/02_connect-setup.md) uses Clerk and a relay deployment. [ManagedEndpointRuntime](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/apps/server/src/cloud/ManagedEndpointRuntime.ts) supervises cloudflared, including network changes and stalled connectors. A DNS reservation, running tunnel and account link have different lifetimes. |
| Bootstrap | [EnvironmentConnector](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/infra/relay/src/environments/EnvironmentConnector.ts#L436-L556) signs the request and verifies the returned proof. [CloudLink](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/apps/server/src/cloud/CloudLink.ts#L1759-L1855) checks the proof and replay state, then issues a one-use credential bound to the client's proof key. The client redeems it at the host. Host approval of new keys is configurable. |
| Traffic | The client sends HTTP and WebSocket traffic to the tunnel hostname. Cloudflare remains on that path even though the T3 relay Worker steps out. This is neither direct peer networking nor a claim of secrecy from the TLS terminator. Webhook forwarding and optional offline holding are separate features. |
| Authority | [Environment auth](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/docs/internals/04_environment-auth.md) checks operation scopes after connection. Connect sessions last an hour and require a fresh broker exchange. Direct pairings have a different renewal path. A valid account is insufficient for a host operation. |
| Recovery | [Connection runtime](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/docs/internals/09_connection-runtime.md) uses one retry owner per environment, an active probe after wake, bounded history and cursor updates tied to applied state. Subscriptions return after reconnect. Mutation recovery belongs to each operation. |
| Terminal | [Pinned terminal notes](https://github.com/pingdotgg/t3code/blob/bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41/docs/internals/terminal-runtime.md) cap history at 5,000 lines and 8 MiB. The [later manager](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/apps/server/src/terminal/Manager.ts#L342-L570) tracks sequences, viewers and bounded snapshots. Replaying screen output and resending keystrokes have very different risks. |
| Push | [APNs deliveries](https://github.com/pingdotgg/t3code/blob/469edb64a75b34db14b1e6b7ea8bbdaa79bf76e5/infra/relay/src/agentActivity/ApnsDeliveries.ts) handles native Apple notifications and activity updates. A browser client needs its own delivery test. |

T3 demonstrates why a host remains authoritative. Its managed tunnel fleet, account provider and mobile delivery stack are separable choices. A tailnet remains useful for a private diagnostic baseline, but requiring every invitee to administer a VPN changes onboarding. Provider-specific remote clients would also split the Session, queue and Request experience.

## Keeping a view while reconnecting

On 2026-12-27 we also reviewed [Pi Roam](https://pi.dev/roam) at `295ba95e`. Its [held value](https://github.com/earendil-works/pi/blob/295ba95efc37a1096fe9aea1f6ee518447968008/apps/roam/src/api/v1/web/held.ts#L34-L49) preserves the last projection while the connection recovers. Its [reference store](https://github.com/earendil-works/pi/blob/295ba95efc37a1096fe9aea1f6ee518447968008/apps/roam/src/api/v1/web/held-store.ts#L1-L40) shares subscriptions and treats visibility separately. These patterns allow the screen to stay mounted. They do not guarantee that a full snapshot never crosses the wire.

ByteBite resumes from the last applied cursor of the same authorized device and shares simultaneous history reads only at identical positions. Each pane still owns its draft, visibility and decision to mark a revision read. A changed grant invalidates the view. Following the [performance notes](https://github.com/earendil-works/pi/blob/295ba95efc37a1096fe9aea1f6ee518447968008/apps/roam/docs/performance.md), the regression tests count requests as well as checking the visible result. We did not adopt another transport or a subscription cache.

## Where ByteBite already helps and where it would break

| Source inspected | Finding | Implication |
| --- | --- | --- |
| [Engine](../../crates/bytebite-code-engine/src/lib.rs), Engine::subscribe and [Tauri connect](../../apps/desktop/src-tauri/src/main.rs) | Engine snapshots and subscription creation share a lock. Tauri replaces and aborts a previous renderer forwarder. | Give the gateway a separate engine subscription. Disconnecting a phone must never remove desktop events. Bound every reader independently. |
| [Engine connection](../../apps/desktop/src/real-source/engine-connection.ts) and [control reads](../../crates/bytebite-code-engine/src/history_live.rs) | The UI detects sequence gaps. Current control and paged history are separate. SelectSession also clears unread and changes selection in the engine. | Open a Session remotely by ID. Keep viewport, selection and drafts private to each client. Filtering events creates gaps, so give each filtered stream its own sequence and snapshot boundary. |
| [Commands](../../crates/bytebite-code-contracts/src/lib.rs) and [lifecycle](../specs/session-lifecycle.md) | SendMessage takes a Session ID and text. Interrupt targets a Turn. AnswerRequest and AnswerQuestion target a live Request. The engine can return a durable receipt for a repeated accepted command. | Expose a narrow typed command set. Bind IDs to the authenticated device and immutable intent. Never forward arbitrary Tauri commands. Validate a stale operation at admission, including after async preparation. |
| [Workspace Changes](../specs/workspace-changes.md), [Turn changes](../specs/turn-changes.md), [files](../specs/workspace-files.md) and [attachments](../specs/message-attachments.md) | Current Git state can include external edits. Checkpoint attribution, file preview and composer preparation have separate semantics. | Preserve staged and unstaged layers. A workspace download needs a binary stream and a fresh binding check. A viewer or attachment preview cannot serve as a general transfer protocol. |
| [Window close](../specs/window-close-and-quit.md) and [notifications](../specs/notifications.md) | The application can already continue hidden. Desktop attention decisions depend on focus and local settings. | Start with the existing process. Publish remote attention from authoritative state independently of desktop visibility. Explicit Quit, sleep and termination still interrupt reachability. |

A critical test is a large transfer on one phone while a second device answers a Request and the desktop presses Stop. A slow reader must not hold the engine lock, monopolize a shared queue or turn a temporary disconnect into another provider invocation.

## Choosing a route for an invite-only population

**Recommendation:** plan capacity for a full relay over outbound secure WebSockets on port 443. Prototype Iroh's existing authenticated, encrypted streams over a private relay first. Compare with a lightweight WSS baseline. If mobile startup or transfer fairness fails the gates, evaluate WSS with a maintained end-to-end security layer. Revisit WebRTC with TURN if bandwidth is the limiting factor. Choose one production transport. Do not maintain three reconnect loops.

| Candidate | Why it fits | Cost or disqualifier |
| --- | --- | --- |
| Iroh in Rust and browser WASM, private relay | The [browser echo](https://github.com/n0-computer/iroh-examples/tree/main/browser-echo) demonstrates browser to native transport. [Endpoint identity](https://docs.rs/crate/iroh/latest/source/README.md) supports authenticated end-to-end streams through an untrusted forwarder. [Custom relay maps](https://docs.rs/iroh/latest/iroh/endpoint/enum.RelayMode.html) and [relay access control](https://github.com/n0-computer/iroh/blob/8c8b4be4f95fda1309dbd78e74f050322cac2b6f/iroh-relay/README.md) permit a private deployment. | The [browser example's networking constraint](https://github.com/n0-computer/iroh-esp32-examples/tree/main/wasm-gui) means budgeting all browser traffic through the relay. Demonstrate a compatible release pair, browser memory, key lifetime, worker packaging and no default external discovery before selection. |
| Custom reverse WSS | Two outbound sockets and a bounded connection registry work through many HTTPS deployments. Useful as a latency and throughput baseline. | TLS to the relay exposes plaintext there. A production choice requires a maintained end-to-end protocol implementation and independent review. The [browser API](https://developer.mozilla.org/en-US/docs/Web/API/WebSocket) has no receive backpressure. Avoid a bespoke cryptographic protocol. |
| WebRTC data channels with coturn | [Data channels](https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API/Using_data_channels) can connect browsers directly and protect data with DTLS. Valuable if file traffic saturates the relay. | Authenticate peer fingerprints independently of signaling per [RFC 8827](https://www.rfc-editor.org/rfc/rfc8827.html). Operate signaling, ICE recovery and a [reachable TURN allocation range](https://github.com/coturn/coturn/blob/master/examples/etc/turnserver.conf). Measure direct rates on real mobile networks and force relayed tests. Public HTTP ingress alone does not provide TURN. |
| Managed per-host tunnels | Close to T3, conventional HTTP and WebSocket clients, no inbound user port. | Requires managing hostnames, credentials, cleanup and abuse per host. Ordinary TLS termination changes who can see the content. Compare actual commercial terms and data handling before adoption. |

The Gemini Neon (high) consultation favored outbound WSS with end-to-end protection, a central directory and host grants over a TURN-first deployment. Gemini ranked a minimal WSS bridge first for lower browser overhead. The recommendation here prioritizes testing an existing encrypted relay protocol before building that bridge, because the bridge would also need a reviewed end-to-end security layer. No assumption about a fixed iOS suspension deadline or a typical TURN success rate enters the plan.

### Linux feasibility

1. **Directly reachable Linux.** Terminate public HTTPS for the directory and WebSocket upgrades on separate hostnames. Keep database, relay authorization and metrics private. Hosts and phones initiate outbound connections. No public listener on developer machines.
2. **Home NAT with forwarding.** Verify DNS updates, router forwarding, firewall, certificate renewal, restarts and reachability from cellular data. A successful LAN test proves none of these. Check IPv4-only clients as well.
3. **CGNAT or no inbound access.** Test one outbound [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/) to the Linux ingress for HTTPS and WebSockets, or move the public relay to a small reachable VPS. Verify native and WASM upgrades through the actual proxy. [WebSockets may be disconnected](https://developers.cloudflare.com/network/websockets/) during edge changes. Measure again and review transfer terms. A tunnel cannot fix poor uplink, power outages or a sleeping host.

Operate the directory, push worker and relay as separate unprivileged processes on one machine. One small transactional database can hold control metadata and the push outbox. For one writer, start by testing SQLite with bounded transactions and encrypted off-machine backups. Relay packets and terminal scrollback never enter that database. Test a restore with all remote grants suspended until reconciled with hosts. Separate the static PWA publishing credentials and origin from the relay. A compromised origin can deliver JavaScript that reads plaintext or uses browser credentials. End-to-end transport does not solve that threat.

The upstream [relay client source](https://github.com/n0-computer/iroh/blob/8c8b4be4f95fda1309dbd78e74f050322cac2b6f/iroh-relay/src/client.rs#L251-L262) can put optional WASM tokens in the upgrade query. Prefer authenticated endpoint-ID authorization by a private callout with a short pending enrollment record. Deny unregistered users by default. Disable URI query logging at every hop. Never ship a shared relay secret to the browser. Test revocation of an already open connection separately from denial of a new one.

### Capacity is an experiment

For a single relay with one external ingress and egress per delivered byte, budget **outbound Mbps = 8 × sum of delivered bytes per second / 1,000,000**. Ingress is approximately the same. Include both application directions in the sum. Count every viewer separately. Wire overhead, retries, updates and push are extra. Sample assumptions use decimal units.

| Workload | Relay outbound | Effect |
| --- | ---: | --- |
| 20 live viewers × 10 kB/s | 1.6 Mbps | 720 MB per hour, or 43.2 GB over 60 hours |
| 10 phones each open 2 MB over 5 seconds | 32 Mbps | A small initial page matters more than idle socket count |
| Two 50 MB downloads completed in 20 seconds | 40 Mbps | A 20 Mbps uplink takes at least 40 seconds for both before other traffic |
| 20 viewers plus those two downloads | 41.6 Mbps | At a proposed 70% utilization ceiling, provision about 60 Mbps of measured sustained upload |

Throttle bulk streams per account and globally. Give Stop, approvals and heartbeats priority, then interactive input and visible output. Pause transfers before dropping control. Split large messages, cap unacknowledged bytes and expire slow readers. Measure memory as connection state plus bounded per-stream queues, alongside CPU, descriptors, uplink, network transfer limits and lock contention. No machine rating follows from user count alone.

## Supporting sources for the plan

- [OAuth security best practice](https://www.rfc-editor.org/rfc/rfc9700.html) for authorization code flow, redirect checks and PKCE. Use an existing identity implementation.
- [WebKit's iOS Web Push requirements](https://webkit.org/blog/13878/web-push-for-web-apps-on-ios-and-ipados/) and [Push API](https://developer.mozilla.org/en-US/docs/Web/API/Push_API) for installation, user gesture and subscription secrecy. Self-hosting the sender still depends on browser push services.
- [WebSocket controls](https://cheatsheetseries.owasp.org/cheatsheets/WebSocket_Security_Cheat_Sheet.html), [file upload guidance](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) and [xterm.js security](https://xtermjs.org/docs/guides/security/) for origin checks, bounded inputs, terminal isolation and safe logging.
