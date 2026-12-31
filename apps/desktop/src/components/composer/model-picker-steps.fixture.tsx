// PLANNED (D-106, approved by the owner 2026-12-31): the model picker's two steps,
// with every provider's models in one list. The app does not do this
// yet. Delete this preview when it is built.
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { NewSessionLaunch, newSessionPlaceholder } from '@/components/new-session/new-session-launch'
import { gitProject, projectList } from '@/components/new-session/new-session-samples'
import { ProjectPicker } from '@/components/new-session/project-picker'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { Button } from '@/components/ui/button'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowRotateCcwIcon, CheckLgIcon, ChevronRightMdIcon, LockIcon, XIcon } from '@/components/ui/icons'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { CardComposer } from './card-composer'
import { runtimeModes } from './composer-samples'
import {
  EffortStream,
  longCatalog,
  ModeToggles,
  ProviderFilter,
  signedOut,
  usePicker,
  type DraftModel,
  type PickerOptions,
  type PickerState
} from './model-picker-parts'
import { RuntimeModePicker } from './runtime-mode-picker'

type Step = 'effort' | 'models'
type StepsProps = PickerOptions & {
  initialStep?: Step
  initialFilters?: string[]
  filterOpen?: boolean
  /** A started Session keeps its provider (D-6): only its models, and nothing to filter. */
  startedWith?: string
}

const canTune = (model: DraftModel) => !!(model.efforts || model.modes)

/** What the chosen model does: its name leads back to the list, its effort is the one thing to drag. */
function EffortStep({
  picker,
  takeFocus,
  onShowModels
}: {
  picker: PickerState
  takeFocus: boolean
  onShowModels: () => void
}) {
  const { owner, model, effort, active } = picker
  const panel = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!takeFocus) return
    // Radix registers the slider thumb after the panel's first render.
    const frame = requestAnimationFrame(() => panel.current?.querySelector<HTMLElement>('[role="slider"]')?.focus())
    return () => cancelAnimationFrame(frame)
  }, [takeFocus])

  return (
    <div ref={panel} className="flex flex-col gap-1 p-2">
      <div className="flex items-center gap-1">
        <Button
          variant="ghost"
          size="sm"
          aria-label={`Change model, ${model.label}`}
          onClick={onShowModels}
          className="min-w-0 shrink px-1.5"
        >
          <ProviderMark provider={owner.provider} />
          <span className="truncate">{model.label}</span>
          <ChevronRightMdIcon className="text-muted-foreground" />
        </Button>
        <span className="ml-auto flex shrink-0 items-center gap-1 pr-2">
          {effort && effort.id !== 'high' ? (
            <IconButton
              size="xs"
              label="Reset to High"
              className="text-muted-foreground"
              onClick={() => picker.setEffortId('high')}
            >
              <ArrowRotateCcwIcon />
            </IconButton>
          ) : null}
          <span className="text-row font-medium">{effort?.label}</span>
        </span>
      </div>
      {effort && model.efforts ? (
        <EffortStream levels={model.efforts} valueId={effort.id} onValueChange={picker.setEffortId} />
      ) : null}
      {model.modes ? (
        // Two pixels in, so the marks sit under the provider's.
        <div className="pl-0.5">
          <ModeToggles modes={model.modes} activeIds={active.map((mode) => mode.id)} onToggle={picker.toggleMode} />
        </div>
      ) : null}
    </div>
  )
}

function ModelStep({
  picker,
  initialFilters = [],
  filterOpen = false,
  startedWith,
  takeFocus,
  onChoose
}: StepsProps & { picker: PickerState; takeFocus: boolean; onChoose: (model: DraftModel) => void }) {
  const { list, owner, model } = picker
  const [filters, setFilters] = useState(initialFilters)
  const [open, setOpen] = useState(filterOpen)
  const rows = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const box = rows.current
    const chosen = box?.querySelector('[data-chosen]')
    if (!box || !chosen) return
    // Only the list scrolls: scrollIntoView would move the page behind the popover too.
    const row = chosen.getBoundingClientRect()
    const frame = box.getBoundingClientRect()
    if (row.bottom <= frame.bottom) return
    // From its provider's heading where that fits, otherwise a few whole rows above it.
    const group = chosen.closest('[data-slot="command-group"]')!.getBoundingClientRect()
    const top = row.bottom - group.top <= frame.height ? group.top : row.top - 3 * row.height
    box.scrollTop += top - frame.top - 4
  }, [])
  const canFilter = !startedWith && list.length > 1
  const shown = startedWith
    ? list.filter((entry) => entry.id === startedWith)
    : list.filter((entry) => !filters.length || filters.includes(entry.id))

  return (
    <>
      {canFilter ? (
        <ProviderFilter
          list={list}
          filters={filters}
          open={open}
          onOpenChange={setOpen}
          onToggle={(id) =>
            setFilters((current) => (current.includes(id) ? current.filter((entry) => entry !== id) : [...current, id]))
          }
        />
      ) : null}
      <Command loop defaultValue={`${owner.provider.name} ${model.label}`} className="min-h-0">
        <div className="relative">
          <CommandInput
            autoFocus={takeFocus}
            placeholder="Search models"
            className={cn(filters.length > 0 && 'pr-24')}
          />
          {filters.length > 0 ? (
            // With the column away, the field still says that the list is narrowed.
            <span className="absolute inset-y-0 right-1.5 flex items-center gap-1.5">
              {list
                .filter((entry) => filters.includes(entry.id))
                .map((entry) => (
                  <ProviderMark key={entry.id} provider={entry.provider} />
                ))}
              <IconButton
                size="xs"
                label="Show every provider"
                className="text-muted-foreground"
                onClick={() => setFilters([])}
              >
                <XIcon />
              </IconButton>
            </span>
          ) : null}
        </div>
        {/* One height while the list can be filtered, so a filter never resizes the card under the pointer. */}
        <CommandList ref={rows} className={cn('px-2', canFilter ? 'h-58' : 'max-h-58')}>
          <CommandEmpty>No model matches.</CommandEmpty>
          {shown.map((entry) => (
            <CommandGroup
              key={entry.id}
              className="not-first:mt-1"
              heading={
                <span className="flex items-center gap-2">
                  <ProviderMark
                    provider={entry.provider}
                    className={cn('size-4 items-center justify-center', entry.unavailable && 'opacity-50')}
                  />
                  {entry.provider.name}
                </span>
              }
            >
              {entry.unavailable ? (
                <p className="py-1 pr-2 pl-8 text-xs text-muted-foreground">{entry.unavailable}</p>
              ) : (
                entry.models.map((candidate) => (
                  <CommandItem
                    key={candidate.id}
                    value={`${entry.provider.name} ${candidate.label}`}
                    data-chosen={candidate.id === model.id ? '' : undefined}
                    onSelect={() => onChoose(candidate)}
                    className="pl-8"
                  >
                    <span className="min-w-0 flex-1 truncate">{candidate.label}</span>
                    <CheckLgIcon className={cn('text-current', candidate.id !== model.id && 'invisible')} />
                  </CommandItem>
                ))
              )}
            </CommandGroup>
          ))}
        </CommandList>
      </Command>
      {startedWith ? (
        <p className="flex items-center gap-1.5 border-t px-3 py-2 text-xs text-muted-foreground">
          <LockIcon className="size-3 shrink-0" />
          Other providers need a new session.
        </p>
      ) : null}
    </>
  )
}

/** As today: open on the model's effort, its name opens the list, and a choice there leads to its effort. */
function PickerSteps({ picker, onDone, ...props }: StepsProps & { picker: PickerState; onDone?: () => void }) {
  const [step, setStep] = useState<Step>(props.initialStep ?? (canTune(picker.model) ? 'effort' : 'models'))
  // Several samples share a page, so a step takes the focus only once the user has moved to it.
  const [moved, setMoved] = useState(false)
  const go = (next: Step) => {
    setMoved(true)
    setStep(next)
  }
  return (
    <div className="relative flex min-h-0 flex-col">
      {step === 'effort' ? (
        <EffortStep picker={picker} takeFocus={moved} onShowModels={() => go('models')} />
      ) : (
        <ModelStep
          {...props}
          picker={picker}
          takeFocus={moved}
          onChoose={(model) => {
            if (model.id !== picker.model.id) picker.chooseModel(model)
            if (canTune(model)) go('effort')
            else onDone?.()
          }}
        />
      )}
    </div>
  )
}

/** The open picker by itself, with room on its left for the filter. */
function OpenPicker({ label, ...props }: StepsProps & { label: string }) {
  const picker = usePicker(props)
  return (
    <figure className="flex flex-col gap-3 pl-12">
      <figcaption className="text-label">{label}</figcaption>
      <div className="surface-floating w-72">
        <PickerSteps {...props} picker={picker} />
      </div>
    </figure>
  )
}

/** The picker on the composer's chip, which stays as it is today. */
function ChipPicker(props: StepsProps) {
  const picker = usePicker(props)
  const [open, setOpen] = useState(true)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="xs" className="max-w-80">
          <ProviderMark provider={picker.owner.provider} />
          <span className="truncate">
            <span className="text-chat-foreground">{picker.model.label}</span>
            {['', ...picker.summary].join(' · ')}
          </span>
        </Button>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className="flex max-h-(--radix-popover-content-available-height) w-72 flex-col p-0"
        onOpenAutoFocus={(event) => event.preventDefault()}
        onFocusOutside={(event) => event.preventDefault()}
      >
        <PickerSteps {...props} picker={picker} onDone={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  )
}

function DraftComposer(props: StepsProps) {
  const [draft, setDraft] = useState('')
  const [mode, setMode] = useState('ask')
  return (
    <CardComposer
      draft={draft}
      onDraftChange={setDraft}
      placeholder={props.startedWith ? undefined : newSessionPlaceholder}
      turn="idle"
      sendMode="send"
      attachments={[]}
      onAttach={() => undefined}
      onRemoveAttachment={() => undefined}
      onSend={() => undefined}
      onStop={() => undefined}
      model={<ChipPicker {...props} />}
      workMode={<RuntimeModePicker modes={runtimeModes} modeId={mode} onModeChange={setMode} iconOnly />}
    />
  )
}

const Row = ({ children }: { children: ReactNode }) => (
  <div className="flex items-start gap-6 bg-chat-canvas p-6 text-foreground">{children}</div>
)

/** The two steps, then the filter out with one provider on. */
export const overview = defineFixture({
  render: () => (
    <Row>
      <OpenPicker label="Opens on the model's effort" />
      <OpenPicker label="Its name opens the models" initialStep="models" />
      <OpenPicker
        label="Filter out, Codex on"
        initialStep="models"
        initialModel="codex-large"
        initialFilters={['codex']}
        filterOpen
      />
    </Row>
  )
})
export const modes = defineFixture({
  render: () => (
    <Row>
      <OpenPicker label="Claude, Ultracode on" initialModes={['ultracode']} initialEffort="xhigh" />
      <OpenPicker label="Codex, Fast on" initialModel="codex-large" initialEffort="medium" initialModes={['fast']} />
      <OpenPicker label="Codex, Persistent on" initialModel="codex-large" initialEffort="persistent" />
    </Row>
  )
})
export const otherStates = defineFixture({
  render: () => (
    <Row>
      <OpenPicker label="Started Session" initialStep="models" startedWith="claude" />
      <OpenPicker
        label="A provider that is not signed in"
        initialStep="models"
        list={signedOut}
        initialModel="codex-mini"
      />
      <OpenPicker label="Long catalog, no effort" list={longCatalog} initialModel="minimax-m3" />
    </Row>
  )
})

const NewSessionWindow = (props: StepsProps) => (
  <SessionScreen
    sidebar={<ProjectViewSample />}
    newSessionOpen
    center={
      <NewSessionLaunch
        location={gitProject}
        checkoutLead="on"
        checkout="main"
        place={
          <ProjectPicker
            projects={projectList}
            location={gitProject}
            onProjectChange={() => undefined}
            onChooseFolder={() => undefined}
            onAddProject={() => undefined}
          />
        }
        composer={<DraftComposer {...props} />}
      />
    }
  />
)
export const inNewSession = defineFixture({ width: 1160, render: () => <NewSessionWindow /> })
/** The same window one step on, to judge the list and the filter's tab in place. */
export const inNewSessionModels = defineFixture({
  width: 1160,
  render: () => <NewSessionWindow initialStep="models" />
})
export const inSession = defineFixture({
  width: 1160,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      timeline={settledTurns}
      composer={{}}
      composerPreview={<DraftComposer startedWith="claude" />}
    />
  )
})
