# Remote access

Remote is optional. A **host** is an open ByteBite desktop app with incoming access enabled. A **client** is a browser or another desktop that opens a host. One computer can be both. It appears as a single device with one name. The **gateway** serves the web app, accounts and encrypted relay. It can run on the same Linux machine as a host. An account on the gateway by itself grants no access to that computer.

## Set up and connect

1. On each computer open **Settings → Remote access** and sign in with the same account at the operator’s HTTPS address. The first sign-in can create the account. Store its recovery code separately. Anyone with the code can reset the account. On Linux, unlock a Secret Service keyring first.
2. Name the computer and choose whether it accepts connections. One sign-in covers both directions. Accepting connections stays a separate decision, and ByteBite must be open. **Open ByteBite Code at sign-in** helps a computer you only reach remotely.
3. On a phone scan the code under **Add device**, or open the same address, and sign in. The code holds only the address. Every signed-in device appears in **Your devices**, where any device can rename it.
4. Choose **Connect** beside a computer. The request opens on that computer over any screen. Check that both show the same eight digits and choose **Numbers match, allow** there. Deny anything you did not just ask for. Closing the request without deciding keeps it under **Your devices** until it expires after two minutes. **Choose access…** asks for file or terminal permissions.
5. Every computer that approved the device connects by itself while it is online. Their Sessions form one list, and each card names its computer after the Project. Choose a Session to work on its computer. A new Session starts on the computer named below the composer.
6. On a phone use **Sessions**, **Devices** and **Settings**. The computer filter covers Projects, Activity, **Search** and **Archived**. With all computers visible, results name their computer and open there. The host remains responsible for accepted work after a client leaves.

On a desktop, switching computers keeps your window, tabs, scene, shortcuts, Settings, Dashboard and Extensions. The computer on each Session owns its history, workspace, provider and running work. The model list comes from that computer. Usage and application settings belong to the desktop you are using. Drafts stay on the device where you wrote them, separate for each connection.

Opening a completed Session on one device updates read progress on the host and other devices on the same account. Viewing a list, another computer or a hidden conversation does not count. The **Done** check can remain visible for 30 seconds after reading. **Mark as unread** keeps the reminder until you open the Session again, explicitly mark it read or see new activity.

Signing in never grants access by itself. An account password shows a person your devices and lets them ask, rename or remove. It cannot approve a request.

The host must have a configured provider. A new remote Session starts from a reviewed Session’s project and settings. With session management enabled on an updated host, open the model picker to choose another available host harness or profile, model and effort for the first message. The new harness needs no previous Session of its own. Its permission is limited by both the source Session and the host default. An existing Session keeps its harness. The permission shown in the composer is set on the host. Start the first suitable Session locally. A remote send can use that provider’s allowance. Opening the app, pairing and transport checks require no model calls.

If a new Session cannot use the selected settings, choose another source Session in the project picker. When the host has no usable model list, check **Settings → Providers** on that computer. If a saved model or effort is unavailable, change the selection in the source Session. Select the source again to confirm the settings. The draft stays on your device.

## Permissions and ownership

| Grant | What the client can do |
| --- | --- |
| Read | See Projects, Sessions, archived history, Requests, tool output and changes. Update read progress on active Sessions. Treat these contents as confidential. |
| Operate | Start Sessions, send or queue messages and stop the targeted Turn. Agent tools run with the host’s configured permissions. |
| Manage sessions | With Operate and explicit host consent, rename, pin, mark unread, archive and restore Sessions, fork a supported response, choose a harness or profile for a new Session, select a model and effort, attach files to messages, edit or remove eligible queued messages, resume or steer work, and choose what happens to running subagents when archiving. |
| Respond | Answer pending questions and decide supported one-time approvals. Persistent rules stay local. |
| Import | Review and import compatible provider history in an existing host project. Requires Operate. |
| File read / write | Browse and download, or stage and publish uploads inside a Session workspace. These grants are independent. |
| Terminal | Start a real shell as the logged-in OS user. It can access and delete files outside the project and run programs with the user’s privileges. |

**Manage sessions on this computer** starts off. Select it on the host when approving a request. For a paired device, open **Settings → Remote access → Your devices** on the host, choose **Allow managing sessions…** from that device’s menu, check the box and save. Use **Stop managing sessions…** to withdraw that permission. Update both apps if controls are unavailable. Messages with protected content and queues that cannot be displayed completely may require the host. Provider sign-in, execution permissions and permanent Session deletion stay on the host.

Grant the minimum needed. Remote is for your own trusted devices. Paired peers can see sensitive data even with read-only access. An agent with execution rights, a file replacement or a shell command can have effects that outlive revocation.

- **Lost device.** Choose **Remove device…** on any other device. It ends the device’s sign-in and access everywhere. **Stop its access to this computer** ends only the access to one host. Check **In use from other devices** and end any unwanted shells or transfers. Turning off Remote stops host admission. Signing out removes that installation’s enrollment. Review any already accepted work separately. Account recovery invalidates existing device sign-ins. Each device has to sign in and be approved again.
- **Connection lost.** Its Sessions stay in the list marked Offline, and work never moves to another computer. The other computers stay connected. Reconnection checks the grant, restores a snapshot if changes were missed and reconciles pending sends by their original IDs. Repeat the same action to check delivery without sending the message again. If the host never received it, that attempt is closed against late delivery and the draft stays available. If the host already reserved the ID but cannot confirm the result, check the host before sending again. Queued terminal input is discarded. Reattach explicitly and check the current screen before typing.
- **Fork a Session.** Use **Fork from this response** beside an eligible reply or **Fork session** in the header to continue from the last eligible response. The host keeps the original history and starts a separate branch. If the connection drops before you see the branch, choose Fork again at the same response on the same device to check the original request. If the first message is still waiting for confirmation, retry it from the same draft.
- **Message attachments.** Select, drop or paste files in the composer when the host provider supports them and the device can manage sessions. Draft files stay on the client until Send. Keep the app open until delivery is confirmed. Reloading loses file handles, but checking delivery still uses the original receipt. The limit is 100 files per message, 50 MiB per file and 80 MiB total. File names must fit in 255 UTF-8 bytes and cannot be blank or contain control characters, slashes or backslashes. Provider and image limits also apply. This saves private message attachments on the host. It does not give the device workspace write access. Open previously sent files on the host.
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
keeps 40 UTC days including today, sweeping hourly and at startup. The
packaged online backup excludes these counters.

### Transport

Both peers authenticate over Iroh using pinned endpoint IDs. The per-account relay forwards encrypted streams. It can observe routing identifiers, sizes, timing and addresses. Public HTTPS uses [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel). Its bandwidth limits and availability apply. A same-user Linux host can take a private loopback shortcut to its own relay. Authentication and renewal still use HTTPS. There is no dependency on a public Iroh development relay.

See [Linux gateway operation](../packaging/remote/README.md) for setup and recovery and the [qualification plan](plans/remote-access.md) for outstanding evidence.
