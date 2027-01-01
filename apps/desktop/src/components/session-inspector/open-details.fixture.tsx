// PLANNED (D-107, approved by the owner 2026-12-31): Session details in calm sections, kept open
// beside the conversation. The app does not do this yet, and the quieter glass of D-105 is not drawn
// here. Delete this preview when it is built.
import { useState, type ReactNode } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { ContextRingMark } from '@/components/composer/context-usage-ring'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { providers } from '@/components/session-list/session-list-samples'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { SessionActions } from '@/components/session-view/session-actions'
import { IconButton } from '@/components/ui/icon-button'
import {
  BranchIcon,
  ChatsIcon,
  CheckCircleIcon,
  ChevronDownMdIcon,
  ChevronRightMdIcon,
  CompareIcon,
  CopyIcon,
  FileDocumentIcon,
  FolderGit2Icon,
  FolderIcon,
  ImageSquareIcon,
  LaptopIcon,
  SettingsSliderIcon,
  StopCircleIcon,
  TerminalIcon
} from '@/components/ui/icons'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'

type Running = { name: string; time: string; provider?: ProviderView }
type Details = {
  folder: string
  worktree?: boolean
  branch: string
  changes?: { files: number; additions: number; deletions: number }
  subagents?: { running: Running[]; finished: string[] }
  tasks?: { running: Running[]; finished: string[] }
  sideChat?: string
  attachments?: { name: string; size: string; image?: boolean }[]
  provider: ProviderView
  model: string
  context: { fraction: number; label: string }
}

const quiet: Details = {
  folder: 'ledger-api',
  branch: 'main',
  provider: providers.claude,
  model: 'Opus 5.5 · High',
  context: { fraction: 0.12, label: '24k of 200k' }
}
const busy: Details = {
  folder: 'ledger-api-idempotency',
  worktree: true,
  branch: 'feat/idempotency',
  changes: { files: 7, additions: 128, deletions: 14 },
  subagents: {
    running: [{ name: 'Review the migration', time: '1m 4s', provider: providers.claude }],
    finished: ['Map the payment callers', 'Read the retry rules', 'Check the test fixtures']
  },
  tasks: {
    running: [
      { name: 'npm run dev', time: '3m 12s' },
      { name: 'cargo test', time: '48s' }
    ],
    finished: ['cargo check', 'cargo sqlx prepare']
  },
  sideChat: 'Why does the key expire after 24 hours?',
  attachments: [
    { name: 'settlement-flow.png', size: '412 KB', image: true },
    { name: 'retry-policy.md', size: '6 KB' },
    { name: 'budget.csv', size: '22 KB' },
    { name: 'pasted-text.txt', size: '106 KB' }
  ],
  provider: providers.claude,
  model: 'Opus 5.5 · High',
  context: { fraction: 0.69, label: '138k of 200k' }
}

function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section aria-label={label} className="flex shrink-0 flex-col">
      <h3 className="px-2 pt-1 pb-1 text-xs font-medium text-muted-foreground">{label}</h3>
      {children}
    </section>
  )
}

/** The one row shape: an icon, a name, and a quiet value or a single action at the end. */
function Row({
  icon,
  value,
  action,
  onClick,
  muted,
  children
}: {
  icon: ReactNode
  value?: ReactNode
  /** Takes the value's place on hover and keyboard focus. */
  action?: ReactNode
  onClick?: () => void
  muted?: boolean
  children: ReactNode
}) {
  return (
    <div className="group/row relative flex items-center">
      <RowButton variant="menu" onClick={onClick ?? (() => undefined)} className={cn(muted && 'text-muted-foreground')}>
        <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">{icon}</span>
        <span className="min-w-0 flex-1 truncate">{children}</span>
        <span
          className={cn(
            'flex shrink-0 items-center text-xs text-muted-foreground tabular-nums [&_svg]:size-4',
            action && 'group-focus-within/row:invisible group-hover/row:invisible'
          )}
        >
          {value}
        </span>
      </RowButton>
      {action ? (
        <span className="absolute right-1.5 flex opacity-0 group-focus-within/row:opacity-100 group-hover/row:opacity-100">
          {action}
        </span>
      ) : null}
    </div>
  )
}

/** A long or settled list folds to one row that says how much it holds. */
function Fold({ label, icon, children }: { label: string; icon: ReactNode; children: ReactNode }) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <Row
        muted
        icon={icon}
        value={open ? <ChevronDownMdIcon /> : <ChevronRightMdIcon />}
        onClick={() => setOpen(!open)}
      >
        {label}
      </Row>
      {open ? children : null}
    </>
  )
}

function RunningRows({ running, finished }: { running: Running[]; finished: string[] }) {
  return (
    <>
      {running.map((item) => (
        <Row
          key={item.name}
          icon={<BackgroundTaskMark />}
          value={item.time}
          action={
            item.provider ? undefined : (
              <IconButton size="xs" side="left" label={`Stop ${item.name}`} className="text-muted-foreground">
                <StopCircleIcon />
              </IconButton>
            )
          }
        >
          {item.name}
        </Row>
      ))}
      {finished.length > 0 ? (
        <Fold label={`${finished.length} finished`} icon={<CheckCircleIcon />}>
          {finished.map((name) => (
            <Row key={name} muted icon={null}>
              {name}
            </Row>
          ))}
        </Fold>
      ) : null}
    </>
  )
}

const SHORT_LIST = 2

function DetailSections({ details }: { details: Details }) {
  const { changes, subagents, tasks, attachments = [] } = details
  const [all, setAll] = useState(false)
  const shown = all ? attachments : attachments.slice(0, SHORT_LIST)
  return (
    <div className="flex flex-col gap-3">
      <Section label="Workspace">
        <Row icon={<LaptopIcon />} value="This computer">
          MacBook
        </Row>
        <Row
          icon={details.worktree ? <FolderGit2Icon /> : <FolderIcon />}
          value={details.worktree ? 'Worktree' : undefined}
        >
          {details.folder}
        </Row>
        <Row icon={<BranchIcon />} value={<ChevronDownMdIcon />}>
          {details.branch}
        </Row>
        <Row
          muted={!changes}
          icon={<CompareIcon />}
          value={changes ? <ChangeCounts additions={changes.additions} deletions={changes.deletions} /> : undefined}
        >
          {changes ? `${changes.files} files changed` : 'No changes'}
        </Row>
      </Section>
      {subagents ? (
        <Section label="Subagents">
          <RunningRows {...subagents} />
        </Section>
      ) : null}
      {tasks ? (
        <Section label="Background tasks">
          <RunningRows {...tasks} />
        </Section>
      ) : null}
      {details.sideChat ? (
        <Section label="Side chat">
          <Row icon={<ChatsIcon />} value={<ChevronRightMdIcon />}>
            {details.sideChat}
          </Row>
        </Section>
      ) : null}
      {attachments.length > 0 ? (
        <Section label="Attachments">
          {shown.map((file) => (
            <Row key={file.name} icon={file.image ? <ImageSquareIcon /> : <FileDocumentIcon />} value={file.size}>
              {file.name}
            </Row>
          ))}
          {attachments.length > SHORT_LIST ? (
            <Row muted icon={null} onClick={() => setAll(!all)}>
              {all ? 'Show less' : `Show ${attachments.length - SHORT_LIST} more`}
            </Row>
          ) : null}
        </Section>
      ) : null}
      <Section label="Model">
        <Row icon={<ProviderMark provider={details.provider} />}>{details.model}</Row>
        <Row icon={<ContextRingMark fraction={details.context.fraction} />} value={details.context.label}>
          {Math.round(details.context.fraction * 100)}% context
        </Row>
        {/* Export session, folded: it is needed rarely, and only while nothing runs. */}
        {tasks?.running.length || subagents?.running.length ? null : (
          <Fold label="Continue in a terminal" icon={<TerminalIcon />}>
            <Row icon={<CopyIcon />}>Copy resume command</Row>
          </Fold>
        )}
      </Section>
    </div>
  )
}

const card = 'floating-card details-glass w-72 overflow-y-auto p-1.5'

const Labelled = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="flex flex-col gap-3">
    <span className="text-label">{label}</span>
    {children}
  </div>
)

export const contents = defineFixture({
  render: () => (
    <div className="flex items-start gap-8 bg-chat-canvas p-6 text-foreground">
      <Labelled label="Quiet Session">
        <div className={card}>
          <DetailSections details={quiet} />
        </div>
      </Labelled>
      <Labelled label="Busy Session">
        <div className={card}>
          <DetailSections details={busy} />
        </div>
      </Labelled>
    </div>
  )
})

function DetailsButton({ details }: { details: Details }) {
  const running = (details.tasks?.running.length ?? 0) + (details.subagents?.running.length ?? 0)
  return (
    <Popover defaultOpen>
      <PopoverTrigger asChild>
        <IconButton
          label="Session details"
          className={cn('text-muted-foreground', running && 'w-auto gap-1.5 px-2 tabular-nums')}
        >
          {running ? (
            <>
              <BackgroundTaskMark />
              <span aria-hidden="true">{running}</span>
            </>
          ) : (
            <SettingsSliderIcon />
          )}
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        // Past its button, to the frame's edge: the space beside the card goes to the conversation.
        alignOffset={-30}
        // The gallery's page can be narrower than this window; the window is what bounds the card.
        avoidCollisions={false}
        aria-label="Session details"
        className={cn(card, 'max-h-(--radix-popover-content-available-height)')}
        // Work in the conversation leaves it open; its button or Escape closes it.
        onInteractOutside={(event) => event.preventDefault()}
        onOpenAutoFocus={(event) => event.preventDefault()}
      >
        <DetailSections details={details} />
      </PopoverContent>
    </Popover>
  )
}

const actions = (details: Details) => (
  <SessionActions
    inspector={<DetailsButton details={details} />}
    sidePanelOpen={false}
    onSidePanelOpenChange={() => undefined}
  />
)

/** Today's floating card, which stays open. The conversation already moves aside for it. */
const beside = (details: Details) =>
  defineFixture({
    width: 1440,
    render: () => (
      // ui-check-ignore spacing-rhythm: stands in for the app's own --inspector-room
      <div className="[&_[data-slot=session-view]]:mr-80">
        <SessionScreen
          sidebar={<ProjectViewSample />}
          timeline={settledTurns}
          composer={{}}
          actionsPreview={actions(details)}
        />
      </div>
    )
  })
export const besideBusy = beside(busy)
export const besideQuiet = beside(quiet)

/** A narrow window: no room beside the conversation, so the card floats over it, as today. */
export const narrow = defineFixture({
  width: 800,
  render: () => (
    <SessionScreen
      collapsed
      sidebar={<ProjectViewSample />}
      timeline={settledTurns}
      composer={{}}
      actionsPreview={actions(busy)}
    />
  )
})
