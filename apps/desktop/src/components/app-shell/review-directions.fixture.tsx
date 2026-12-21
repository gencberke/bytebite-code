import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { chartWindow } from '@/components/attachments/window-capture-samples'
import { CapturePreview } from '@/components/attachments/capture-preview'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ImportPreview } from '@/components/session-list/import-preview'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { projects, providers, sessions } from '@/components/session-list/session-list-samples'
import { SessionRow } from '@/components/session-list/session-row'
import { SessionTabStrip } from '@/components/session-tabs/session-tab-strip'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionView } from '@/components/session-view/session-view'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import {
  ArrowRotateCcwIcon,
  ComposeEditSquareIcon,
  DotsHorizontalIcon,
  MoonIcon,
  SunIcon,
  SidebarFloatingRightIcon
} from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { AppShell } from './app-shell'
import { NavigationButtons } from './navigation-buttons'
import { SidebarContent } from './sidebar-content'
import { SidebarNavButton } from './sidebar-nav-button'
import { SidebarSearchButton } from './sidebar-search-button'

// GEN-345 and GEN-346. The gallery alone mounts this sample. The app frame
// gives the designs their actual surroundings without starting a connection.
const layouts = { dialog: 'A · Dialog', local: 'B · In place', panel: 'C · Panel' }
type Layout = keyof typeof layouts
type Flow = 'Import' | 'Capture'
const project = projects.bytebiteCode
const session = { ...sessions.engineIpc, ...chartWindow.session, state: 'idle' as const, provider: providers.codex }
const tabs = [session, { ...sessions.designReference, id: 'design' }]
const noop = () => {}
const narrow = window.matchMedia('(max-width: 940px)')
function subscribe(notify: () => void) {
  narrow.addEventListener('change', notify)
  return () => narrow.removeEventListener('change', notify)
}

const timeline = (
  <>
    <SessionTurn
      user={<UserMessage message={{ ...prompt, text: 'What slows down the Changes panel in larger projects?' }} />}
      work={null}
      bar={bars.completed}
      answer={
        <AssistantMessage
          message={{
            timeLabel: '10:33 AM',
            text: 'Opening the panel reads the patch for every changed file. The list only needs file names and line counts.\n\nWe can load the patch when you expand a file and keep the list ready while it loads.'
          }}
        />
      }
    />
    <SessionTurn
      user={
        <UserMessage
          message={{
            ...prompt,
            timeLabel: '10:38 AM',
            text: 'Make that change and check how long the panel takes to open.'
          }}
        />
      }
      work={null}
      bar={bars.completed}
      answer={
        <AssistantMessage
          message={{
            timeLabel: '10:41 AM',
            text: 'The panel now loads patches on demand. With 100 changed files, opening it took **424 ms**, down from **1,653 ms**.\n\nI saved the results from five runs in Chartbook.'
          }}
        />
      }
    />
  </>
)

function Preview({
  initialFlow,
  initialLayout,
  controls
}: {
  initialFlow: Flow
  initialLayout: Layout
  controls?: boolean
}) {
  const [flow, setFlow] = useState(initialFlow)
  const [layout, setLayout] = useState(initialLayout)
  const [round, setRound] = useState(0)
  const [open, setOpen] = useState(true)
  const [result, setResult] = useState('')
  const reset = useRef<HTMLButtonElement>(null)
  const surface = useRef<HTMLElement>(null)
  const [dark, setDark] = useState(document.documentElement.classList.contains('dark'))
  const standalone = location.protocol === 'file:' || new URLSearchParams(location.search).get('bare') === '1'
  useEffect(() => {
    if (standalone && open) surface.current?.focus({ preventScroll: true })
  }, [standalone, open, round])
  const compact = useSyncExternalStore(subscribe, () => narrow.matches)

  function restart() {
    setRound((value) => value + 1)
    setOpen(true)
    setResult('')
  }
  function finish(summary = '') {
    setResult(summary)
    setOpen(false)
    reset.current?.focus()
  }
  const context = flow === 'Import' ? 'Import sessions' : 'Review capture'
  const panel = layout === 'panel' && !compact
  const atProject = layout === 'local' && !compact && flow === 'Import'
  const local = layout === 'local' && flow === 'Capture'
  const review = open ? (
    <section
      aria-label={context}
      tabIndex={-1}
      ref={surface}
      data-review={flow}
      key={round}
      className={cn(
        'flex min-h-0 min-w-0 flex-col overflow-hidden text-foreground',
        panel ? 'h-full bg-sidebar' : 'surface-floating max-h-full w-full',
        !panel &&
          (flow === 'Import' ? (layout === 'local' ? 'max-w-md' : 'max-w-lg') : local ? 'max-w-3xl' : 'max-w-xl')
      )}
    >
      {flow === 'Import' ? (
        <ImportPreview
          layout={layout === 'panel' && compact ? 'dialog' : layout}
          project={project.name}
          onClose={finish}
        />
      ) : (
        <CapturePreview
          layout={layout === 'panel' && compact ? 'dialog' : layout}
          view={chartWindow}
          onClose={finish}
        />
      )}
    </section>
  ) : null
  const background = (
    <AppShell
      className="min-w-0 flex-1"
      sidebarCollapsed={compact}
      onSidebarCollapsedChange={noop}
      covered={open && !panel}
      navigation={<NavigationButtons canGoBack canGoForward={false} onBack={noop} onForward={noop} />}
      sidebar={
        <SidebarContent
          actions={<SidebarSearchButton />}
          nav={
            <SidebarNavButton
              icon={ComposeEditSquareIcon}
              label="New session"
              shortcut="new-session"
              current={false}
              onSelect={noop}
            />
          }
        >
          <SessionSection label="Projects">
            <div className="relative">
              {atProject && open && (
                <span className="absolute top-1 right-1 flex size-control-xs items-center justify-center rounded-md bg-sidebar-accent">
                  <DotsHorizontalIcon className="size-4" />
                </span>
              )}
              <ProjectGroup project={project} onNewSession={noop}>
                <SessionRow underProject session={session} current />
                <SessionRow underProject session={sessions.designReference} />
                <SessionRow underProject session={sessions.engineIpc} />
              </ProjectGroup>
            </div>
            <ProjectGroup project={projects.ledger} onNewSession={noop}>
              <SessionRow underProject session={sessions.idempotency} />
              <SessionRow underProject session={sessions.flakyTest} />
            </ProjectGroup>
          </SessionSection>
        </SidebarContent>
      }
      tabs={<SessionTabStrip tabs={tabs} currentId={session.id} onClose={noop} onNewTab={noop} onSelect={noop} />}
      titlebarActions={
        <IconButton label="Side panel" aria-pressed={panel}>
          <SidebarFloatingRightIcon />
        </IconButton>
      }
      statusBar={<StatusBarDemo />}
    >
      <SessionView
        timeline={timeline}
        composer={
          <div className="relative">
            {local && review ? (
              <div className="absolute inset-x-0 bottom-full mb-2 flex max-h-[calc(100dvh-15rem)] justify-center">
                {review}
              </div>
            ) : null}
            <div inert>
              <ComposerDemo
                codex
                draft="Compare these results with the previous build."
                attachments={
                  !open && result && flow === 'Capture'
                    ? [
                        {
                          id: chartWindow.id,
                          name: chartWindow.title,
                          kind: 'image',
                          status: 'ready',
                          previewUrl: chartWindow.imageUrl
                        }
                      ]
                    : []
                }
                key={result}
              />
            </div>
          </div>
        }
      />
    </AppShell>
  )
  return (
    <div
      className="flex h-dvh w-screen max-w-full flex-col bg-background text-foreground"
      onKeyDown={(event) => {
        if (open && event.key === 'Escape' && !event.defaultPrevented) finish()
      }}
    >
      {controls && (
        <div className="flex shrink-0 flex-wrap items-center gap-1 border-b px-2 py-1.5">
          <span className="mr-2 hidden text-xs text-muted-foreground lg:inline">Sample data</span>
          {(['Import', 'Capture'] as const).map((name) => (
            <Button
              key={name}
              variant="ghost"
              size="sm"
              aria-pressed={flow === name}
              onClick={() => {
                setFlow(name)
                restart()
              }}
            >
              {name}
            </Button>
          ))}
          <div className="mx-1 h-4 w-px bg-border" />
          {(Object.keys(layouts) as Layout[]).map((name) => (
            <Button
              key={name}
              size="sm"
              variant={layout === name ? 'default' : 'ghost'}
              aria-pressed={layout === name}
              onClick={() => {
                setLayout(name)
                restart()
              }}
            >
              {layouts[name]}
            </Button>
          ))}
          <div className="ml-auto flex items-center">
            {standalone && (
              <IconButton
                label={dark ? 'Switch to light' : 'Switch to dark'}
                onClick={() => {
                  setDark(document.documentElement.classList.toggle('dark'))
                }}
              >
                {dark ? <SunIcon /> : <MoonIcon />}
              </IconButton>
            )}
            <IconButton ref={reset} label="Restart demo" onClick={restart}>
              <ArrowRotateCcwIcon />
            </IconButton>
          </div>
        </div>
      )}
      <div className="relative flex min-h-0 flex-1 overflow-hidden bg-sidebar">
        <div className="flex min-w-0 flex-1" inert={!local || !open}>
          {background}
        </div>
        {/* Keep the preview mounted when a narrow window turns a panel into a dialog. */}
        {review && !local && (
          <div
            className={cn(
              panel
                ? 'w-2/5 max-w-112 border-l'
                : atProject
                  ? 'absolute top-36 right-0 bottom-0 left-72 z-10 flex items-start'
                  : 'absolute inset-0 z-10 flex items-center justify-center bg-scrim p-4'
            )}
          >
            {review}
          </div>
        )}
        {!open && (
          <div className="absolute inset-x-2 top-3 z-10 flex justify-center">
            <div role="status" className="surface-floating flex items-center gap-3 py-2 pr-2 pl-4 text-row">
              {result || 'Preview closed'}
              <Button variant="secondary" size="sm" onClick={restart}>
                Restart demo
              </Button>
            </div>
          </div>
        )}
      </div>
    </div>
  )
}

function example(initialFlow: Flow, initialLayout: Layout, controls = false) {
  return defineFixture({
    render: () => <Preview initialFlow={initialFlow} initialLayout={initialLayout} controls={controls} />
  })
}

export const compare = example('Import', 'dialog', true)
export const importDialog = example('Import', 'dialog')
export const importLocal = example('Import', 'local')
export const importPanel = example('Import', 'panel')
export const captureDialog = example('Capture', 'dialog')
export const captureLocal = example('Capture', 'local')
export const capturePanel = example('Capture', 'panel')
