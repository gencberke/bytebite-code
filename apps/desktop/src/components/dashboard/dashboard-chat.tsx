import { useEffect, useRef, useState } from 'react'
import { CardComposer } from '@/components/composer/card-composer'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { NotepadIcon, StopIcon, XIcon } from '@/components/ui/icons'
import type { DashboardView, DashboardActions } from './dashboard-view'
type Props = { view: DashboardView; actions: DashboardActions }

function DashboardModelPicker({ view, actions }: Props) {
  // Browsing the rail must not change the account used by scheduled recaps.
  const [preview, setPreview] = useState<string>()
  const selected = view.catalogs.find((c) => c.models.some((m) => m.choiceId === view.model))
  const catalog = view.catalogs.find((c) => c.id === preview) ?? selected ?? view.catalogs[0]
  if (!catalog) return <span className="px-2 text-xs">No supported model</span>
  const model = catalog.models.find((m) => m.choiceId === view.model)
  return (
    <ModelOptionsPicker
      align="start"
      provider={catalog.provider}
      harness={{ instances: view.catalogs, instanceId: catalog.id, onChange: setPreview }}
      models={catalog.models}
      modelId={model?.id ?? ''}
      effort={model && view.effort ? { valueId: view.effort, defaultId: model.defaultEffort } : undefined}
      options={[]}
      disabledReason={view.busy}
      onClose={() => setPreview(undefined)}
      onClear={view.model ? () => actions.update({ model: '' }) : undefined}
      onModelChange={(id) => {
        const choice = catalog.models.find((m) => m.id === id)
        if (choice) actions.update({ model: choice.choiceId })
      }}
      onEffortChange={actions.setEffort}
      onFastChange={() => {}}
      onOptionChange={() => {}}
    />
  )
}

export function DashboardChat({ view, actions }: Props) {
  const [note, setNote] = useState<string>()
  const [choosing, setChoosing] = useState(false)
  const log = useRef<HTMLDivElement>(null)
  const focused = view.focusProject !== undefined
  const project = focused && (view.cards.find((card) => card.id === view.focusProject) ?? view.cards[0])
  const last = view.turns.at(-1)
  const target = view.rows.find((r) => r.id === view.target)
  const busy = !!view.busy
  const delivering = view.busy === 'Sending…'
  const editorOpen = note !== undefined || !!view.draft
  const disabledReason =
    view.busy ??
    (!view.model ? 'Choose a Dashboard model' : choosing || (view.target && !target) ? 'Choose a session' : undefined)
  const suggestions = project
    ? ['What changed?', 'What should I do next?']
    : view.suggestions.length
      ? view.suggestions
      : ['What needs my attention?', 'What changed recently?', 'Which sessions are blocked?']
  useEffect(() => {
    if (log.current) log.current.scrollTop = log.current.scrollHeight
  }, [last, note])
  const undo = view.undo && (
    <Button size="xs" variant="ghost" onClick={actions.undo}>
      {view.undo}
    </Button>
  )
  return (
    <section aria-label="Dashboard chat" className="flex flex-col gap-2 text-row text-foreground">
      {note === undefined && !last && !view.target && (
        <div className="flex flex-wrap gap-2" aria-label="Suggested questions">
          {suggestions.map((q, i) => (
            <Button
              key={i}
              size="sm"
              variant="ghost"
              className="surface-inset h-auto max-w-full py-1.5 text-left font-normal whitespace-normal"
              disabled={busy || !view.model}
              onClick={() => actions.ask(q, !!project)}
            >
              {q}
            </Button>
          ))}
        </div>
      )}
      {note !== undefined ? (
        <div className="surface-card flex flex-col gap-2 p-4">
          <div className="flex items-center justify-between">
            <h2 className="text-label">Notes {view.notes.length}</h2>
            <Button size="xs" variant="ghost" onClick={() => setNote(undefined)}>
              Close <XIcon />
            </Button>
          </div>
          <p className="text-xs text-muted-foreground">
            Notes go to the selected model with questions and recaps. Clearing the chat keeps them.
          </p>
          <div className="max-h-44 overflow-y-auto">
            {view.notes.map((n, i) => (
              <div key={n} className="flex items-center justify-between gap-2 py-1">
                <span className="min-w-0 break-words">{n}</span>
                <IconButton label={'Delete note ' + (i + 1)} size="xs" onClick={() => actions.removeNote(n)}>
                  <XIcon />
                </IconButton>
              </div>
            ))}
          </div>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              if (actions.addNote(note)) setNote('')
            }}
          >
            <Input
              aria-label="New note"
              placeholder="Add a project reminder or preference…"
              value={note}
              maxLength={1000}
              onChange={(e) => setNote(e.target.value)}
            />
            <Button type="submit" disabled={!note.trim() || view.notes.includes(note.trim())}>
              Add note
            </Button>
            {undo}
          </form>
        </div>
      ) : (
        <>
          {(last || undo) && !view.target && (
            <div className="flex items-center justify-end gap-2 text-xs text-muted-foreground">
              {last && <h2 className="mr-auto text-label text-foreground">Conversation</h2>}
              {undo}
              {last && (
                <Button variant="ghost" size="xs" disabled={busy} onClick={actions.clear}>
                  Clear chat
                </Button>
              )}
            </div>
          )}
          {last && (
            <div
              ref={log}
              role="log"
              tabIndex={0}
              aria-label="Dashboard conversation"
              className={'overflow-y-auto focus-ring-inset ' + (focused ? 'max-h-96 min-h-24' : 'max-h-52')}
            >
              {view.turns.map((t, i) => (
                <div key={i} className="flex flex-col gap-2 px-2 py-3 break-words">
                  <strong className="surface-inset max-w-full self-end px-3 py-2 font-normal whitespace-pre-wrap">
                    {t.question}
                  </strong>
                  <p className="text-sm whitespace-pre-wrap text-chat-foreground">{t.answer}</p>
                  {t.notes?.length ? (
                    <p className="text-xs text-muted-foreground">Notes used · {t.notes.join(' · ')}</p>
                  ) : null}
                  <Button
                    size="xs"
                    variant="ghost"
                    className="self-start text-muted-foreground"
                    disabled={busy}
                    onClick={() => setNote(t.answer.slice(0, 1000).replace(/[\uD800-\uDBFF]$/, ''))}
                  >
                    Save to notes
                  </Button>
                </div>
              ))}
            </div>
          )}
          {(choosing || view.target) && (
            <div className="flex items-center gap-2">
              <NativeSelect
                aria-label="Target session"
                disabled={busy}
                value={view.target}
                onChange={(e) => {
                  actions.update({ target: e.target.value })
                  setChoosing(false)
                }}
              >
                <option value="">Choose one session</option>
                {view.rows.map((r) => (
                  <option key={r.id} value={r.id}>
                    {[r.project, r.title, r.id.slice(0, 8)].filter(Boolean).join(' · ')}
                  </option>
                ))}
              </NativeSelect>
              <IconButton
                label="Cancel message"
                disabled={busy}
                onClick={() => {
                  actions.update({ target: '' })
                  setChoosing(false)
                }}
              >
                <XIcon />
              </IconButton>
            </div>
          )}
          {view.target && !target && <p role="alert">The target is no longer available.</p>}
          {view.target && view.draft ? (
            <div className="surface-card flex flex-col gap-2 p-3">
              <textarea
                aria-label="Message draft"
                className="min-h-20 rounded-md bg-inset p-2 text-row"
                disabled={busy}
                value={view.draft}
                onChange={(e) => actions.update({ draft: e.target.value })}
              />
              <Button
                className="self-end"
                size="sm"
                disabled={busy || !target || !view.draft.trim()}
                onClick={actions.send}
              >
                Send to session
              </Button>
            </div>
          ) : (
            <CardComposer
              draftLabel="Dashboard question"
              draft={view.prompt}
              maxLength={4000}
              onDraftChange={(prompt) => actions.update({ prompt })}
              readOnly={busy}
              disabledReason={disabledReason}
              pending={delivering}
              turn={busy && !delivering ? 'working' : 'idle'}
              sendMode="send"
              onStop={actions.cancel}
              onSend={() => (view.target ? actions.write(false) : actions.ask(view.prompt))}
              placeholder={
                view.target
                  ? 'Tell the model what to write…'
                  : project
                    ? `Ask about ${project.name} or name another project…`
                    : last
                      ? 'Ask a follow-up…'
                      : 'Ask about any project or message a session…'
              }
              model={<DashboardModelPicker view={view} actions={actions} />}
              place={
                <>
                  {!view.target && (
                    <Button
                      size="sm"
                      variant="ghost"
                      title="Choose a session"
                      aria-pressed={choosing}
                      disabled={busy || !!view.pending || !view.rows.length}
                      onClick={() => setChoosing(!choosing)}
                    >
                      <span>@</span> <span>Session</span>
                    </Button>
                  )}
                  <Button
                    variant="ghost"
                    className="mr-auto"
                    size="sm"
                    title="Notes"
                    disabled={busy}
                    onClick={() => setNote('')}
                  >
                    <NotepadIcon />
                    <span>Notes {view.notes.length}</span>
                  </Button>
                </>
              }
              draftAction={
                view.target ? (
                  <Button
                    size="sm"
                    disabled={!!disabledReason || !view.prompt.trim()}
                    onClick={() => actions.write(false)}
                  >
                    Draft
                  </Button>
                ) : undefined
              }
            />
          )}
          {view.target && !view.draft && (
            <div className="flex items-center justify-between gap-3 text-xs text-muted-foreground">
              <p>
                Write and send delivers one generated message without another confirmation. Running sessions queue it.
              </p>
              <Button
                variant="ghost"
                size="sm"
                disabled={!!disabledReason || !view.prompt.trim()}
                onClick={() => actions.write(true)}
              >
                Write and send
              </Button>
            </div>
          )}
        </>
      )}
      {view.busy && (editorOpen || !view.prompt.trim()) && (
        <div className="flex items-center gap-2 p-2 text-xs text-muted-foreground">
          <span role="status">{view.busy}</span>
          {editorOpen && !delivering && (
            <IconButton label="Stop Dashboard request" onClick={actions.cancel}>
              <StopIcon />
            </IconButton>
          )}
        </div>
      )}
      {view.error && (
        <p role="alert" className="p-2 text-row text-destructive">
          {view.error}
        </p>
      )}
      {view.pending && (
        <div className="break-words p-2 text-row" role="alert">
          Delivery unconfirmed for{' '}
          {view.rows.find((r) => r.id === view.pending?.sessionId)?.title ?? view.pending.sessionId}. Retrying sends the
          same request once if not yet accepted.
          <p>{view.pending.text}</p>
          <Button size="xs" onClick={actions.retry} disabled={busy}>
            Retry delivery
          </Button>
        </div>
      )}
      {view.receipt && (
        <Button variant="ghost" size="xs" className="max-w-full" onClick={() => actions.open(view.receipt!.id)}>
          <span className="truncate">{view.receipt.label} ↗</span>
        </Button>
      )}
      {!view.model && (
        <p className="text-xs text-muted-foreground">
          Choose a ready Codex, Claude or Antigravity model for recaps and chat. Requests share session titles, previews
          and notes with that provider and use your plan.
        </p>
      )}
    </section>
  )
}
