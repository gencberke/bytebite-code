// PLANNED (D-106, approved by the owner 2026-12-31): the parts of the model picker,
// with the effort drawn as a current of characters. The app does not do this
// yet. Delete this preview when it is built.
import { useEffect, useRef, useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { providers } from '@/components/session-list/session-list-samples'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { CheckLgIcon, PlusIcon } from '@/components/ui/icons'
import { Slider } from '@/components/ui/slider'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import { motionReduced } from '@/lib/motion-preference'
import type { EffortLevelView } from './composer-view'

export type Mode = {
  id: string
  label: string
  cost: string
}
export type DraftModel = { id: string; label: string; efforts?: EffortLevelView[]; modes?: Mode[] }
export type DraftProvider = { id: string; provider: ProviderView; models: DraftModel[]; unavailable?: string }

const levels = (...ids: string[]): EffortLevelView[] =>
  ids.map((id) => ({ id, label: id === 'xhigh' ? 'Extra high' : id[0]!.toUpperCase() + id.slice(1) }))
const ultracode: Mode = {
  id: 'ultracode',
  label: 'Ultracode',
  cost: 'Runs several agents on big tasks. Uses more tokens.'
}
const fast: Mode = { id: 'fast', label: 'Fast', cost: 'Quicker replies for 2 to 2.5 times the usage.' }
/** Codex reports this as its last effort value, not as a switch: it stands in for a level. */
const PERSISTENT = 'persistent'

// Sample names. The real list comes from each provider's catalog.
export const catalog: DraftProvider[] = [
  {
    id: 'claude',
    provider: providers.claude,
    models: [
      { id: 'opus', label: 'Opus 5.5', efforts: levels('low', 'medium', 'high', 'xhigh', 'max'), modes: [ultracode] },
      { id: 'sonnet', label: 'Sonnet 5.5', efforts: levels('low', 'medium', 'high') },
      { id: 'haiku', label: 'Haiku 5.5' }
    ]
  },
  {
    id: 'codex',
    provider: providers.codex,
    models: [
      {
        id: 'codex-large',
        label: 'Codex Large',
        efforts: levels('low', 'medium', 'high', 'xhigh', 'max', 'ultra', PERSISTENT),
        modes: [fast]
      },
      { id: 'codex-mini', label: 'Codex Mini', efforts: levels('low', 'medium', 'high', 'xhigh', 'max'), modes: [fast] }
    ]
  },
  {
    id: 'antigravity',
    provider: providers.antigravity,
    models: [
      { id: 'gemini-pro', label: 'Gemini Pro', efforts: levels('low', 'high') },
      { id: 'gemini-flash', label: 'Gemini Flash' }
    ]
  },
  {
    id: 'opencode',
    provider: providers.opencode,
    models: [
      { id: 'big-pickle', label: 'opencode/big-pickle' },
      { id: 'deepseek', label: 'opencode/deepseek-v4.1-flash-free' }
    ]
  }
]
export const signedOut = catalog.map((entry) =>
  entry.id === 'antigravity' ? { ...entry, unavailable: 'Not signed in. Sign in under Settings → Providers.' } : entry
)
export const longCatalog = catalog.map((entry) =>
  entry.id === 'opencode'
    ? {
        ...entry,
        models: [
          ...entry.models,
          ...['glm-5.2', 'kimi-k3', 'minimax-m3', 'qwen4-coder', 'grok-code', 'gpt-oss-240b', 'mistral-large-4'].map(
            (name) => ({ id: name, label: `opencode/${name}` })
          )
        ]
      }
    : entry
)

export type PickerOptions = {
  list?: DraftProvider[]
  initialModel?: string
  initialEffort?: string
  initialModes?: string[]
}

export function usePicker({
  list = catalog,
  initialModel = 'opus',
  initialEffort = 'high',
  initialModes = []
}: PickerOptions = {}) {
  const [modelId, setModelId] = useState(initialModel)
  const [effortId, setEffortId] = useState(initialEffort)
  const [modes, setModes] = useState(initialModes)
  const owner = list.find((entry) => entry.models.some((model) => model.id === modelId)) ?? list[0]!
  const model = owner.models.find((candidate) => candidate.id === modelId) ?? owner.models[0]!
  const active = (model.modes ?? []).filter((mode) => modes.includes(mode.id))
  // A model without the last level falls back to High, never up to its most expensive one.
  const effort =
    model.efforts?.find((level) => level.id === effortId) ??
    model.efforts?.find((level) => level.id === 'high') ??
    model.efforts?.at(-1)
  const summary = [effort?.label, ...active.map((mode) => mode.label)]
  return {
    list,
    owner,
    model,
    effort,
    active,
    summary: summary.filter((label) => label !== undefined),
    chooseModel: (next: DraftModel) => {
      setModelId(next.id)
      // A mode spends more, so it never follows the user to another model on its own.
      setModes([])
      if (effortId === PERSISTENT) setEffortId('high')
    },
    setEffortId,
    toggleMode: (id: string) =>
      setModes((current) => (current.includes(id) ? current.filter((mode) => mode !== id) : [...current, id]))
  }
}
export type PickerState = ReturnType<typeof usePicker>

/** The scale's length in characters, rounded so that every stop falls on one. */
const SPAN = 36
/** Characters before the first stop, so that the first level has a current of its own. */
const LEAD = 4
const ROW_PITCH = 6.5
const SIZE = 10
const RAMP = '.-~=+*#%@'
/** The stream moves only as an answer to a change, then rests. */
const FLOW_FRAMES = 12
const FRAME_MS = 85

const grain = (x: number, y: number) => {
  const value = Math.sin(x * 12.9898 + y * 78.233) * 43758.5453
  return value - Math.floor(value)
}
/** Smooth along the stream, so neighbouring characters form streaks instead of noise. */
const streak = (u: number, row: number) => {
  const at = u / 3.5 + row * 0.37
  const cell = Math.floor(at)
  const part = at - cell
  const ease = part * part * (3 - 2 * part)
  return grain(cell, row) * (1 - ease) + grain(cell + 1, row) * ease
}

/** Characters from one crest to the next. */
const WAVELENGTH = 10
const swell = (x: number, shift = 0) => Math.sin(((x + shift) / WAVELENGTH) * 2 * Math.PI)

/** `lift` moves a character off its line, in pixels, so that the current rolls. */
type Glyph = { x: number; row: number; mark: string; ink: number; lift?: number }

/** The stream up to `wall`, and the splash where it hits. Stops are kept clear on the middle line. */
function streamGlyphs(wall: number, columns: number, perStop: number, phase: number): Glyph[] {
  const glyphs: Glyph[] = []
  const force = wall / columns
  const reach = force < 0.6 ? 2 : 3
  const markFor = (weight: number) => RAMP[Math.max(1, Math.min(RAMP.length - 1, Math.floor(weight * RAMP.length)))]!
  for (let x = -LEAD; x <= wall; x++) {
    const along = Math.max(x, 0) / columns
    const back = wall - x
    // One line up to the first stop, then one more with every quarter of the scale, up to five.
    const lines = 1 + Math.ceil(along * 4)
    const half = (lines - 1) / 2

    // The splash: tallest against the wall, falling away behind it, with a few drops thrown back.
    const pile = back === 0 ? reach : back === 1 ? reach - 1 : back === 2 ? reach - 2 : -1
    for (let row = -reach; row <= reach; row++) {
      const off = Math.abs(row)
      if (off <= pile) {
        glyphs.push({ x, row, mark: markFor(0.62 + force * 0.38 - (off / (reach + 1)) * 0.3 - back * 0.06), ink: 1 })
      } else if (off > half + 0.5 && off === reach && (back === 1 || back === 2)) {
        if (grain(x + phase, row) < (back === 1 ? 0.8 : 0.5)) {
          glyphs.push({ x, row, mark: row < 0 ? "'" : '.', ink: 0.9 })
        }
      }
    }

    const atStop = x >= -1 && back > 1 && Math.abs(x - Math.round(x / perStop) * perStop) <= 1
    for (let row = -half; row <= half; row++) {
      const off = Math.abs(row)
      if (off < pile + 0.6 || (atStop && off < 1)) continue
      const flow = streak(x - phase, row)
      const crest = swell(x - phase, row * 1.5)
      // Still at the source and at the wall, rolling in between, and never into a stop.
      const lift = -swell(x - phase) * Math.min(1.6, Math.max(0, x) * 0.5, back * 0.4)
      glyphs.push({
        x,
        row,
        mark: markFor(0.28 + along * 0.44 + crest * 0.11 + (flow - 0.5) * 0.22 - off * 0.04),
        ink: Math.min(1, 0.76 + along * 0.18 + crest * 0.12),
        lift: atStop && lift * row < 0 ? 0 : lift
      })
    }
  }
  return glyphs
}

function useFlow(value: string) {
  const [phase, setPhase] = useState(0)
  const shown = useRef(value)
  useEffect(() => {
    if (shown.current === value) return
    shown.current = value
    if (motionReduced()) return
    let frame = 0
    const timer = setInterval(() => {
      setPhase((current) => current + 1)
      if (++frame >= FLOW_FRAMES) clearInterval(timer)
    }, FRAME_MS)
    return () => clearInterval(timer)
  }, [value])
  return phase
}

/**
 * Effort as a current of characters: faint at the first level, dense at the last, breaking against
 * the chosen one. It is the app's own slider, so keys, focus and the spoken value stay as today.
 */
export function EffortStream({
  levels,
  valueId,
  onValueChange,
  disabled
}: {
  levels: EffortLevelView[]
  valueId: string
  onValueChange: (id: string) => void
  disabled?: boolean
}) {
  const phase = useFlow(valueId)
  const index = Math.max(
    levels.findIndex((level) => level.id === valueId),
    0
  )
  const last = Math.max(levels.length - 1, 1)
  const perStop = Math.round(SPAN / last)
  const columns = perStop * last
  const wall = index * perStop
  const at = (column: number) => `${(column / columns) * 100}%`
  return (
    <div className="pr-3 pl-6">
      <Slider
        min={0}
        max={last}
        step={1}
        value={[index]}
        disabled={disabled}
        onValueChange={([next]) => {
          const level = next === undefined ? undefined : levels[next]
          if (level) onValueChange(level.id)
        }}
        className="h-12 cursor-pointer"
        trackClassName="overflow-visible rounded-none bg-transparent data-[orientation=horizontal]:h-full"
        rangeClassName="bg-transparent"
        thumbProps={{
          'aria-label': 'Effort',
          'aria-valuetext': levels[index]?.label,
          // Narrow, because Radix maps the pointer without the inset that half a thumb adds to the stops.
          // The splash is the handle: the thumb only carries the pointer target and the focus ring.
          className: 'h-12 w-2 rounded-full border-0 bg-transparent shadow-none'
        }}
        trackChildren={
          // Inset by half a thumb, so a stop's share of the width is where Radix puts its value.
          <span aria-hidden="true" className="pointer-events-none absolute inset-y-0 right-1 left-1">
            <svg className="size-full overflow-visible font-mono font-medium">
              <g transform="translate(0 24)">
                {index < last ? (
                  <line
                    x1={at(wall + 1.5)}
                    x2={at(levels.at(-1)?.id === PERSISTENT ? columns - 1.5 : columns)}
                    strokeWidth={1}
                    className="stroke-muted-foreground/30"
                  />
                ) : null}
                {streamGlyphs(wall, columns, perStop, phase).map(({ x, row, mark, ink, lift = 0 }) => (
                  <text
                    key={`${x}:${row}`}
                    x={at(x)}
                    // A period hangs on the baseline; the others sit around the middle of their line.
                    y={row * ROW_PITCH + lift + SIZE * (mark === '.' ? 0.1 : 0.34)}
                    textAnchor="middle"
                    fontSize={SIZE}
                    fillOpacity={ink}
                    className="fill-primary"
                  >
                    {mark}
                  </text>
                ))}
                {levels.map((level, position) =>
                  position === index ? null : level.id === PERSISTENT ? (
                    // Past the scale: it runs on, so it is no plain stop.
                    <text
                      key={level.id}
                      x={at(position * perStop)}
                      y={5}
                      textAnchor="middle"
                      fontSize={16}
                      className="fill-muted-foreground"
                    >
                      ∞
                    </text>
                  ) : (
                    <circle
                      key={level.id}
                      cx={at(position * perStop)}
                      r={position < index ? 3 : 2.5}
                      className={position < index ? 'fill-primary' : 'fill-muted-foreground/70'}
                    />
                  )
                )}
              </g>
            </svg>
          </span>
        }
      />
    </div>
  )
}

/** The model's modes as plain words: a plus offers one, a check says that it is on. */
export function ModeToggles({
  modes,
  activeIds,
  onToggle
}: {
  modes: Mode[]
  activeIds: string[]
  onToggle: (id: string) => void
}) {
  return (
    <div role="group" aria-label="Modes" className="flex items-center gap-1">
      {modes.map((mode) => {
        const on = activeIds.includes(mode.id)
        return (
          <Tooltip key={mode.id}>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="xs"
                aria-pressed={on}
                onClick={() => onToggle(mode.id)}
                className={cn(
                  'px-1.5 aria-pressed:bg-transparent aria-pressed:hover:bg-accent',
                  on ? 'text-foreground' : 'font-normal text-muted-foreground'
                )}
              >
                {on ? <CheckLgIcon /> : <PlusIcon />}
                {mode.label}
              </Button>
            </TooltipTrigger>
            <TooltipContent side="top">{mode.cost}</TooltipContent>
          </Tooltip>
        )
      })}
    </div>
  )
}

/**
 * The provider filter, drawn outside a `relative` card's left edge: a small tab, and the column it
 * pulls out from behind the card. The card must not clip its overflow.
 */
export function ProviderFilter({
  list,
  filters,
  open,
  onOpenChange,
  onToggle
}: {
  list: DraftProvider[]
  filters: string[]
  open: boolean
  onOpenChange: (open: boolean) => void
  onToggle: (id: string) => void
}) {
  const root = useRef<HTMLDivElement>(null)
  const column = useRef<HTMLDivElement>(null)
  const byKeyboard = useRef(false)
  useEffect(() => {
    if (!open) return
    if (byKeyboard.current) column.current?.querySelector('button')?.focus()
    byKeyboard.current = false
    // A finger has no way to leave the column, so a touch elsewhere puts it away.
    const away = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) onOpenChange(false)
    }
    document.addEventListener('pointerdown', away)
    return () => document.removeEventListener('pointerdown', away)
  }, [open, onOpenChange])

  return (
    <div
      ref={root}
      // One pixel out, so the card's own hairline stays in front.
      className="pointer-events-none absolute inset-y-0 right-full mr-px flex items-center"
      onPointerLeave={(event) => event.pointerType !== 'touch' && onOpenChange(false)}
      onBlur={(event) => {
        if (open && event.relatedTarget && !root.current?.contains(event.relatedTarget)) onOpenChange(false)
      }}
    >
      <button // ui-check-ignore raw-button: a bare edge tab, smaller than any control step
        type="button"
        aria-label={filters.length ? `Filter by provider, ${filters.length} on` : 'Filter by provider'}
        aria-expanded={open}
        tabIndex={open ? -1 : undefined}
        className={cn(
          'pointer-events-auto absolute right-0 flex h-12 w-3 items-center justify-center surface-floating rounded-r-none border-r-0 bg-secondary shadow-xs transition-opacity focus-ring',
          // Reaches past its own edge, for a finger.
          'before:absolute before:-inset-y-2 before:right-0 before:-left-3',
          open && 'opacity-0'
        )}
        onPointerEnter={(event) => event.pointerType !== 'touch' && onOpenChange(true)}
        onClick={(event) => {
          byKeyboard.current = event.detail === 0
          onOpenChange(true)
        }}
      >
        <span className={cn('h-4 w-0.5 rounded-full', filters.length ? 'bg-foreground' : 'bg-muted-foreground/60')} />
      </button>
      {/* Clipped at the card's edge, so the column comes out from behind it. */}
      <div inert={!open} className="overflow-hidden py-6 pl-6">
        <div
          ref={column}
          role="group"
          aria-label="Filter by provider"
          className={cn(
            'relative flex flex-col gap-1 surface-floating rounded-l-xl rounded-r-none border-r-0 bg-secondary p-2 shadow-xs transition-transform duration-(--motion-slow) ease-out motion-reduce:transition-none',
            open ? 'pointer-events-auto' : 'translate-x-full'
          )}
        >
          {list.map((entry) => (
            <IconButton
              key={entry.id}
              side="left"
              label={entry.unavailable ? `${entry.provider.name} · ${entry.unavailable}` : entry.provider.name}
              aria-pressed={filters.includes(entry.id)}
              onClick={() => onToggle(entry.id)}
            >
              <ProviderMark provider={entry.provider} className={cn(entry.unavailable && 'opacity-50')} />
            </IconButton>
          ))}
          {/* The card's shadow on the column. */}
          <span
            aria-hidden="true"
            className="pointer-events-none absolute inset-y-0 right-0 w-2 bg-linear-to-l from-scrim to-transparent opacity-50"
          />
        </div>
      </div>
    </div>
  )
}
