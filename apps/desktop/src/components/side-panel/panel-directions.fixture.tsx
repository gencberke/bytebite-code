// GEN-310 · Pending. Both designs exercise the same local panel state as the desktop screen.
import { useState } from 'react'
import { SessionScreen } from '@/components/app-shell/session-screen-demo'
import type { ChangedFileView } from '@/components/changes-panel/changes-view'
import { FileTree } from '@/components/files-panel/file-tree'
import { FileViewer } from '@/components/files-panel/file-viewer'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { subagentsInspector } from '@/components/session-inspector/session-inspector-samples'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { providers, sessions } from '@/components/session-list/session-list-samples'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { SubagentsPanel } from '@/components/session-timeline/child-work-panel'
import { ChildWorkGroup, ChildWorkStack } from '@/components/session-timeline/child-work-row'
import { DiffLines } from '@/components/session-timeline/diff-lines'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { TurnChangesLine } from '@/components/session-timeline/turn-changes-line'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionActions } from '@/components/session-view/session-actions'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import {
  BranchIcon,
  ChevronRightMdIcon,
  CompareIcon,
  FileDocumentIcon,
  FoldersIcon,
  RobotIcon,
  SearchIcon,
  SettingsSliderIcon,
  TextWrapIcon
} from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { PanelTabs } from './panel-tabs'
import { filesTab, openTab } from './panel-tabs-samples'
import type { PanelTabView } from './panel-tabs-view'
import { showNewPanelTab, showPanelTool, type SidePanelTab } from './side-panels'
import { useSidePanel } from './use-side-panel'

type Panel = ReturnType<typeof useSidePanel>
type Scene = 'summary' | 'new' | 'changes'
const project = sessions.idempotency.project.name
const branch = sessions.idempotency.branch.name
const files = [
  {
    path: 'payments.rs',
    above: ['fn pay(req: Request) -> Result<Payment> {', '    let account = req.account_id;'],
    before: '    let payment = charge(req)?;',
    lines: ['    let key = (account, req.key);', '    let payment = once(key, || charge(req))?;'],
    below: ['    Ok(payment)', '}']
  },
  {
    path: 'payments.sql',
    above: ['BEGIN;', ''],
    before: 'CREATE INDEX payments_key ON payments (key);',
    lines: ['CREATE UNIQUE INDEX payments_key', '    ON payments (account_id, key);'],
    below: ['', 'COMMIT;']
  },
  {
    path: 'retry.rs',
    above: ['#[test]', 'fn repeated_payment() {', '    let first = submit(&request);'],
    before: '    assert!(first.ok());',
    lines: [
      '    let retry = submit(&request);',
      '    assert_eq!(first.id, retry.id);',
      '    assert_eq!(charges.len(), 1);'
    ],
    below: ['}']
  }
]
const changes: ChangedFileView[] = files.map(({ path, above, before, lines, below }) => ({
  path,
  change: 'modified',
  additions: lines.length,
  deletions: 1,
  hunks: [
    [
      ...above.map((text, i) => ({ kind: 'context' as const, oldNumber: i + 1, newNumber: i + 1, text })),
      { kind: 'removed', oldNumber: above.length + 1, text: before },
      ...lines.map((text, i) => ({ kind: 'added' as const, newNumber: above.length + i + 1, text })),
      ...below.map((text, i) => ({
        kind: 'context' as const,
        oldNumber: above.length + i + 2,
        newNumber: above.length + lines.length + i + 1,
        text
      }))
    ]
  ]
}))
const counts = { additions: changes.reduce((sum, file) => sum + file.additions, 0), deletions: changes.length }
const entries = [
  { title: 'Review the retry path', result: 'A repeated key must return the original payment.', elapsedLabel: '42s' },
  { title: 'Check the unique index', result: 'The key is unique within each account.', elapsedLabel: '28s' }
].map((item) => ({
  child: { ...item, id: item.title, state: 'completed' as const },
  providerMark: <ProviderMark provider={providers.codex} />
}))
const details = {
  ...subagentsInspector,
  model: 'Codex Large · Medium',
  workspace: { name: project, git: { branch }, path: '~/code/' + project },
  changes: { files: changes.length, ...counts },
  subagents: { active: 0, done: entries.length }
}
const tools = {
  changes: { title: 'Changes', icon: CompareIcon, summary: changes.length + ' files' },
  files: { title: 'Files', icon: FoldersIcon, summary: project },
  subagents: { title: 'Subagents', icon: RobotIcon, summary: entries.length + ' done' }
}

function Summary({ panel, compact, initial }: { panel: Panel; compact: boolean; initial: boolean }) {
  const [open, setOpen] = useState(initial)
  const showChanges = () => {
    setOpen(false)
    panel.showTool('changes')
  }
  const showAgents = () => {
    setOpen(false)
    panel.showSubagent()
  }
  if (compact)
    return (
      <SessionInspector
        view={details}
        open={open}
        defaultOpen={initial}
        onOpenChange={setOpen}
        onOpenChanges={showChanges}
        onOpenSubagents={showAgents}
      />
    )
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <IconButton label="Session details">
          <SettingsSliderIcon />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        aria-label="Session details"
        className="flex w-80 flex-col gap-1 p-2"
        onOpenAutoFocus={initial ? (event) => event.preventDefault() : undefined}
      >
        <h3 className="px-2 pt-1 text-xs text-muted-foreground">Changes</h3>
        <RowButton className="h-control-lg px-2 text-row" onClick={showChanges}>
          <BranchIcon className="size-4 shrink-0" />
          <span className="min-w-0 flex-1 truncate" title={project + ' · ' + branch}>
            {project} · {branch}
          </span>
          <ChangeCounts {...counts} />
        </RowButton>
        <h3 className="mx-2 border-t pt-3 text-xs text-muted-foreground">Subagents</h3>
        <RowButton className="h-control-lg px-2 text-row" onClick={showAgents}>
          <ChildWorkStack marks={entries.map((entry) => entry.providerMark)} state="done" />
          {tools.subagents.summary}
          <ChevronRightMdIcon className="ml-auto size-4 text-muted-foreground" />
        </RowButton>
        <div className="mx-2 flex items-center gap-2 border-t pt-3 pb-1 text-xs text-muted-foreground">
          <ProviderMark provider={details.provider} /> {details.provider.name} · {details.model}
        </div>
      </PopoverContent>
    </Popover>
  )
}

function Launcher({ panel, compact }: { panel: Panel; compact: boolean }) {
  const [search, setSearch] = useState('')
  const matches = files.filter((file) => file.path.includes(search.trim().toLowerCase()))
  return (
    <div className={cn('flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4', !compact && 'justify-center pb-24')}>
      <div
        className={cn(
          'flex shrink-0 items-center gap-2 bg-inset px-3 focus-field-within',
          compact ? 'h-control-lg rounded-md' : 'h-12 rounded-full'
        )}
      >
        <SearchIcon className="size-4 shrink-0 text-muted-foreground" />
        <Input
          variant="plain"
          aria-label="Search files"
          placeholder="Search files"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && matches[0]) panel.showFile({ path: matches[0].path })
          }}
        />
      </div>
      {!search && (
        <>
          <h3 className="text-row text-muted-foreground">Open</h3>
          <div className={compact ? 'flex flex-col gap-1' : 'grid grid-cols-2 gap-2'}>
            {(['changes', 'files', 'subagents'] as const).map((id) => {
              const { title, icon: Icon, summary } = tools[id]
              return (
                <RowButton
                  key={id}
                  onClick={() => (id === 'subagents' ? panel.showSubagent() : panel.showTool(id))}
                  className={cn(
                    'text-row',
                    compact
                      ? 'h-control-lg px-2'
                      : 'min-h-24 flex-col items-start justify-between rounded-xl bg-inset p-4',
                    !compact && id === 'subagents' && 'col-span-2 min-h-0 flex-row items-center justify-start'
                  )}
                >
                  <Icon className="size-4 shrink-0 text-muted-foreground" />
                  {title}
                  {compact || id === 'subagents' ? (
                    <span className="ml-auto truncate text-xs text-muted-foreground">{summary}</span>
                  ) : null}
                </RowButton>
              )
            })}
          </div>
        </>
      )}
      <div>
        <h3 className="mb-1 text-xs text-muted-foreground">{search ? 'Matching files' : 'Recent files'}</h3>
        {matches.map((file) => (
          <RowButton
            key={file.path}
            className="h-control-md px-2 text-row"
            onClick={() => panel.showFile({ path: file.path })}
          >
            <FileDocumentIcon className="size-4 text-muted-foreground" />
            {file.path}
          </RowButton>
        ))}
        {!matches.length && (
          <p role="status" className="py-2 text-row text-muted-foreground">
            No matching files
          </p>
        )}
      </div>
    </div>
  )
}

function asTab(tab: SidePanelTab): PanelTabView {
  switch (tab.kind) {
    case 'changes':
      return { id: 'changes', kind: 'changes', title: tools.changes.title, files: changes.length }
    case 'files':
      return filesTab
    case 'new':
      return openTab
    case 'side-chat':
      return { ...tab, title: 'Side chat' }
    case 'subagents':
      return { id: 'subagents', kind: 'subagent', title: tools.subagents.title }
    case 'file':
      return { kind: 'file', path: tab.path, title: tab.path, id: tab.id }
  }
}

function WorkspaceChanges({ panel, compact }: { panel: Panel; compact: boolean }) {
  const [wrap, setWrap] = useState(true)
  const [selected, setSelected] = useState(changes[0])
  const [expanded, setExpanded] = useState(changes.map((file) => file.path))
  if (!selected) return null
  return (
    <div hidden={panel.activeTabId !== 'changes'} className="min-h-0 flex-1 overflow-y-auto px-3 pb-4">
      <div className="flex items-center gap-2 px-1 pt-3">
        <h3 className="flex-1 text-reading font-medium">Uncommitted changes</h3>
        {!compact && (
          <Button
            variant="ghost"
            size="xs"
            className="text-muted-foreground"
            onClick={() => setExpanded(expanded.length ? [] : changes.map((file) => file.path))}
          >
            {expanded.length ? 'Collapse all' : 'Expand all'}
          </Button>
        )}
        <IconButton size="xs" label="Wrap lines" aria-pressed={wrap} onClick={() => setWrap(!wrap)}>
          <TextWrapIcon />
        </IconButton>
      </div>
      <div className="flex items-center gap-2 px-1 pt-1 pb-4 text-xs text-muted-foreground">
        <BranchIcon className="size-3.5 shrink-0" />
        <span className="min-w-0 flex-1 truncate">{branch}</span>
        {tools.changes.summary}
        <ChangeCounts {...counts} />
      </div>
      {compact ? (
        <>
          <nav aria-label="Changed files">
            {changes.map((file) => (
              <RowButton
                key={file.path}
                className="h-control-lg px-2 text-row"
                current={file === selected}
                aria-current={file === selected ? 'true' : undefined}
                onClick={() => setSelected(file)}
              >
                <FileDocumentIcon className="size-4 shrink-0 text-muted-foreground" />
                <span className="flex-1 truncate">{file.path}</span>
                <ChangeCounts {...file} />
              </RowButton>
            ))}
          </nav>
          <section aria-label={selected.path} className="mt-4">
            <div className="flex items-center justify-between px-1 pb-2">
              <h4 className="truncate text-row font-medium">{selected.path}</h4>
              <Button size="xs" variant="secondary" onClick={() => panel.showFile({ path: selected.path })}>
                Open file
              </Button>
            </div>
            <DiffLines key={selected.path} hunks={selected.hunks} wrap={wrap} className="py-2" />
          </section>
        </>
      ) : (
        <div className="flex flex-col gap-2">
          {changes.map((file) => {
            const open = expanded.includes(file.path)
            return (
              <section key={file.path} aria-label={file.path}>
                <div className="flex items-center gap-1">
                  <RowButton
                    aria-expanded={open}
                    onClick={() =>
                      setExpanded(open ? expanded.filter((path) => path !== file.path) : [...expanded, file.path])
                    }
                    className="h-control-lg flex-1 px-1 text-row"
                  >
                    <ChevronRightMdIcon className={cn('size-4 shrink-0 text-muted-foreground', open && 'rotate-90')} />
                    <span className="flex-1 truncate font-medium">{file.path}</span>
                    <ChangeCounts {...file} />
                  </RowButton>
                  <IconButton size="xs" label={'Open ' + file.path} onClick={() => panel.showFile({ path: file.path })}>
                    <FileDocumentIcon />
                  </IconButton>
                </div>
                {open && <DiffLines hunks={file.hunks} wrap={wrap} className="py-2" />}
              </section>
            )
          })}
        </div>
      )}
    </div>
  )
}

function PanelContent({
  panel,
  compact,
  compactLauncher
}: {
  panel: Panel
  compact: boolean
  compactLauncher: boolean
}) {
  const [wrap, setWrap] = useState(false)
  const active = panel.tabs.find((tab) => tab.id === panel.activeTabId)
  const file = active?.kind === 'file' ? files.find((item) => item.path === active.path) : undefined
  return (
    <div
      className={cn(
        'flex min-h-0 flex-1 flex-col',
        !compact && '[&_[data-slot=panel-tab][data-current=true]]:bg-inset [&_[data-slot=panel-tab]]:min-w-32'
      )}
    >
      <PanelTabs
        tabs={panel.tabs.map(asTab)}
        currentId={panel.activeTabId}
        onSelect={panel.selectTab}
        onCloseTab={panel.closeTab}
        onMoveTab={panel.moveTab}
        onNewTab={panel.showNew}
        onClosePanel={panel.close}
      >
        {panel.tabs.some((tab) => tab.kind === 'changes') && <WorkspaceChanges panel={panel} compact={compact} />}
        {active?.kind === 'changes' ? null : active?.kind === 'subagents' ? (
          <SubagentsPanel
            entries={entries}
            selectedId={active.childId}
            onSelect={panel.showSubagent}
            onBack={() => panel.showSubagent()}
          />
        ) : active?.kind === 'files' ? (
          <FileTree
            state={{
              kind: 'ready',
              rows: files.map(({ path }, i) => ({
                name: path,
                id: path,
                depth: 0,
                kind: 'file',
                position: i + 1,
                siblings: files.length,
                change: 'modified'
              }))
            }}
            onOpen={(row) => panel.showFile({ path: row.id })}
          />
        ) : file ? (
          <FileViewer
            view={{
              path: file.path,
              wrap,
              editor: 'VS Code',
              state: {
                kind: 'text',
                lines: [...file.above, ...file.lines, ...file.below].map((text, i) => ({ number: i + 1, text }))
              }
            }}
            onWrapChange={setWrap}
          />
        ) : (
          <Launcher panel={panel} compact={compactLauncher} />
        )}
      </PanelTabs>
    </div>
  )
}

function Preview({
  compact = false,
  compactLauncher = compact,
  scene,
  translucent = false
}: {
  compactLauncher?: boolean
  compact?: boolean
  scene: Scene
  translucent?: boolean
}) {
  const panel = useSidePanel('preview', {
    initial:
      scene === 'summary'
        ? {}
        : scene === 'new'
          ? showNewPanelTab({}, 'preview')
          : showPanelTool(showPanelTool({}, 'preview', 'files'), 'preview', 'changes')
  })
  return (
    <SessionScreen
      shellPanel
      translucent={translucent}
      sidebar={<ProjectViewSample />}
      composer={{ codex: true }}
      actionsPreview={
        <SessionActions
          inspector={<Summary panel={panel} compact={compact} initial={scene === 'summary'} />}
          sidePanelOpen={panel.open}
          onSidePanelOpenChange={panel.toggle}
        />
      }
      panelPreview={
        panel.open ? <PanelContent panel={panel} compact={compact} compactLauncher={compactLauncher} /> : null
      }
      timeline={
        <SessionTurn
          user={
            <UserMessage
              message={{
                ...prompt,
                text: 'Add idempotency keys to payments. Check retries and make sure different accounts can reuse a key.'
              }}
            />
          }
          bar={{ ...bars.completed, model: 'Codex Large' }}
          defaultExpanded
          work={
            <ChildWorkGroup
              defaultExpanded
              items={entries.map((entry) => ({ ...entry, onSelect: () => panel.showSubagent(entry.child.id) }))}
            />
          }
          answer={
            <AssistantMessage
              showControls
              message={{
                timeLabel: '1:54 PM',
                text: 'Repeated requests now return the **original payment**. The key is scoped to the account, so another account can use the same value.\n\n- Added a unique index on `(account_id, key)`.\n- Covered the retry path with a test that checks for a single charge.'
              }}
            />
          }
          changes={
            <TurnChangesLine
              changes={{ kind: 'edited', fileCount: changes.length, ...counts }}
              onOpen={() => panel.showTool('changes')}
            />
          }
        />
      }
    />
  )
}

export const unifiedSummary = defineFixture({ width: 1280, render: () => <Preview scene="summary" /> })
export const layeredSummary = defineFixture({ width: 1280, render: () => <Preview scene="summary" compact /> })
export const unifiedNewTab = defineFixture({ width: 1280, render: () => <Preview scene="new" /> })
export const layeredNewTab = defineFixture({ width: 1280, render: () => <Preview scene="new" compact /> })
export const unifiedChanges = defineFixture({ width: 1280, render: () => <Preview scene="changes" /> })
export const layeredChanges = defineFixture({ width: 1280, render: () => <Preview scene="changes" compact /> })
export const translucentNewTab = defineFixture({ width: 1280, render: () => <Preview scene="new" translucent /> })
export const translucentChanges = defineFixture({ width: 1280, render: () => <Preview scene="changes" translucent /> })

export const glassCompactNewTab = defineFixture({
  width: 1280,
  render: () => <Preview scene="new" compact translucent />
})

export const glassCompactChanges = defineFixture({
  width: 1280,
  render: () => <Preview scene="changes" compact translucent />
})

const selected = (scene: Scene, translucent = false) =>
  defineFixture({
    width: 1280,
    render: () => <Preview scene={scene} compactLauncher translucent={translucent} />
  })
export const selectedNewTab = selected('new')
export const selectedSummary = selected('summary')
export const selectedChanges = selected('changes')
export const glassNewTab = selected('new', true)
export const glassSummary = selected('summary', true)
export const glassChanges = selected('changes', true)
