/**
 * Declarative domain and holistic-journey test manifest for ByteBite Code.
 *
 * WHY THIS FILE EXISTS
 * Every product domain in ByteBite Code spans multiple verification layers (pure app
 * state, React components, Rust engine/adapters, real Tauri WebKit acceptance,
 * and release-build performance matrices). This manifest maps every domain and
 * every holistic end-to-end user journey in ONE maintainable place so:
 *   - Any single domain can be verified on its own:
 *       pnpm test:suite --domain workspace-files
 *       pnpm test:suite --domain workspace-files --native
 *   - Multiple domains or tags can be verified together:
 *       pnpm test:suite --tag daily-driver
 *       pnpm test:suite --all
 *   - Real holistic multi-domain user flows run inside the real desktop app:
 *       pnpm test:suite --journey daily-driver --native
 *
 * ANTI-MANIPULATION & TRUTHFUL EVIDENCE RULES
 * 1. Every entry declares an explicit `evidenceTier` (or inherits its layer's
 *    tier). Unit tests, fake adapters (`native-test-adapter`), scripted protocol
 *    peers (`native-scripted-provider`), and live installed CLIs
 *    (`native-live-provider`) are NEVER conflated in reports.
 * 2. Window-opening suites (`native`, `measure`) NEVER run silently: they
 *    require explicit `--native` / `--measure` opt-in (D-48).
 * 3. `tests/tooling/test-suite.test.mjs` and `pnpm test:suite --audit` enforce
 *    zero drift: every listed file must exist on disk, every tracked test file
 *    under `tests/app/`, `apps/desktop/tests/`, and `tests/tooling/` must be
 *    registered in a domain, and holistic step modules are checked against
 *    forbidden test-manipulation shortcuts (e.g. mutating internal stores or
 *    swallowing runtime errors).
 *
 * HOW TO MAINTAIN WHEN FEATURES ARE ADDED, CHANGED, OR REMOVED
 * - Adding a feature inside an existing domain:
 *     Add its new test file(s) to that domain's `appTests`, `componentTests`,
 *     `engineSuites`, `nativeCases`, or `measureCases`.
 * - Adding a brand-new domain:
 *     Append a new object to `DOMAINS` below with a unique kebab-case `id`,
 *     `title`, `spec`, `tags`, and its test entries.
 * - Retiring a feature or domain:
 *     Remove its entries (or set `enabled: false` with a clear `disabledReason`
 *     comment during transition). Run `pnpm test:suite --audit` to verify no
 *     broken references or orphan tests remain.
 * - Adding a holistic user journey:
 *     Compose realistic user-action steps from `tests/native/steps/*.mjs` in a
 *     new `tests/native/holistic-<name>.mjs` file and register it in
 *     `HOLISTIC_JOURNEYS` below.
 */

export const EVIDENCE_TIERS = {
  logic: {
    label: 'App logic (Node, scripted engine connection)',
    opensWindow: false,
    realApp: false,
    realProvider: false
  },
  component: {
    label: 'UI component (JSDOM + React)',
    opensWindow: false,
    realApp: false,
    realProvider: false
  },
  tooling: {
    label: 'Tooling & architecture boundary check',
    opensWindow: false,
    realApp: false,
    realProvider: false
  },
  engine: {
    label: 'Real Rust engine, SQLite & adapter integration',
    opensWindow: false,
    realApp: false,
    realProvider: false
  },
  'native-fixture-ui': {
    label: 'Real Tauri WebKit window over deterministic UI fixtures',
    opensWindow: true,
    realApp: true,
    realProvider: false
  },
  'native-test-adapter': {
    label: 'Real Tauri WebKit + engine with test-support fake provider (NOT product-adapter evidence)',
    opensWindow: true,
    realApp: true,
    realProvider: false
  },
  'native-scripted-provider': {
    label: 'Real Tauri WebKit + Rust engine + SQLite + real provider protocol over scripted peer',
    opensWindow: true,
    realApp: true,
    realProvider: false
  },
  'native-live-provider': {
    label: 'Real Tauri WebKit + Rust engine + SQLite + live installed provider CLI',
    opensWindow: true,
    realApp: true,
    realProvider: true
  },
  'native-measure': {
    label: 'Staged release measurement build telemetry (performance, not behavior acceptance)',
    opensWindow: true,
    realApp: true,
    realProvider: false
  }
}

/**
 * Complete registry of product domains.
 * Order follows the user's mental model: core sessions -> chat & composer ->
 * providers -> approvals & background work -> workspace panels -> settings & usage -> tooling.
 */
export const DOMAINS = [
  {
    id: 'session-lifecycle',
    title: 'Session Lifecycle, Continuation & Projects',
    spec: 'docs/specs/session-lifecycle.md',
    description:
      'Multi-session orchestration, sidebar navigation, tabs, managed project workspaces, and restart/continuation recovery.',
    tags: ['core', 'daily-driver', 'sessions'],
    appTests: [
      'tests/app/session-control-state.test.mjs',
      'tests/app/side-chats.test.mjs',
      'tests/app/session-list-publication.test.mjs',
      'tests/app/session-archive-source.test.mjs',
      'tests/app/navigation-history.test.mjs',
      'tests/app/real-work-control-source.test.mjs',
      'tests/app/draft-project-model.test.mjs'
    ],
    componentTests: [
      'apps/desktop/tests/session-search.test.tsx',
      'apps/desktop/tests/palette-commands.test.tsx',
      'apps/desktop/tests/shortcut-macos.test.tsx',
      'apps/desktop/tests/linux-desktop.test.tsx',
      'apps/desktop/tests/session-row-state.test.tsx',
      'apps/desktop/tests/model-labels.test.tsx',
      'apps/desktop/tests/session-screen-render.test.tsx',
      'apps/desktop/tests/navigation-history.test.tsx',
      'apps/desktop/tests/session-sidebar.test.tsx',
      'apps/desktop/tests/activity-view.test.tsx',
      'apps/desktop/tests/session-checkouts.test.tsx',
      'apps/desktop/tests/sidebar-view-preferences.test.tsx',
      'apps/desktop/tests/session-archive.test.tsx',
      'apps/desktop/tests/local-history.test.tsx',
      'apps/desktop/tests/delegated-archive.test.tsx',
      'apps/desktop/tests/session-tabs.test.tsx',
      'apps/desktop/tests/session-working-after-write-failure.test.tsx',
      'apps/desktop/tests/new-session-launch.test.tsx',
      'apps/desktop/tests/scene-backdrop-stage.test.tsx',
      'apps/desktop/tests/custom-scenes.test.tsx',
      'apps/desktop/tests/scene-files.test.tsx',
      'apps/desktop/tests/restart-countdown.test.tsx',
      'apps/desktop/tests/limit-recovery.test.tsx',
      'apps/desktop/tests/window-close.test.tsx'
    ],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-engine::bytebite_code_engine',
      'bytebite-code-codex::external_sessions',
      'bytebite-code-engine::admission_races',
      'bytebite-code-engine::process_lifecycle',
      'bytebite-code-engine::restart_continuation',
      'bytebite-code-engine::limit_recovery',
      'bytebite-code-engine::runtime_shutdown',
      'bytebite-code-engine::stop_answer_permits',
      'bytebite-code-engine::managed_workspaces',
      'bytebite-code-engine::default_runtime_mode',
      'bytebite-code-engine::followup_preflight',
      'bytebite-code-engine::live_work'
    ],
    nativeCases: [
      {
        id: 'foundation',
        args: ['--foundation'],
        evidenceTier: 'native-scripted-provider',
        description: 'Multi-session isolation, switching, and host-loss recovery (N1-N5, N7)'
      },
      {
        id: 'continuation',
        args: ['--continuation'],
        evidenceTier: 'native-scripted-provider',
        description: 'Fresh-runtime resume and ownership recovery across restarts (T1-T8)'
      },
      {
        id: 'projects',
        args: ['--projects'],
        evidenceTier: 'native-scripted-provider',
        description: 'Project organization, managed worktrees, and store migrations (PJ1-PJ6)'
      },
      {
        id: 'restart-continuation',
        args: ['--ui-parity', '--case', 'restart-continuation'],
        evidenceTier: 'native-scripted-provider',
        description: 'Restart recovery offer banner and follow-up flow'
      },
      {
        id: 'agent-sender',
        args: ['--ui-parity', '--case', 'agent-sender'],
        evidenceTier: 'native-scripted-provider',
        description: 'A queued agent message names its sender and reaches the recipient once after Stop and restart'
      },
      {
        id: 'delegation-limit',
        args: ['--ui-parity', '--case', 'delegation-limit'],
        evidenceTier: 'native-scripted-provider',
        description: 'A limited child result keeps its line and retries once on Resume after restart (GEN-313)'
      },
      {
        id: 'limit-recovery',
        args: ['--ui-parity', '--case', 'limit-recovery'],
        evidenceTier: 'native-scripted-provider',
        description: 'A usage-limit stop resumed at the reported reset and by Resume (GEN-72)'
      },
      {
        id: 'm2-parity',
        args: ['--ui-parity', '--case', 'm2-parity'],
        evidenceTier: 'native-scripted-provider',
        description: 'Activity view and Session archive and restore beside their fixtures (GEN-77, GEN-45)'
      },
      {
        id: 'window-commands',
        args: ['--ui-parity', '--case', 'window-commands'],
        evidenceTier: 'native-scripted-provider',
        description: 'Palette actions, the next waiting Session, tab keys, recall and Undo after archive (GEN-348)'
      },
      {
        id: 'window-layout',
        args: ['--codex', '--case', 'C7-window-layout'],
        evidenceTier: 'native-scripted-provider',
        description: 'Window frame, sidebar visibility and preferred panel widths survive relaunch'
      },
      {
        id: 'window-close',
        args: ['--codex', '--case', process.platform === 'win32' ? 'C7-minimize' : 'C7-window-close'],
        evidenceTier: 'native-scripted-provider',
        description:
          process.platform === 'win32'
            ? 'Minimizing and restoring the main window keeps the same Turn running'
            : 'Closing the last window keeps a working Turn running; Dock reopen, then Dock-style Quit'
      },
      {
        id: 'window-close-confirm',
        args: ['--codex', '--case', 'C7-window-close-confirm'],
        evidenceTier: 'native-scripted-provider',
        description: 'With Keep sessions running off, a close during live work asks; Cancel keeps work, Quit shuts down'
      },
      {
        id: 'titles',
        args: ['--ui-parity', '--case', 'titles'],
        evidenceTier: 'native-scripted-provider',
        description: 'Automatic session title generation'
      },
      {
        id: 'continuation-live',
        args: ['--continuation', '--live'],
        evidenceTier: 'native-live-provider',
        live: true,
        description: 'Live installed provider continuation across restarts (LT1-LT2)'
      }
    ],
    measureCases: ['sidebar-40', 'sidebar-80'],
    enabled: true
  },

  {
    id: 'notifications',
    title: 'Native Session Notifications',
    spec: 'docs/specs/notifications.md',
    description:
      'Native notifications while the app is in the background: the gate over Session changes, the Notifications page, permission, the Dock badge and opening a clicked Session.',
    tags: ['sessions', 'settings'],
    appTests: ['tests/app/session-notifications.test.mjs'],
    componentTests: ['apps/desktop/tests/notification-settings.test.tsx'],
    toolingTests: [],
    engineSuites: [],
    nativeCases: [
      {
        id: 'notify-completed',
        args: ['--codex', '--case', 'C8-notify-completed'],
        evidenceTier: 'native-scripted-provider',
        description:
          'A Turn completing with the window closed records one notification; the Dock reopen clears it and the badge'
      },
      {
        id: 'notify-approval',
        args: ['--codex', '--case', 'C8-notify-approval'],
        evidenceTier: 'native-scripted-provider',
        description:
          'An approval with the window closed records Approval needed; a click opens that Session and clears it'
      }
    ],
    measureCases: [],
    enabled: true
  },
  {
    id: 'streaming-and-history',
    title: 'Streaming Replies, Paged History & Durability',
    spec: 'docs/specs/durable-history.md',
    description:
      'Incremental Markdown streaming, paced reveal, bounded paged history reads, scroll anchoring, and SQLite durability.',
    tags: ['core', 'daily-driver', 'history', 'performance'],
    appTests: [
      'tests/app/history-diff-parser.test.mjs',
      'tests/app/history-page-state.test.mjs',
      'tests/app/history-text-residency.test.mjs',
      'tests/app/history-text-state.test.mjs',
      'tests/app/history-window.test.mjs',
      'tests/app/paged-history-recovery.test.mjs',
      'tests/app/paged-session-selection.test.mjs',
      'tests/app/session-history-recovery.test.mjs',
      'tests/app/session-history-state.test.mjs',
      'tests/app/renderer-batch.test.mjs'
    ],
    componentTests: [
      'apps/desktop/tests/chat-page.test.tsx',
      'apps/desktop/tests/chat-audio.test.tsx',
      'apps/desktop/tests/chat-markdown-blocks.test.tsx',
      'apps/desktop/tests/chat-markdown-stream-cost.test.tsx',
      'apps/desktop/tests/chat-code-visuals.test.tsx',
      'apps/desktop/tests/chat-table.test.tsx',
      'apps/desktop/tests/chat-visual.test.tsx',
      'apps/desktop/tests/reply-quote.test.tsx',
      'apps/desktop/tests/chat-workspace-image.test.tsx',
      'apps/desktop/tests/command-output.test.tsx',
      'apps/desktop/tests/history-child-work.test.tsx',
      'apps/desktop/tests/delegated-child.test.tsx',
      'apps/desktop/tests/history-latest-viewport.test.tsx',
      'apps/desktop/tests/history-nested-follow.test.tsx',
      'apps/desktop/tests/history-steer-message.test.tsx',
      'apps/desktop/tests/history-stream-render.test.tsx',
      'apps/desktop/tests/history-text-remount.test.tsx',
      'apps/desktop/tests/history-tool-run.test.tsx',
      'apps/desktop/tests/history-top-edge.test.tsx',
      'apps/desktop/tests/history-turn-navigator.test.tsx',
      'apps/desktop/tests/history-turn-settlement.test.tsx',
      'apps/desktop/tests/paced-text.test.tsx',
      'apps/desktop/tests/reply-paragraph-layout.test.tsx',
      'apps/desktop/tests/running-command-row.test.tsx',
      'apps/desktop/tests/session-send-returns-latest.test.tsx',
      'apps/desktop/tests/tool-run-summary.test.tsx'
    ],
    toolingTests: [],
    engineSuites: ['bytebite-code-engine::measurement_store', 'bytebite-code-engine::measurement'],
    nativeCases: [
      {
        id: 'covered-replacement',
        args: ['--ui-parity', '--case', 'covered-replacement'],
        evidenceTier: 'native-scripted-provider',
        description: 'Dismiss Settings during a delayed final reply read, then copy the authoritative Markdown'
      },
      {
        id: 'history',
        args: ['--history'],
        evidenceTier: 'native-scripted-provider',
        description: 'Durable SQLite history, crash recovery, and transactions (H1-H5)'
      },
      {
        id: 'paged-history',
        args: ['--paged-history'],
        evidenceTier: 'native-scripted-provider',
        description: 'Bounded paged history reads, retry, and scroll residency (PH1-PH9)'
      },
      {
        id: 'history-live',
        args: ['--history', '--live'],
        evidenceTier: 'native-live-provider',
        live: true,
        description: 'Live provider durable history verification (H6)'
      }
    ],
    measureCases: ['short-reply-off', 'short-reply-40', 'memory-large-output'],
    enabled: true
  },

  {
    id: 'composer-and-queue',
    title: 'Composer, Queued Messages & Work Modes',
    spec: 'docs/specs/queued-messages-draft.md',
    description:
      'Prompt composer, harness/model pickers, FIFO queued follow-ups, automatic hold/resume, steering, and work modes.',
    tags: ['core', 'daily-driver', 'composer'],
    appTests: [
      'tests/app/composer-flow.test.mjs',
      'tests/app/composer-skills.test.mjs',
      'tests/app/composer-retry.test.mjs',
      'tests/app/composer-targets.test.mjs',
      'tests/app/composer-waits.test.mjs',
      'tests/app/provider-composer-blocks.test.mjs',
      'tests/app/real-queue-connection.test.mjs',
      'tests/app/real-queue-controller.test.mjs'
    ],
    componentTests: [
      'apps/desktop/tests/composer-pending-send.test.tsx',
      'apps/desktop/tests/composer-receipts.test.tsx',
      'apps/desktop/tests/composer-working.test.tsx',
      'apps/desktop/tests/queue-tray.test.tsx',
      'apps/desktop/tests/work-control-mapping.test.tsx',
      'apps/desktop/tests/compaction.test.tsx',
      'apps/desktop/tests/composer-caret-keys.test.tsx',
      'apps/desktop/tests/slash-menu.test.tsx',
      'apps/desktop/tests/harness-rail.test.tsx'
    ],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-queue::bytebite_code_queue',
      'bytebite-code-engine::queue_questions',
      'bytebite-code-engine::queue_start_admission',
      'bytebite-code-engine::model_memory'
    ],
    nativeCases: [
      {
        id: 'work-modes',
        args: ['--work-modes'],
        evidenceTier: 'native-scripted-provider',
        description: 'Work modes across Codex and Claude (WM-Codex, WM-Claude)'
      },
      {
        id: 'composer-design',
        args: ['--ui-parity', '--case', 'composer-design'],
        evidenceTier: 'native-scripted-provider',
        description: 'Composer controls, layout, and send interactions'
      },
      {
        id: 'queue',
        args: ['--ui-parity', '--case', 'queue'],
        evidenceTier: 'native-scripted-provider',
        description: 'FIFO queued messages and Codex default steering'
      },
      {
        id: 'queue-recovery',
        args: ['--ui-parity', '--case', 'queue-recovery'],
        evidenceTier: 'native-scripted-provider',
        description: 'Automatic hold and Resume recovery across restart'
      },
      {
        id: 'queue-during-stop',
        args: ['--ui-parity', '--case', 'queue-during-stop'],
        evidenceTier: 'native-scripted-provider',
        description: 'Hold the first message queued during Stop across restart until explicit Resume'
      },
      {
        id: 'concurrent-session-controls',
        args: ['--ui-parity', '--case', 'concurrent-session-controls'],
        evidenceTier: 'native-scripted-provider',
        description: 'Answer and Stop during a pending history read with isolated queued work and Steer failure'
      },
      {
        id: 'work-modes-live',
        args: ['--work-modes', '--live'],
        evidenceTier: 'native-live-provider',
        live: true,
        description: 'Live provider work modes (WML-Codex, WML-Claude)'
      },
      {
        id: 'skeleton-a2',
        args: ['--case', 'A2'],
        evidenceTier: 'native-test-adapter',
        description: 'Delayed-interrupt walking skeleton on test-support fake provider'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'attachments',
    title: 'Message Attachments',
    spec: 'docs/specs/message-attachments.md',
    description: 'Picking, dropping, pasting, preparing, previewing, and persisting image/file message attachments.',
    tags: ['composer', 'attachments'],
    appTests: ['tests/app/attachment-send-fences.test.mjs', 'tests/app/real-attachment-source.test.mjs'],
    componentTests: ['apps/desktop/tests/composer-drop-owner.test.tsx', 'apps/desktop/tests/window-capture.test.tsx'],
    toolingTests: [],
    engineSuites: ['bytebite-code-engine::message_attachments'],
    nativeCases: [
      {
        id: 'attachments',
        args: ['--ui-parity', '--case', 'attachments'],
        evidenceTier: 'native-scripted-provider',
        description: 'Attachment preparation, previews, and durable history ownership'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'providers-codex',
    title: 'Codex Provider Adapter & Registry',
    spec: 'docs/specs/codex.md',
    description:
      'Codex binary discovery, passive readiness checks, shared runtime host lifetime (D-64), updates, and protocol handling.',
    tags: ['providers', 'codex', 'daily-driver'],
    appTests: ['tests/app/real-provider-source.test.mjs', 'tests/app/provider-update-requests.test.mjs'],
    componentTests: [
      'apps/desktop/tests/provider-account-sign-in.test.tsx',
      'apps/desktop/tests/provider-guidance.test.tsx',
      'apps/desktop/tests/provider-update-notices.test.tsx',
      'apps/desktop/tests/app-updates.test.tsx'
    ],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-codex::bytebite_code_codex',
      'bytebite-code-codex::admission_checks',
      'bytebite-code-codex::approval_lifecycle',
      'bytebite-code-codex::automatic_checks',
      'bytebite-code-codex::crash_diagnostics',
      'bytebite-code-codex::discovery_lifecycle',
      'bytebite-code-codex::finder_path',
      'bytebite-code-codex::measurement',
      'bytebite-code-codex::question_lifecycle',
      'bytebite-code-codex::runtime_ownership',
      'bytebite-code-codex::sign_in',
      'bytebite-code-codex::work_modes',
      'bytebite-code-codex::limit_recovery',
      'bytebite-code-engine::provider_checks',
      'bytebite-code-engine::provider_registry',
      'bytebite-code-engine::provider_sign_in',
      'bytebite-code-engine::provider_updates',
      'bytebite-code-engine::update_gate'
    ],
    nativeCases: [
      {
        id: 'codex-deterministic',
        args: ['--codex'],
        evidenceTier: 'native-scripted-provider',
        description: 'Deterministic Codex setup, streaming, approvals, teardown, and failure cases (C1-C6)'
      },
      {
        id: 'provider-checks',
        args: ['--ui-parity', '--case', 'provider-checks'],
        evidenceTier: 'native-scripted-provider',
        description: 'Passive startup/workspace provider readiness checks'
      },
      {
        id: 'provider-profiles',
        args: ['--ui-parity', '--case', 'provider-profiles'],
        evidenceTier: 'native-scripted-provider',
        description: 'Built-in and named provider instance profiles'
      },
      {
        id: 'provider-updates',
        args: ['--ui-parity', '--case', 'provider-updates'],
        evidenceTier: 'native-scripted-provider',
        description: 'Provider update detection and status indicator'
      },
      {
        id: 'codex-live',
        args: ['--live'],
        evidenceTier: 'native-live-provider',
        live: true,
        description: 'Live installed Codex CLI acceptance suite (L1-L4)'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'providers-claude',
    title: 'Claude Code Provider Adapter',
    spec: 'docs/specs/claude-code.md',
    description:
      'Claude Code stream-JSON protocol, stdio approvals, mode restrictions, background continuation, and sign-in.',
    tags: ['providers', 'claude'],
    appTests: ['tests/app/claude-proxy.test.mjs'],
    componentTests: [],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-claude::bytebite_code_claude',
      'bytebite-code-claude::engine_sessions',
      'bytebite-code-claude::process',
      'bytebite-code-claude::limit_recovery',
      'bytebite-code-claude::sign_in',
      'bytebite-code-provider-test-support::claude_peer'
    ],
    nativeCases: [
      {
        id: 'claude-scripted',
        args: ['--claude'],
        evidenceTier: 'native-scripted-provider',
        description: 'Deterministic Claude Code stream-JSON suite (CS1-CS10)'
      },
      {
        id: 'claude-live',
        args: ['--claude', '--live'],
        evidenceTier: 'native-live-provider',
        live: true,
        description: 'Live installed Claude Code CLI acceptance suite (CL1-CL7)'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'providers-opencode',
    title: 'OpenCode Provider Adapter',
    spec: 'docs/specs/opencode.md',
    description:
      'OpenCode checks (version, models without a conversation, executable search) and Turns over ACP: launch rules per mode, approvals, questions, withdrawn requests, Stop and resume (GEN-302).',
    tags: ['providers', 'opencode'],
    appTests: [],
    componentTests: [],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-opencode::bytebite_code_opencode',
      'bytebite-code-opencode::process',
      'bytebite-code-opencode::engine_sessions'
    ],
    nativeCases: [],
    measureCases: [],
    enabled: true
  },

  {
    id: 'approvals-and-questions',
    title: 'Approvals & Blocking Question Requests',
    spec: 'docs/specs/question-requests-draft.md',
    description:
      'Interactive command/file/MCP approval cards and blocking provider question cards with keyboard navigation.',
    tags: ['core', 'requests', 'accessibility'],
    appTests: ['tests/app/real-question-connection.test.mjs', 'tests/app/real-question-source.test.mjs'],
    componentTests: ['apps/desktop/tests/question-card-keyboard.test.tsx'],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-codex::approval_lifecycle',
      'bytebite-code-codex::question_lifecycle',
      'bytebite-code-engine::queue_questions'
    ],
    nativeCases: [
      {
        id: 'question-lifecycle',
        args: ['--ui-parity', '--case', 'question-lifecycle'],
        evidenceTier: 'native-scripted-provider',
        description: 'Open question lifecycle, answer delivery, and receipt'
      },
      {
        id: 'mcp-approval',
        args: ['--ui-parity', '--case', 'mcp-approval'],
        evidenceTier: 'native-scripted-provider',
        description: 'MCP tool approval flow'
      },
      {
        id: 'mcp-decline',
        args: ['--ui-parity', '--case', 'mcp-decline'],
        evidenceTier: 'native-scripted-provider',
        description: 'MCP tool decline flow'
      },
      {
        id: 'installed-questions-codex',
        args: ['--installed-questions', '--live', '--case', 'codex'],
        evidenceTier: 'native-live-provider',
        live: true,
        description: 'Live installed Codex blocking question verification'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'background-tasks-and-progress',
    title: 'Background Tasks & Turn Progress',
    spec: 'docs/specs/provider-runtime-lifetime.md',
    description: 'Long-lived runtime background tasks, live output, Stop controls, and model task-list progress.',
    tags: ['runtime', 'tasks'],
    appTests: ['tests/app/conversation-progress.test.mjs', 'tests/app/real-background-tasks-source.test.mjs'],
    componentTests: ['apps/desktop/tests/background-task-surfaces.test.tsx'],
    toolingTests: [],
    engineSuites: ['bytebite-code-runtime::bytebite_code_runtime', 'bytebite-code-provider::bytebite_code_provider'],
    nativeCases: [
      {
        id: 'C4-background-tasks',
        args: ['--codex', '--case', 'C4-background-tasks'],
        evidenceTier: 'native-scripted-provider',
        description: 'Multiplexed background task execution and Stop teardown'
      },
      {
        id: 'background-tasks-ui',
        args: ['--ui-parity', '--case', 'background-tasks-ui'],
        evidenceTier: 'native-scripted-provider',
        description: 'Background tasks UI drawer and output rendering'
      },
      {
        id: 'codex-progress',
        args: ['--ui-parity', '--case', 'codex-progress'],
        evidenceTier: 'native-scripted-provider',
        description: 'Codex proposed plan and task progress dock'
      },
      {
        id: 'claude-progress',
        args: ['--ui-parity', '--case', 'claude-progress'],
        evidenceTier: 'native-scripted-provider',
        description: 'Claude task progress dock'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'workspace-files',
    title: 'Workspace Files, Markdown Preview & Editor Links',
    spec: 'docs/specs/workspace-files.md',
    description:
      'Side-panel file tree, bounded read-only file/Markdown previews, focus preservation, conversation file links, and external editor links.',
    tags: ['side-panel', 'daily-driver', 'markdown', 'performance'],
    appTests: [
      'tests/app/workspace-files.test.mjs',
      'tests/app/file-reference.test.mjs',
      'tests/app/editor-attempts.test.mjs',
      'tests/app/real-side-panel-source.test.mjs',
      'tests/app/side-panels.test.mjs'
    ],
    componentTests: [
      'apps/desktop/tests/files-panel.test.tsx',
      'apps/desktop/tests/path-names.test.tsx',
      'apps/desktop/tests/tabbed-side-panel.test.tsx',
      'apps/desktop/tests/side-panel-controls.test.tsx'
    ],
    toolingTests: [],
    engineSuites: ['bytebite-code-engine::workspace_files'],
    nativeCases: [
      {
        id: 'workspace-files',
        args: ['--ui-parity', '--case', 'workspace-files'],
        evidenceTier: 'native-scripted-provider',
        description: 'Side-panel tree, Markdown/code/image previews, and conversation link routing'
      },
      {
        id: 'editor-links',
        args: ['--ui-parity', '--case', 'editor-links'],
        evidenceTier: 'native-scripted-provider',
        description: 'Opening session files in external editor with retry feedback'
      }
    ],
    measureCases: ['markdown-panel-off', 'markdown-panel-40'],
    enabled: true
  },

  {
    id: 'workspace-changes-and-git',
    title: 'Workspace Changes, Checkpoints & Branch Switching',
    spec: 'docs/specs/workspace-changes.md',
    description:
      'Current workspace staged/unstaged/untracked Git Changes panel, per-turn changed files, and local Git branch switching.',
    tags: ['side-panel', 'git', 'daily-driver'],
    appTests: ['tests/app/workspace-changes-source.test.mjs', 'tests/app/branch-switching.test.mjs'],
    componentTests: [
      'apps/desktop/tests/changed-file-counts.test.tsx',
      'apps/desktop/tests/diff-comment-selection.test.tsx',
      'apps/desktop/tests/changed-file-diff.test.tsx',
      'apps/desktop/tests/changes-diff-mount.test.tsx',
      'apps/desktop/tests/changes-panel-states.test.tsx',
      'apps/desktop/tests/turn-changes-line.test.tsx',
      'apps/desktop/tests/branch-picker.test.tsx',
      'apps/desktop/tests/branch-flow.test.tsx',
      'apps/desktop/tests/session-worktrees.test.tsx'
    ],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-checkpoint::bytebite_code_checkpoint',
      'bytebite-code-checkpoint::branches',
      'bytebite-code-checkpoint::real_git',
      'bytebite-code-checkpoint::turn_checkpoints',
      'bytebite-code-checkpoint::working_changes',
      'bytebite-code-checkpoint::worktrees',
      'bytebite-code-engine::turn_changes',
      'bytebite-code-engine::session_worktrees'
    ],
    nativeCases: [
      {
        id: 'diff-comments',
        args: ['--ui-parity', '--case', 'diff-comments'],
        evidenceTier: 'native-scripted-provider',
        description: 'Selected workspace diff comments, refresh, reload and explicit submission'
      },
      {
        id: 'workspace-changes',
        args: ['--ui-parity', '--case', 'workspace-changes'],
        evidenceTier: 'native-scripted-provider',
        description: 'Current workspace Git Changes panel, refresh, and diff copy'
      },
      {
        id: 'turn-changes',
        args: ['--ui-parity', '--case', 'turn-changes'],
        evidenceTier: 'native-scripted-provider',
        description: 'Per-turn durable file change totals and diff navigation'
      },
      {
        id: 'branch-switching',
        args: ['--ui-parity', '--case', 'branch-switching'],
        evidenceTier: 'native-scripted-provider',
        description: 'Idle Session details branch picker: switch, create and a refused switch in a real repository'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'remote-access',
    title: 'Remote access and connected Sessions',
    spec: 'docs/remote-access.md',
    description: 'Pair computers, navigate remote Sessions and enforce remote permissions.',
    tags: ['remote', 'sessions'],
    appTests: [],
    componentTests: [
      'apps/desktop/tests/computer-archive.test.tsx',
      'apps/desktop/tests/mobile-computers.test.tsx',
      'apps/desktop/tests/remote-controls.test.tsx',
      'apps/desktop/tests/remote-mentions.test.tsx',
      'apps/desktop/tests/remote-attachments.test.tsx',
      'apps/desktop/tests/remote-models.test.tsx',
      'apps/desktop/tests/remote-queue-actions.test.tsx',
      'apps/desktop/tests/remote-session-lifecycle.test.tsx',
      'apps/desktop/tests/session-search-environments.test.tsx',
      'apps/desktop/tests/remote-access.test.tsx',
      'apps/desktop/tests/remote-archive.test.tsx',
      'apps/desktop/tests/remote-client.test.tsx',
      'apps/desktop/tests/remote-import.test.tsx',
      'apps/desktop/tests/remote-navigation.test.tsx',
      'apps/desktop/tests/remote-permissions.test.tsx',
      'apps/desktop/tests/remote-session.test.tsx',
      'apps/desktop/tests/remote-tools.test.tsx',
      'apps/desktop/tests/session-computer.test.tsx'
    ],
    toolingTests: ['tests/tooling/remote-exchange.test.mjs', 'tests/tooling/remote-notification.test.mjs'],
    engineSuites: [],
    nativeCases: [],
    measureCases: [],
    enabled: true
  },

  {
    id: 'extensions',
    title: 'Extensions and marketplaces',
    spec: 'docs/specs/extensions.md',
    description: 'Review extensions and marketplace changes for the selected provider and Project.',
    tags: ['providers', 'extensions'],
    appTests: ['tests/app/plugin-marketplace.test.mjs'],
    componentTests: ['apps/desktop/tests/extensions.test.tsx'],
    toolingTests: [],
    engineSuites: [],
    nativeCases: [],
    measureCases: [],
    enabled: true
  },

  {
    id: 'settings-and-appearance',
    title: 'Settings, Appearance, Motion & Accessibility',
    spec: 'docs/specs/settings-storage.md',
    description:
      'Saved desktop preferences, Theme/Contrast/Typography/Transparency/Motion, live Settings preview, onboarding, and focus accessibility.',
    tags: ['settings', 'appearance', 'daily-driver', 'accessibility', 'performance'],
    appTests: [
      'tests/app/appearance-root.test.mjs',
      'tests/app/real-appearance-source.test.mjs',
      'tests/app/real-settings-connection.test.mjs',
      'tests/app/real-settings-source.test.mjs',
      'tests/app/settings-store.test.mjs',
      'tests/app/real-diagnostics-source.test.mjs'
    ],
    componentTests: [
      'apps/desktop/tests/settings-action-error.test.tsx',
      'apps/desktop/tests/ui-patterns.test.tsx',
      'apps/desktop/tests/windows-transparency.test.tsx'
    ],
    toolingTests: [],
    engineSuites: ['bytebite-code-engine::settings_storage', 'bytebite-code-engine::local_errors'],
    nativeCases: [
      {
        id: 'appearance',
        args: ['--ui-parity', '--case', 'appearance'],
        evidenceTier: 'native-scripted-provider',
        description: 'Theme, Transparency, and Motion live application and restart persistence'
      },
      {
        id: 'application-settings',
        args: ['--ui-parity', '--case', 'application-settings'],
        evidenceTier: 'native-scripted-provider',
        description: 'General application settings persistence'
      },
      {
        id: 'first-run',
        args: ['--ui-parity', '--case', 'first-run'],
        evidenceTier: 'native-scripted-provider',
        description: 'First-run onboarding experience'
      },
      {
        id: 'local-error-log',
        args: ['--ui-parity', '--case', 'local-error-log'],
        evidenceTier: 'native-scripted-provider',
        description: 'Local error log viewer, retry, and focus restoration'
      },
      {
        id: 'ui-focus',
        args: ['--ui-focus'],
        evidenceTier: 'native-fixture-ui',
        description: 'Keyboard focus and hover accessibility across UI fixtures (F1-F6)'
      }
    ],
    measureCases: [
      'idle-off-full',
      'idle-translucent-40-full',
      'idle-translucent-60-full',
      'idle-translucent-80-full',
      'idle-translucent-40-nobackdrop',
      'motion-off-full',
      'motion-translucent-full',
      'motion-translucent-reduced'
    ],
    enabled: true
  },

  {
    id: 'usage-and-diagnostics',
    title: 'Provider Usage Limits & History',
    spec: 'docs/specs/usage-limits.md',
    description: 'Plan usage windows, reset timers, and token/cost history aggregation across providers.',
    tags: ['usage', 'providers'],
    appTests: ['tests/app/usage-mapping.test.mjs', 'tests/app/usage-history-mapping.test.mjs'],
    componentTests: ['apps/desktop/tests/provider-usage-clock.test.tsx', 'apps/desktop/tests/usage-chart.test.tsx'],
    toolingTests: [],
    engineSuites: [
      'bytebite-code-codex::usage_limits',
      'bytebite-code-antigravity::usage_limits',
      'bytebite-code-opencode::usage_limits',
      'bytebite-code-codex::usage_history',
      'bytebite-code-engine::usage_limits_watch'
    ],
    nativeCases: [
      {
        id: 'usage-limits',
        args: ['--ui-parity', '--case', 'usage-limits'],
        evidenceTier: 'native-scripted-provider',
        description: 'Provider usage limits popover and live updates'
      },
      {
        id: 'usage-providers',
        args: ['--ui-parity', '--case', 'usage-providers'],
        evidenceTier: 'native-scripted-provider',
        description: 'Antigravity and OpenCode limits in the popover and on Settings → Usage'
      },
      {
        id: 'usage-page',
        args: ['--ui-parity', '--case', 'usage-page'],
        evidenceTier: 'native-scripted-provider',
        description: 'Usage history and period breakdown'
      }
    ],
    measureCases: [],
    enabled: true
  },

  {
    id: 'resource-usage-and-keep-awake',
    title: 'Resource Usage & Keep Awake',
    spec: 'docs/specs/resource-usage-and-keep-awake.md',
    description:
      "The status bar's resource readout, sampled only while shown, and Keep awake's On, Agent and Off modes with the host's sleep assertion (GEN-44).",
    tags: ['usage', 'settings'],
    appTests: [],
    componentTests: ['apps/desktop/tests/resource-usage.test.tsx', 'apps/desktop/tests/keep-awake.test.tsx'],
    toolingTests: [],
    engineSuites: [],
    nativeCases: [],
    measureCases: [],
    enabled: true
  },

  {
    id: 'tooling-and-boundaries',
    title: 'Architecture Boundaries, Contracts & Test Tooling',
    spec: 'docs/architecture.md',
    description:
      'Rust crate dependency boundaries, generated TypeScript wire contracts, runner CLI validation, and manifest integrity.',
    tags: ['tooling', 'boundaries'],
    appTests: [],
    componentTests: [],
    toolingTests: [
      'tests/tooling/agent-guard.test.mjs',
      'tests/tooling/check-outcome.test.mjs',
      'tests/tooling/check-selection.test.mjs',
      'tests/tooling/engine-test-selection.test.mjs',
      'tests/tooling/fixture-impact.test.mjs',
      'tests/tooling/measure-matrix.test.mjs',
      'tests/tooling/native-arguments.test.mjs',
      'tests/tooling/native-fixture-pair.test.mjs',
      'tests/tooling/native-measure.test.mjs',
      'tests/tooling/native-package.test.mjs',
      'tests/tooling/native-rust-cadence.test.mjs',
      'tests/tooling/native-rust-counters.test.mjs',
      'tests/tooling/native-rust-history.test.mjs',
      'tests/tooling/native-rust-panes.test.mjs',
      'tests/tooling/native-rust-preview.test.mjs',
      'tests/tooling/native-rust-results.test.mjs',
      'tests/tooling/documentation-check.test.mjs',
      'tests/tooling/dom-assertions.test.mjs',
      'tests/tooling/platform-seams.test.mjs',
      'tests/tooling/release-cache.test.mjs',
      'tests/tooling/release-version.test.mjs',
      'tests/tooling/rust-boundaries.test.mjs',
      'tests/tooling/test-suite.test.mjs',
      'tests/tooling/verify-release.test.mjs',
      'tests/tooling/linux-package.test.mjs',
      'tests/tooling/windows-package.test.mjs'
    ],
    engineSuites: [
      'bytebite-code-contracts::bytebite_code_contracts',
      'bytebite-code-contracts::tool_action',
      'bytebite-code-contracts::wire_representation'
    ],
    nativeCases: [],
    measureCases: [],
    enabled: true
  }
]

/**
 * Holistic multi-domain user journeys executed in the real Tauri desktop app
 * (`pnpm test:suite --journey <id> --native` or `pnpm test:native --holistic --case <id>`).
 *
 * Each journey chains reusable user-level steps from `tests/native/steps/*.mjs`
 * without mocking IPC, skipping restarts, or mutating internal React/engine state.
 */
export const HOLISTIC_JOURNEYS = [
  {
    id: 'daily-driver',
    title: 'Daily-Driver End-to-End Desktop Journey',
    entry: 'tests/native/holistic-daily-driver.mjs',
    evidenceTier: 'native-scripted-provider',
    domainsCovered: [
      'settings-and-appearance',
      'session-lifecycle',
      'streaming-and-history',
      'workspace-files',
      'workspace-changes-and-git',
      'providers-codex'
    ],
    description:
      'One continuous real-app session: Settings (40% transparency + Full motion) -> real Turn send & streamed reply -> Files panel Markdown Source/Preview & focus/tab DOM preservation -> real Git edit & Changes diff -> full app restart & SQLite persistence check.',
    enabled: true
  }
]
