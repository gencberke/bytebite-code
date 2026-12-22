import { createElement, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import { Slider } from '@/components/ui/slider'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { visualFragment, type Part } from './visual-fragment'

type Model = ReturnType<typeof visualFragment>
const formatter = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 10 })

export function renderVisual(code: string) {
  const model = visualFragment(code)
  return <Visual model={model} />
}

function Visual({ model }: { model: Model }) {
  const [values, setValues] = useState(model.initial)
  const [tab, setTab] = useState(() => model.tabs.keys().next().value)
  const [disclosures, setDisclosures] = useState(() => new Map<Part, boolean>())
  function draw(part: Part, key: number): ReactNode {
    if (typeof part === 'string') return part
    switch (part.tag) {
      case 'range': {
        const value = values.get(part.name)!
        return (
          <div key={key} className="my-3 grid gap-1">
            <div className="flex items-baseline justify-between gap-2 text-xs">
              <span>{part.label}</span>
              <span className="font-mono tabular-nums">{formatter.format(value)}</span>
            </div>
            <Slider
              trackClassName="bg-accent"
              min={part.min}
              max={part.max}
              step={part.step}
              value={[value]}
              thumbProps={{ 'aria-label': part.label }}
              onValueChange={([next]) => {
                if (next !== undefined) setValues((old) => new Map(old).set(part.name, next))
              }}
            />
          </div>
        )
      }
      case 'output':
      case 'meter': {
        const value = part.value(values)
        if (!Number.isFinite(value))
          return (
            <span key={key} title="Undefined result">
              —
            </span>
          )
        const text = formatter.format(value)
        if (part.tag === 'output')
          return (
            <output key={key} aria-label={part.label} className="font-medium tabular-nums">
              {text}
            </output>
          )
        const fraction = Math.max(0, Math.min(1, (value - part.min) / (part.max - part.min)))
        return (
          <span key={key} className="inline-flex w-full items-center gap-2">
            <span
              role="meter"
              aria-label={part.label ?? 'Value'}
              aria-valuemin={part.min}
              aria-valuemax={part.max}
              aria-valuenow={Math.max(part.min, Math.min(part.max, value))}
              aria-valuetext={text}
              className="h-2 min-w-0 flex-1 overflow-hidden rounded-full bg-accent"
            >
              <span className="block h-full rounded-full bg-chat-foreground" style={{ width: `${fraction * 100}%` }} />
            </span>
            <span className="font-mono text-xs tabular-nums">{text}</span>
          </span>
        )
      }
      case 'details': {
        const open = disclosures.get(part) ?? !!part.open
        return (
          <details
            key={key}
            open={open}
            onToggle={(event) => {
              const next = event.currentTarget.open
              if (next !== open) setDisclosures((previous) => new Map(previous).set(part, next))
            }}
          >
            {part.children.map(draw)}
          </details>
        )
      }
      case 'br':
        return <br key={key} />
      default:
        return createElement(part.tag, { key }, part.children.map(draw))
    }
  }
  const content = (
    <div
      data-slot="visual-content"
      className="min-w-0 space-y-3 text-reading break-words text-chat-foreground [&_details]:my-2 [&_h3]:font-medium [&_h4]:font-medium [&_li]:ml-4 [&_ol]:list-decimal [&_p]:my-2 [&_small]:text-xs [&_small]:text-chat-foreground-faint [&_summary]:cursor-pointer [&_summary]:font-medium [&_ul]:list-disc"
    >
      {model.content.map(draw)}
      {tab && (
        <>
          <div className="overflow-x-auto">
            <ToggleGroup
              type="single"
              size="sm"
              aria-label="Views"
              value={tab}
              onValueChange={(value) => {
                if (value) setTab(value)
              }}
            >
              {Array.from(model.tabs.keys(), (name) => (
                <ToggleGroupItem key={name} value={name}>
                  {name}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          </div>
          <div key={tab}>{model.tabs.get(tab)?.map(draw)}</div>
        </>
      )}
    </div>
  )
  return (
    <div className="px-3 pb-2">
      <div className="max-h-96 overflow-auto">{content}</div>
      <div className="mt-2 flex justify-end gap-1 text-chat-foreground-faint">
        {values !== model.initial && (
          <Button size="xs" variant="ghost" onClick={() => setValues(model.initial)}>
            Reset inputs
          </Button>
        )}
        <Dialog>
          <DialogTrigger asChild>
            <Button size="xs" variant="ghost" aria-label="Expand visual">
              Expand
            </Button>
          </DialogTrigger>
          <DialogContent
            aria-describedby={undefined}
            className="max-h-[calc(100dvh-2rem)] overflow-auto sm:max-w-3xl"
            onKeyDown={(event) => event.stopPropagation()}
          >
            <DialogTitle>Visual</DialogTitle>
            {content}
          </DialogContent>
        </Dialog>
      </div>
    </div>
  )
}
