// Proposal (2026-11-23, not approved): six changes that would give the session screen the fullness
// of the Codex app the owner compared it with. Each state shows today's approved design ("Now")
// beside the proposal on the same data. Nothing here is wired into the app, and the approved
// fixtures stay as they are; an accepted change moves into its composite and the style guide.
//
// Adopted 2026-11-23: the folders of 1 and the reading of 4 with its 15px alternative. Today's
// components already draw them, so "Now" shows them too.
//
// 1. Sidebar: one line per Session, its title alone; a mark only when it runs, needs you or has
//    news. Monochrome folders instead of colored tiles; five Sessions per Project, then Show more.
// 2. Turn: "Worked for 10m 44s" on the left, without hairlines, so the answer leads. A turn's
//    changes fold into one line that opens today's card.
// 3. Fewer wells: a table sits on the canvas with a header rule and row rules. Only code keeps
//    its well.
// 4. Reading: reply lines 24px apart instead of 21px, 16px between paragraphs, the size unchanged
//    (an alternative shows 15px).
// 5. Composer: one card holding the draft and every control, instead of a pill with the controls
//    beneath it.
// 6. Window bar: with one Session open, its title instead of the tab strip.
import { ChevronRightMdIcon, CompareIcon, ComposeEditSquareIcon, FolderIcon, FolderOpenIcon, PlusIcon } from '@/components/ui/icons'
import { useState, type CSSProperties, type ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { contextUsage, runtimeModes, sessionOptions } from '@/components/composer/composer-samples'
import type { ComposerTurnState, SessionOptionView } from '@/components/composer/composer-view'
import { ContextUsageRing } from '@/components/composer/context-usage-ring'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import { SendButton } from '@/components/composer/send-button'
import { useDemoHarness } from '@/components/composer/use-demo-harness'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { projects, providers, sessions } from '@/components/session-list/session-list-samples'
import type { ProjectView, SessionRowView } from '@/components/session-list/session-list-view'
import { SessionRow } from '@/components/session-list/session-row'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { editApproval } from '@/components/session-requests/request-samples'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { manyFiles } from '@/components/session-timeline/diff-samples'
import { DisclosureRow } from '@/components/session-timeline/disclosure-row'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { liveRun, reasoning, settledRun, taskList } from '@/components/session-timeline/timeline-samples'
import type {
  AssistantMessageView,
  FileChangeView,
  TurnBarView,
  UserMessageView
} from '@/components/session-timeline/timeline-view'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { TurnChangesCard } from '@/components/session-timeline/turn-changes-card'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { cn } from '@/lib/class-names'
import { AppShell } from './app-shell'
import { NavigationButtons } from './navigation-buttons'
import { SidebarContent } from './sidebar-content'
import { SidebarNavButton } from './sidebar-nav-button'
import { SidebarSearchButton } from './sidebar-search-button'
import { SidebarViewToggle } from './sidebar-view-toggle'

const noop = () => undefined

// ---------------------------------------------------------------------------------------------
// Samples: the Codex screenshot's conversation, so the two apps can be compared on one story.

const speedPrompt: UserMessageView = {
  text: 'Make the Git read behind the tool menu faster, and measure it on the M2 Air.',
  timeLabel: '4:31 PM',
  delivery: 'sent'
}

const measuredAnswer: AssistantMessageView = {
  timeLabel: '4:42 PM',
  text: [
    'I sped up the Git read behind the tool menu. On the M2 Air, opening the menu with **100 changed files** and entering the Changes panel now takes **424 ms on the engine side instead of 1.65 s**. CPU time in the same flow fell by about **74%**.',
    '',
    '| Changed files | Git processes | CPU time | Elapsed |',
    '| --- | ---: | ---: | ---: |',
    '| 0 | 20 → 20 | 107 → 106 ms | 139 → 139 ms |',
    '| 50 | 122 → 36 | 642 → 205 ms | 766 → 276 ms |',
    '| 100 | 222 → 52 | 1,269 → 332 ms | 1,653 → 424 ms |',
    '',
    'The menu now reads file details and counts together. The engine compares matching files in one Git process. When you open the panel, patches are read from the current workspace. If you switch to the panel while the menu is still reading a clean repository, the finished read feeds both screens.',
    '',
    'The numbers are the median of five runs of the old and the new build in the same repository. In the local app I checked that files added from outside appear in the panel while the menu is open, that staged and unstaged counts add up, and that copied patches match one to one. With the last clean-repository change included, 245 app tests passed.'
  ].join('\n')
}

const mainPrompt: UserMessageView = { text: 'Were all of these done on main?', timeLabel: '4:57 PM', delivery: 'sent' }

const mainAnswer: AssistantMessageView = {
  timeLabel: '4:57 PM',
  text: [
    'Yes. The Liquid Glass fixes, the fixed dashed Working ring and the latest Git performance work are all committed on the local `main` branch.',
    '',
    'The working tree is clean. Local `main` is at `290bccb`, **37 commits ahead** of `main` on GitHub. These commits have not been pushed yet.'
  ].join('\n')
}

const editPrompt: UserMessageView = { text: 'Add a comment to src/a.ts.', timeLabel: '5:02 PM', delivery: 'sent' }

const bars = {
  measured: { status: 'completed', durationLabel: '10m 44s', model: 'GPT-6.2', tokensLabel: '182k tokens' },
  main: { status: 'completed', durationLabel: '11s', model: 'GPT-6.2', tokensLabel: '4k tokens' },
  working: { status: 'working', durationLabel: '12s' }
} satisfies Record<string, TurnBarView>

type Row = Omit<SessionRowView, 'project'>

const idle = (title: string, timeLabel: string, preview: string): Row => ({
  title,
  unread: false,
  state: 'idle',
  timeLabel,
  childCount: 0,
  branch: { kind: 'branch', name: 'main' },
  model: 'Opus 5.5',
  provider: providers.claude,
  preview
})

const folded = (id: string, name: string): ProjectView => ({ id, name })

/** The same Projects for both sidebars: three open, three folded, as a working day looks. */
const groups: { project: ProjectView; rows: Row[] }[] = [
  {
    project: projects.sphyrna,
    rows: [
      sessions.designReference,
      sessions.engineIpc,
      sessions.backpressure,
      idle('Liquid Glass composer contrast', '1h', 'The rim now holds 3:1 over a bright desktop.'),
      idle('Session tab overflow', '3h', 'Tabs past the bar now scroll; the active one stays in view.'),
      idle('Status bar resource meter', '1d', 'The meter reads the engine process only.'),
      idle('Hammerhead icon layers', '2d', 'The eyes are cutouts in the foreground layer.')
    ]
  },
  {
    project: projects.ledger,
    rows: [sessions.idempotency, sessions.flakyTest, sessions.settlementStates]
  },
  { project: projects.thesis, rows: [sessions.outline, sessions.relatedWork] },
  { project: folded('harness-bridge', 'harness-bridge'), rows: [] },
  { project: folded('quiet-md', 'quiet-md'), rows: [] },
  { project: folded('vault-config', 'vault-config'), rows: [] }
]

const currentTitle = sessions.idempotency.title

const scratchNotes = idle('Scratch notes on the release checklist', '1d', 'Three items left before the tag.')

// ---------------------------------------------------------------------------------------------
// 1. Sidebar

/** Today's sidebar on the shared data. */
function NowSidebar() {
  return (
    <>
      <SessionSection label="Pinned" count={1}>
        <SessionRow session={sessions.question} />
      </SessionSection>
      <SessionSection
        label="Projects"
        action={
          <IconButton size="xs" label="Add project">
            <PlusIcon />
          </IconButton>
        }
      >
        {groups.map(({ project, rows }) => (
          <ProjectGroup
            key={project.id}
            project={project}
            expanded={rows.length > 0}
            onToggle={noop}
            onNewSession={noop}
          >
            {rows.map((row) => (
              <SessionRow key={row.title} underProject session={row} current={row.title === currentTitle} />
            ))}
          </ProjectGroup>
        ))}
      </SessionSection>
      <SessionSection label="Recents">
        <SessionRow session={scratchNotes} />
      </SessionSection>
    </>
  )
}

/**
 * Proposal 1: a Session row is one 32px line, its title alone. A mark shows only while the Session
 * runs, needs the user or has an unread result; the time appears on hover. The preview, model and
 * provider stay on the Activity view's cards, where attention is the point.
 */
function TitleRow({ row, underProject }: { row: Row; underProject?: boolean }) {
  const quiet = row.state === 'idle' || row.state === 'done'
  return (
    <RowButton
      variant="sidebar"
      current={row.title === currentTitle}
      className={cn('group/title h-control-md gap-2 pr-2', underProject ? 'pl-8' : 'pl-2')}
    >
      <span className={cn('min-w-0 flex-1 truncate text-row', row.unread && 'font-medium')}>{row.title}</span>
      <span className="text-xs text-sidebar-secondary-foreground tabular-nums can-hover:hidden can-hover:group-hover/title:inline">
        {row.timeLabel}
      </span>
      {!quiet ? (
        <SessionStateIcon state={row.state} />
      ) : row.unread ? (
        <>
          <span aria-hidden="true" className="mx-1 size-2 shrink-0 rounded-full bg-chat-unread" />
          <span className="sr-only">Unread</span>
        </>
      ) : null}
    </RowButton>
  )
}

const FIRST_ROWS = 5

/** Proposal 1: a Project is a monochrome folder and its name; it lists five Sessions, then Show more. */
function FolderGroup({ project, rows }: { project: ProjectView; rows: Row[] }) {
  const [open, setOpen] = useState(rows.length > 0)
  const [all, setAll] = useState(false)
  const shown = all ? rows : rows.slice(0, FIRST_ROWS)
  const Icon = open ? FolderOpenIcon : FolderIcon
  return (
    <section aria-label={project.name} className={cn('flex flex-col gap-0.5', open && 'pb-3')}>
      <RowButton
        variant="sidebar"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="h-control-md gap-2 px-2"
      >
        <Icon aria-hidden="true" className="size-4 shrink-0 text-sidebar-secondary-foreground" />
        <span className="min-w-0 flex-1 truncate text-row">{project.name}</span>
      </RowButton>
      {open && shown.map((row) => <TitleRow key={row.title} row={row} underProject />)}
      {open && rows.length > shown.length ? (
        <RowButton
          variant="sidebar"
          onClick={() => setAll(true)}
          className="h-control-md pl-8 text-row text-sidebar-secondary-foreground"
        >
          Show more
        </RowButton>
      ) : null}
    </section>
  )
}

function ProposalSidebar() {
  return (
    <>
      <SessionSection label="Pinned" count={1}>
        <TitleRow row={sessions.question} />
      </SessionSection>
      <SessionSection
        label="Projects"
        action={
          <IconButton size="xs" label="Add project">
            <PlusIcon />
          </IconButton>
        }
      >
        {groups.map(({ project, rows }) => (
          <FolderGroup key={project.id} project={project} rows={rows} />
        ))}
      </SessionSection>
      <SessionSection label="Recents">
        <TitleRow row={scratchNotes} />
      </SessionSection>
    </>
  )
}

// ---------------------------------------------------------------------------------------------
// 2. Turn line and changes line

const statusText: Record<TurnBarView['status'], string> = {
  working: 'Working for',
  stopping: 'Stopping after',
  completed: 'Worked for',
  interrupted: 'Interrupted after',
  failed: 'Failed after'
}

/**
 * Proposal 2: the turn's line starts at the reply's edge, with no hairlines, and says only how
 * long it took. Opening it adds the model and tokens and shows the work, as the bar does today.
 */
function TurnLine({ bar, expanded, onToggle }: { bar: TurnBarView; expanded: boolean; onToggle: () => void }) {
  const text = `${statusText[bar.status]} ${bar.durationLabel}`
  if (bar.status === 'working' || bar.status === 'stopping') {
    return (
      <div
        data-slot="turn-line"
        className="flex min-h-control-sm items-center text-sm text-chat-foreground-faint tabular-nums"
      >
        <span className="text-breathe">{text}</span>
      </div>
    )
  }
  return (
    <RowButton
      variant="quiet"
      data-slot="turn-line"
      aria-expanded={expanded}
      onClick={onToggle}
      className={cn(
        'min-h-control-sm w-fit gap-1 text-sm text-chat-foreground-faint tabular-nums hover:text-chat-foreground',
        bar.status === 'failed' && 'text-destructive'
      )}
    >
      <span>{text}</span>
      {expanded ? (
        <span>
          {[bar.model, bar.tokensLabel]
            .filter(Boolean)
            .map((part) => `· ${part}`)
            .join(' ')}
        </span>
      ) : null}
      <ChevronRightMdIcon
        aria-hidden="true"
        className={cn('size-3.5 shrink-0 transition-transform motion-reduce:transition-none', expanded && 'rotate-90')}
      />
    </RowButton>
  )
}

/** Proposal 2: a turn's changes as one transcript line; opening it shows today's card. */
function TurnChangesLine({ files }: { files: FileChangeView[] }) {
  const [open, setOpen] = useState(false)
  const additions = files.reduce((sum, file) => sum + file.additions, 0)
  const deletions = files.reduce((sum, file) => sum + file.deletions, 0)
  return (
    <div className="flex flex-col gap-1">
      <DisclosureRow
        expanded={open}
        onToggle={() => setOpen(!open)}
        icon={<CompareIcon aria-hidden="true" className="size-3.5" />}
      >
        <span>
          {files.length} {files.length === 1 ? 'file' : 'files'} changed
        </span>
        <ChangeCounts additions={additions} deletions={deletions} />
      </DisclosureRow>
      {open ? <TurnChangesCard files={files} onOpenDiff={noop} /> : null}
    </div>
  )
}

/** Proposal 2: the user's message stands apart; the line, the work and the reply read as one block. */
function ProposalTurn({
  user,
  bar,
  work,
  answer
}: {
  user: ReactNode
  bar: TurnBarView
  work: ReactNode
  answer?: ReactNode
}) {
  const [expanded, setExpanded] = useState(false)
  const live = bar.status === 'working' || bar.status === 'stopping'
  return (
    <section data-slot="session-turn" className="flex flex-col gap-6">
      {user}
      <div className="flex flex-col gap-3">
        <TurnLine bar={bar} expanded={expanded} onToggle={() => setExpanded(!expanded)} />
        {live || expanded ? <div className="flex flex-col gap-1">{work}</div> : null}
        {answer}
      </div>
    </section>
  )
}

// ---------------------------------------------------------------------------------------------
// 3 and 4. Reading and tables

/**
 * Proposals 3 and 4, drawn over today's Markdown: reply lines 24px apart and 16px between
 * paragraphs; a table out of its well, its first column on the reply's edge, a rule under the
 * header and between rows. Adopted, these become values of `chat-markdown.tsx` and tokens.
 */
const proposalReading = cn(
  '[&_[data-slot=chat-markdown]]:leading-6 [&_p]:my-4',
  '[&_div:has(>table)]:my-4 [&_div:has(>table)]:rounded-none [&_div:has(>table)]:bg-transparent',
  '[&_th]:border-border [&_th]:py-2 [&_th:first-child]:pl-0 [&_th:last-child]:pr-0',
  '[&_td]:border-b [&_td]:border-chat-code-border [&_td]:py-3 [&_td:first-child]:pl-0 [&_td:last-child]:pr-0',
  '[&_tr:last-child>td]:border-b-0'
)

/** The alternative to proposal 4: the reading size one pixel above the interface size. */
const largerReading = { '--text-sm': 'calc(var(--ui-font-size) + 1px)' } as CSSProperties

function Reply({
  message,
  proposal,
  showControls
}: {
  message: AssistantMessageView
  proposal: boolean
  showControls?: boolean
}) {
  return (
    <div className={proposal ? proposalReading : undefined}>
      <AssistantMessage message={message} showControls={showControls} />
    </div>
  )
}

// ---------------------------------------------------------------------------------------------
// 5. Composer

/**
 * Proposal 5: one card holds the draft and every control, so the composer reads as a single
 * object at the foot of the panel. The draft takes the top; attach, access, the model, context
 * and Send share the bottom row inside the card.
 */
function CardComposer({ turn: initialTurn = 'idle' }: { turn?: ComposerTurnState }) {
  const [turn, setTurn] = useState<ComposerTurnState>(initialTurn)
  const [draft, setDraft] = useState('')
  const [modeId, setModeId] = useState('ask')
  const [options, setOptions] = useState(sessionOptions)
  const choice = useDemoHarness({ provider: providers.claude })
  const working = turn !== 'idle'

  const changeOption = (id: string, value: string | boolean) =>
    setOptions((current) =>
      current.map((option): SessionOptionView => {
        if (option.id !== id) return option
        return option.kind === 'select' ? { ...option, valueId: String(value) } : { ...option, value: Boolean(value) }
      })
    )

  return (
    <div
      data-slot="composer-bar"
      className="flex min-w-0 flex-col gap-1 rounded-xl p-2 surface-glass transition-control focus-field-within"
    >
      <textarea
        value={draft}
        rows={1}
        aria-label="Message"
        placeholder={working ? 'Queue a message' : 'Ask anything, @ to mention files, / for commands'}
        onChange={(event) => setDraft(event.target.value)}
        // ui-check-ignore bare-outline-none: the card shows focus (focus-field-within)
        className="min-h-12 resize-none bg-transparent px-2 pt-1 text-sm leading-6 text-chat-foreground-strong outline-none placeholder:truncate placeholder:text-chat-foreground-faint"
      />
      <div className="flex min-w-0 items-center gap-1">
        <IconButton size="sm" side="top" label="Attach file" className="text-chat-foreground-faint">
          <PlusIcon />
        </IconButton>
        <div className="composer-track">
          <RuntimeModePicker modes={runtimeModes} modeId={modeId} onModeChange={setModeId} />
        </div>
        <div className="ml-auto composer-track">
          <ModelOptionsPicker
            provider={choice.provider}
            harness={choice.harness}
            models={choice.models}
            modelId={choice.modelId}
            effort={choice.effort}
            fast={choice.fast}
            options={options}
            onModelChange={choice.onModelChange}
            onEffortChange={choice.onEffortChange}
            onFastChange={choice.onFastChange}
            onOptionChange={changeOption}
          />
          <ContextUsageRing usage={contextUsage} showPercentage />
        </div>
        <SendButton
          turn={turn}
          hasDraft={draft.trim() !== ''}
          sendMode={working ? 'queue' : 'send'}
          modifierHeld={false}
          onSend={() => {
            setDraft('')
            if (!working) setTurn('working')
          }}
          onStop={() => setTurn('stopping')}
        />
      </div>
    </div>
  )
}

// ---------------------------------------------------------------------------------------------
// 6. Window bar

/** Proposal 6: with one Session open the window bar names it; the tab strip returns with a second. */
function WindowTitle() {
  return (
    <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-2 self-stretch px-2 text-row">
      <FolderIcon aria-hidden="true" className="size-4 shrink-0 text-sidebar-secondary-foreground" />
      <span className="truncate">{currentTitle}</span>
    </div>
  )
}

// ---------------------------------------------------------------------------------------------
// The screen, today and proposed

function Timeline({ proposal, working }: { proposal: boolean; working: boolean }) {
  const Turn = proposal ? ProposalTurn : SessionTurn
  const turns = (
    <>
      <Turn
        user={<UserMessage message={speedPrompt} />}
        bar={bars.measured}
        work={
          <>
            <ReasoningRow reasoning={reasoning} />
            <ToolRun run={settledRun} />
          </>
        }
        answer={
          <>
            <Reply message={measuredAnswer} proposal={proposal} />
            {proposal ? <TurnChangesLine files={manyFiles} /> : <TurnChangesCard files={manyFiles} onOpenDiff={noop} />}
          </>
        }
      />
      <Turn
        user={<UserMessage message={mainPrompt} />}
        bar={bars.main}
        work={<ToolRun run={settledRun} />}
        answer={<Reply message={mainAnswer} proposal={proposal} showControls />}
      />
      {working ? (
        <Turn
          user={<UserMessage message={editPrompt} />}
          bar={bars.working}
          work={
            <>
              <ToolRun run={liveRun} />
              <AwaitingRequestRow kind="approval" title="Allow edit? src/a.ts" />
            </>
          }
        />
      ) : null}
    </>
  )
  // Proposal 2: more air between turns (64px instead of 24px), so each question and answer is one unit.
  return proposal ? <div className="flex flex-col gap-16">{turns}</div> : turns
}

function Screen({ proposal, working = false }: { proposal: boolean; working?: boolean }) {
  const turn: ComposerTurnState = working ? 'working' : 'idle'
  return (
    <div className="relative h-200 overflow-hidden rounded-md border">
      <AppShell
        className="relative"
        sidebarCollapsed={false}
        onSidebarCollapsedChange={noop}
        navigation={<NavigationButtons canGoBack canGoForward={false} onBack={noop} onForward={noop} />}
        sidebar={
          <SidebarContent
            actions={
              <>
                <SidebarViewToggle view="projects" onViewChange={noop} />
                <SidebarSearchButton onOpen={noop} />
              </>
            }
            nav={<SidebarNavButton icon={ComposeEditSquareIcon} label="New session" shortcut="new-session" onSelect={noop} />}
          >
            {proposal ? <ProposalSidebar /> : <NowSidebar />}
          </SidebarContent>
        }
        tabs={proposal ? <WindowTitle /> : <SessionTabsDemo />}
        titlebarActions={<SessionActions sidePanelOpen={false} onSidePanelOpenChange={noop} onFork={noop} />}
        statusBar={<StatusBarDemo />}
      >
        <SessionView
          timeline={<Timeline proposal={proposal} working={working} />}
          dock={
            working ? (
              <>
                <ApprovalCard request={editApproval} onCancel={noop} />
                <DockedTaskList list={taskList} />
              </>
            ) : undefined
          }
          composer={
            proposal ? (
              <CardComposer turn={turn} />
            ) : (
              <ComposerDemo usage={contextUsage} turn={turn} canSteer={working} />
            )
          }
        />
      </AppShell>
    </div>
  )
}

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      <h3 className="px-2 text-xs text-muted-foreground">{name}</h3>
      {children}
    </section>
  )
}

// ---------------------------------------------------------------------------------------------
// States

/** The whole screen today, on the Codex screenshot's conversation. */
export const screenNow = defineFixture({ width: 1280, render: () => <Screen proposal={false} /> })

/** The whole screen with all six proposals. */
export const screenProposal = defineFixture({ width: 1280, render: () => <Screen proposal /> })

export const screenNowWorking = defineFixture({ width: 1280, render: () => <Screen proposal={false} working /> })

export const screenProposalWorking = defineFixture({ width: 1280, render: () => <Screen proposal working /> })

/** Proposal 1 on the same Sessions: the whole list today, and the proposal. */
export const sidebar = defineFixture({
  render: () => (
    <div className="flex items-start gap-6">
      <Labeled name="Now">
        <SidebarFrame>
          <NowSidebar />
        </SidebarFrame>
      </Labeled>
      <Labeled name="Proposal">
        <SidebarFrame>
          <ProposalSidebar />
        </SidebarFrame>
      </Labeled>
    </div>
  )
})

/** Proposal 4 and its alternative on one reply; proposal 3's table in each. */
export const reading = defineFixture({
  render: () => (
    <div className="flex flex-col gap-6">
      <Labeled name="Now: 14px, 21px lines, table in a well">
        <ChatFrame>
          <Reply message={measuredAnswer} proposal={false} />
        </ChatFrame>
      </Labeled>
      <Labeled name="Proposal: 14px, 24px lines, 16px between paragraphs, table on the canvas">
        <ChatFrame>
          <Reply message={measuredAnswer} proposal />
        </ChatFrame>
      </Labeled>
      <Labeled name="Alternative: 15px, 24px lines">
        <div style={largerReading}>
          <ChatFrame>
            <Reply message={measuredAnswer} proposal />
          </ChatFrame>
        </div>
      </Labeled>
    </div>
  )
})

/** Proposal 5, idle and while a turn runs. */
export const composer = defineFixture({
  render: () => (
    <div className="flex flex-col gap-6">
      <Labeled name="Now">
        <ChatFrame>
          <ComposerDemo usage={contextUsage} />
          <ComposerDemo usage={contextUsage} turn="working" canSteer />
        </ChatFrame>
      </Labeled>
      <Labeled name="Proposal">
        <ChatFrame>
          <CardComposer />
          <CardComposer turn="working" />
        </ChatFrame>
      </Labeled>
    </div>
  )
})
