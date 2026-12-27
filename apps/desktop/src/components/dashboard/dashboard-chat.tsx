import { Fragment, useEffect, useRef, useState } from 'react'
import { CardComposer } from '@/components/composer/card-composer'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { UserMessage } from '@/components/session-timeline/user-message'
import { DashboardBriefing } from './dashboard-briefing'
import { DashboardModelPicker } from './dashboard-model-picker'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { NotepadIcon, StopIcon, XIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import type { DashboardView, DashboardActions, DashboardCard, DashboardRow } from './dashboard-view'
type Props = { view: DashboardView; actions: DashboardActions; project?: DashboardCard }

/** Chat targets and receipts belong to the local computer; another computer's rows stay read-only here. */
const localRow = (row: DashboardRow, view: DashboardView) =>
  row.environmentId === undefined ||
  view.localEnvironmentId === undefined ||
  row.environmentId === view.localEnvironmentId

/** The conversation's reading column, the width of a Session's. */
const column = 'mx-auto flex w-full max-w-3xl flex-col gap-4 px-4 py-3'

export function DashboardChat({ view, actions, project }: Props) {
  const [note, setNote] = useState<string>()
  const [choosing, setChoosing] = useState(false)
  const log = useRef<HTMLDivElement>(null)
  const reading = view.layout === 'reading'
  const last = view.turns.at(-1)
  // The reader already shows the recap in Reading & chat.
  const opened = reading
    ? []
    : view.opened.flatMap(({ projectId, before }) => {
        const card = view.cards.find((c) => c.id === projectId)
        return card ? [{ card, before }] : []
      })
  const newestRecap = opened.at(-1)?.card.id
  const started = !!last || view.asking !== undefined || opened.length > 0
  const localRows = view.rows.filter((row) => localRow(row, view))
  const target = localRows.find((r) => r.id === view.target)
  const busy = !!view.busy
  const delivering = view.busy === 'Sending…'
  const editorOpen = note !== undefined || !!view.draft
  const disabledReason =
    // The conversation already says that it is thinking or stopping.
    (view.asking === undefined ? view.busy : 'Wait for the answer or stop it') ??
    (!view.model ? 'Choose a Dashboard model' : choosing || (view.target && !target) ? 'Choose a session' : undefined)
  const suggestions = project
    ? ['What changed?', 'What should I do next?']
    : view.suggestions.length
      ? view.suggestions
      : ['What needs my attention?', 'What changed recently?', 'Which sessions are blocked?']
  useEffect(() => {
    // Start the newest entry at the top, so a long answer or recap is read from its beginning.
    const newest = log.current?.lastElementChild
    if (log.current && newest instanceof HTMLElement) log.current.scrollTop = newest.offsetTop - 24
  }, [last, view.asking, newestRecap, view.layout])
  const recaps = (filter: (before: number) => boolean) =>
    opened
      .filter(({ before }) => filter(before))
      .map(({ card, before }) => (
        <article
          key={card.id + before}
          aria-label={'Recap for ' + card.name}
          className="flex flex-col gap-2 border-l pl-4"
        >
          <h2 className="flex items-center gap-2 text-label">
            <ProjectIcon className="text-muted-foreground" /> <span className="truncate">{card.name}</span>
            <span className="text-xs font-normal text-muted-foreground">
              {card.stale ? (card.hasRecap ? 'Earlier recap · New activity' : 'Latest session preview') : card.time}
            </span>
          </h2>
          <p className="text-reading break-words whitespace-pre-wrap text-chat-foreground">{card.text}</p>
          <RowButton className="text-row text-muted-foreground" onClick={() => actions.open(card.sessionId)}>
            <span className="truncate">{card.title}</span> ↗
          </RowButton>
        </article>
      ))
  return (
    <section aria-label="Dashboard chat" className="flex min-h-0 min-w-0 flex-1 flex-col text-row text-foreground">
      {started ? (
        <div className="min-h-0 flex-1 overflow-hidden">
          <div
            ref={log}
            role="log"
            tabIndex={0}
            aria-label="Dashboard conversation"
            className="relative h-full overflow-y-auto focus-ring-inset"
          >
            {view.turns.map((turn, index) => (
              <Fragment key={index}>
                {recaps((before) => before === index).map((recap) => (
                  <div key={recap.key} className={column}>
                    {recap}
                  </div>
                ))}
                <div className={column}>
                  <UserMessage message={{ text: turn.question, timeLabel: turn.time, delivery: 'sent' }} />
                  <AssistantMessage
                    showControls
                    message={{ text: turn.answer, timeLabel: turn.time }}
                    actions={<ReplyActions turn={turn} view={view} actions={actions} onNote={setNote} />}
                  />
                  {turn.notes?.length ? (
                    <p className="text-xs text-muted-foreground">Notes used · {turn.notes.join(' · ')}</p>
                  ) : null}
                </div>
              </Fragment>
            ))}
            {recaps((before) =>
              view.asking !== undefined ? before === view.turns.length : before >= view.turns.length
            ).map((recap) => (
              <div key={recap.key} className={column}>
                {recap}
              </div>
            ))}
            {view.asking !== undefined && (
              <div className={column}>
                <UserMessage message={{ text: view.asking, timeLabel: '', delivery: 'sent' }} />
                <p role="status" className="text-sm text-muted-foreground">
                  {view.busy}
                </p>
              </div>
            )}
            {view.asking !== undefined &&
              recaps((before) => before > view.turns.length).map((recap) => (
                <div key={recap.key} className={column}>
                  {recap}
                </div>
              ))}
          </div>
        </div>
      ) : (
        <DashboardBriefing cards={view.cards} reading={reading ? project : undefined} actions={actions} />
      )}
      <div className="mx-auto flex w-full max-w-3xl shrink-0 flex-col gap-3 px-3 pb-3">
        {note === undefined && !last && view.asking === undefined && !view.target && (
          <div className="flex flex-col gap-4 px-1">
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
            </form>
          </div>
        ) : (
          <>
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
                  {localRows.map((r) => (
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
                // The question moves into the conversation while it is answered, and returns if that fails.
                draft={view.asking === undefined ? view.prompt : ''}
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
                        disabled={busy || !!view.pending || !localRows.length}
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
                    {project && !reading && !view.target && (
                      <Button
                        variant="ghost"
                        size="sm"
                        aria-label={`Stop asking about ${project.name}`}
                        title={`Stop asking about ${project.name}`}
                        onClick={() => actions.selectProject()}
                      >
                        <ProjectIcon /> <span className="max-w-40 truncate">{project.name}</span> <XIcon />
                      </Button>
                    )}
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
        {view.busy && view.asking === undefined && (editorOpen || !view.prompt.trim()) && (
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
            {localRows.find((r) => r.id === view.pending?.sessionId)?.title ?? view.pending.sessionId}. Retrying sends
            the same request once if not yet accepted.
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
            Choose a ready Codex, Claude or Antigravity model for recaps and chat. Requests share session titles,
            previews and notes with that provider and use your plan.
          </p>
        )}
      </div>
    </section>
  )
}

/** What a reply leads to. The Session is known only when the answer concerns one project. */
function ReplyActions({
  turn,
  view,
  actions,
  onNote
}: {
  turn: DashboardView['turns'][number]
  view: DashboardView
  actions: DashboardActions
  onNote: (note: string) => void
}) {
  const session = view.rows.find((row) => row.id === turn.sessionId && localRow(row, view))
  return (
    <>
      {session && (
        <>
          <Button size="xs" variant="ghost" title={session.title} onClick={() => actions.open(session.id)}>
            Open session
          </Button>
          <Button
            size="xs"
            variant="ghost"
            title={session.title}
            disabled={!!view.busy || !!view.pending}
            onClick={() => actions.update({ target: session.id })}
          >
            Message session
          </Button>
        </>
      )}
      <Button
        size="xs"
        variant="ghost"
        disabled={!!view.busy}
        onClick={() => onNote(turn.answer.slice(0, 1000).replace(/[\uD800-\uDBFF]$/, ''))}
      >
        Save to notes
      </Button>
    </>
  )
}
