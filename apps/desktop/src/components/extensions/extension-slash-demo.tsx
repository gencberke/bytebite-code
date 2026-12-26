// A visual and keyboard sketch on top of the card. No message is sent.
import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { CardComposer } from '@/components/composer/card-composer'
import { FixedModelPicker } from '@/components/composer/composer-demo'
import { runtimeModes } from '@/components/composer/composer-samples'
import type { SkillPillView } from '@/components/composer/composer-view'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import { Button } from '@/components/ui/button'
import { CodeSquareSlashIcon, PluginIcon, ToolsSkillsIcon } from '@/components/ui/icons'
import { Kbd } from '@/components/ui/kbd'
import { RowButton } from '@/components/ui/row-button'

const matches = [
  { name: 'compact', description: 'Summarize this conversation', source: 'Codex', command: true },
  { name: 'review', description: 'Review the current changes', source: 'Codex', command: true },
  { name: 'code-review', description: 'Check the payment API and retry behavior', source: 'Project' },
  { name: 'code-review', description: 'Review a pull request for regressions', source: 'User' },
  { name: 'schema-check', description: 'Validate database migrations', source: 'Project' }
]

type Match = (typeof matches)[number]
export function ExtensionSlashDemo({ manage, active }: { manage: (query: string) => void; active: boolean }) {
  const menuId = useId()
  const action = useRef<HTMLButtonElement>(null)
  const [draft, type] = useState('/')
  const [selected, select] = useState<Match>(matches[2]!)
  const [skills, attach] = useState<SkillPillView[]>([])
  const [dismissed, dismiss] = useState(false)
  const [mode, setMode] = useState('ask')
  const card = useRef<HTMLDivElement>(null)
  const query = draft.slice(1)
  const results = matches.filter((item) => item.name.includes(query.toLowerCase()))
  const show = !dismissed && /^\/[\w-]*$/.test(draft)
  const selectedId = menuId + '-' + selected.source + selected.name
  useLayoutEffect(() => {
    const field = card.current?.querySelector('textarea')
    if (!field) return
    field.setAttribute('role', 'combobox')
    field.setAttribute('aria-expanded', String(show))
    if (show) field.setAttribute('aria-controls', menuId)
    else field.removeAttribute('aria-controls')
    if (show && results.includes(selected)) field.setAttribute('aria-activedescendant', selectedId)
    else field.removeAttribute('aria-activedescendant')
  }, [menuId, show, results, selected, selectedId])
  useLayoutEffect(() => {
    if (active) card.current?.querySelector('textarea')?.focus({ preventScroll: true })
  }, [active])
  const pick = (item: Match) => {
    if (item.command) type('/' + item.name + ' ')
    else {
      const label = item.name + ' · ' + item.source
      attach([...skills.filter((skill) => skill.id !== label), { id: label, label }])
      type('')
    }
    card.current?.querySelector('textarea')?.focus()
  }
  function navigate(event: KeyboardEvent) {
    if (
      !show ||
      !(event.target instanceof HTMLTextAreaElement) ||
      event.nativeEvent.isComposing ||
      event.shiftKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey
    )
      return
    const { key } = event
    if (!['ArrowDown', 'ArrowUp', 'Enter', 'Escape', 'Tab'].includes(key) || (key === 'Tab' && !results.length)) return
    event.stopPropagation()
    event.preventDefault()
    if (key === 'Escape') dismiss(true)
    else if (key === 'Enter' || key === 'Tab') {
      if (results.includes(selected)) pick(selected)
    } else if (key === 'ArrowDown' && (!results.length || selected === results.at(-1))) {
      action.current?.focus()
    } else if (results.length) {
      const index = (results.indexOf(selected) + (key === 'ArrowDown' ? 1 : -1) + results.length) % results.length
      select(results[index]!)
      card.current?.querySelectorAll('[role=option]')[index]?.scrollIntoView({ block: 'nearest' })
    }
  }
  return (
    <div className="mx-auto flex h-full min-h-0 w-full max-w-204 flex-col justify-between gap-6 px-4 pt-12 pb-4">
      <div className="flex min-h-0 flex-col gap-8 overflow-hidden px-2">
        <p className="max-w-4/5 self-end rounded-xl bg-chat-user-surface px-3 py-2 text-reading text-chat-foreground-strong">
          What happens if the payment request is retried?
        </p>
        <p className="text-reading text-chat-foreground-strong">
          The second request reuses the original payment. I added a test for two requests with the same idempotency key.
          Both return the same receipt.
        </p>
      </div>
      <div className="relative" ref={card} onKeyDownCapture={navigate}>
        {show && (
          <div className="surface-floating absolute inset-x-0 bottom-full z-10 mb-2 flex max-h-80 flex-col text-row">
            <div id={menuId} role="listbox" aria-label="Commands and Skills" className="min-h-0 overflow-y-auto p-1">
              {[true, false].map((command) => {
                const rows = results.filter((item) => !!item.command === command)
                const Icon = command ? CodeSquareSlashIcon : ToolsSkillsIcon
                return rows.length ? (
                  <div key={String(command)} role="group" aria-label={command ? 'Commands' : 'Skills'}>
                    <div className="menu-label">{command ? 'Commands' : 'Skills'}</div>
                    {rows.map((item) => (
                      <RowButton
                        key={item.source + item.name}
                        id={menuId + '-' + item.source + item.name}
                        role="option"
                        tabIndex={-1}
                        aria-selected={selected === item}
                        current={selected === item}
                        className="h-10 gap-3 px-3"
                        onMouseMove={() => select(item)}
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => pick(item)}
                      >
                        <Icon className="size-4 shrink-0 text-muted-foreground" />
                        <span className="shrink-0 font-medium">/{item.name}</span>
                        <span className="min-w-0 flex-1 truncate text-muted-foreground @max-lg/panel:invisible">
                          {item.description}
                        </span>
                        <span className="shrink-0 text-xs text-muted-foreground">{item.source}</span>
                      </RowButton>
                    ))}
                  </div>
                ) : null
              })}
            </div>
            {!results.length && (
              <p role="status" className="px-4 pt-1 pb-3">
                No matching command or Skill. Press Esc to close before sending.
              </p>
            )}
            <div className="flex flex-wrap items-center justify-between gap-2 border-t px-3 py-2 text-xs text-muted-foreground">
              <span className="flex items-center gap-1.5">
                {!!results.length && (
                  <>
                    <Kbd>↑</Kbd>
                    <Kbd>↓</Kbd> Move <Kbd>Enter</Kbd> Select
                  </>
                )}
                <Kbd>Esc</Kbd> Close
              </span>
              <Button
                ref={action}
                variant="ghost"
                size="xs"
                onKeyDown={(e) => {
                  if (e.key === 'Escape' || e.key === 'ArrowUp') {
                    e.preventDefault()
                    if (e.key === 'Escape') dismiss(true)
                    card.current?.querySelector('textarea')?.focus()
                  }
                }}
                onClick={() => manage(query)}
              >
                {!results.length ? <Kbd>↓</Kbd> : <PluginIcon />}
                Manage extensions
              </Button>
            </div>
          </div>
        )}
        <CardComposer
          draft={draft}
          onDraftChange={(value) => {
            type(value)
            dismiss(false)
            const first = matches.find((item) => item.name.includes(value.slice(1).toLowerCase()))
            if (first) select(first)
          }}
          turn="idle"
          sendMode="send"
          onSend={() => {}}
          onStop={() => {}}
          skills={skills}
          onRemoveSkill={(id) => attach(skills.filter((item) => item.id !== id))}
          model={<FixedModelPicker />}
          workMode={<RuntimeModePicker modes={runtimeModes} modeId={mode} onModeChange={setMode} iconOnly />}
        />
      </div>
    </div>
  )
}
