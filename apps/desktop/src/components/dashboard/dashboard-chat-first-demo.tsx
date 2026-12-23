// GEN-356 · pending: the three layouts with the conversation in front. Isolated sample interactions.
import { useState, type ReactNode } from 'react'
import { CardComposer } from '@/components/composer/card-composer'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { UserMessage } from '@/components/session-timeline/user-message'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowRotateCwIcon, ChevronDownMdIcon, GridIcon, NotepadIcon, XIcon } from '@/components/ui/icons'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import type { DashboardLayout } from '@/lib/dashboard-layout'
import { DashboardModelPicker } from './dashboard-model-picker'
import { directionSample as sample, sampleActions, sampleTurn } from './dashboard-samples'
import type { DashboardCard, DashboardRow } from './dashboard-view'
import { UsageGlance } from './usage-glance'

type Entry = { question: string; answer: string; row?: DashboardRow } | { recap: DashboardCard }

const needsYou = sample.rows.filter((row) => row.group === 'Needs you')
const toReview = sample.rows.filter((row) => row.group === 'To review')
const others = sample.rows.filter((row) => row.group !== 'Needs you' && row.group !== 'To review')
const limits = typeof sample.usage === 'function' ? sample.usage(0) : sample.usage
const reply: Entry = { ...sampleTurn, row: sample.rows[0] }

function SessionRow({ row, detail }: { row: DashboardRow; detail?: boolean }) {
  return (
    <RowButton className="items-start gap-2 rounded-md px-2 py-1.5">
      <SessionStateIcon state={row.state} className="mt-0.5" />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="flex items-baseline gap-2">
          <span className="flex-1 truncate text-row text-foreground">{row.title}</span>
          <span className="text-xs text-muted-foreground">{row.time}</span>
        </span>
        <span className={detail ? 'text-xs text-muted-foreground' : 'truncate text-xs text-muted-foreground'}>
          {detail ? row.preview : row.project}
        </span>
      </span>
    </RowButton>
  )
}

/** Everything that is not the conversation, one click away. */
function Header({ sessions, children }: { sessions: boolean; children?: ReactNode }) {
  return (
    <header className="flex h-bar shrink-0 items-center gap-1 px-4 text-muted-foreground">
      <h1 className="mr-2 shrink-0 text-label text-foreground">{sample.date}</h1>
      <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">{children}</div>
      {sessions && (
        <Popover>
          <PopoverTrigger asChild>
            <Button size="sm" variant="ghost">
              <GridIcon /> Sessions
            </Button>
          </PopoverTrigger>
          <PopoverContent align="end" className="w-96 p-2">
            {sample.rows.map((row) => (
              <SessionRow key={row.id} row={row} />
            ))}
          </PopoverContent>
        </Popover>
      )}
      <IconButton label="Refresh recap">
        <ArrowRotateCwIcon />
      </IconButton>
    </header>
  )
}

/** A Project's latest recap as a dashboard tile or a row, with the Session that waits for the user. */
function ProjectRecap({ card, tile, onChoose }: { card: DashboardCard; tile?: boolean; onChoose: () => void }) {
  return (
    <RowButton
      className={
        tile
          ? 'surface-inset min-w-0 flex-1 flex-col items-stretch justify-start gap-2 p-4'
          : 'flex-col items-stretch gap-1 rounded-md px-2 py-2'
      }
      onClick={onChoose}
    >
      <span className="flex items-center gap-2 text-label text-foreground">
        <ProjectIcon className="text-muted-foreground" />
        <span className="truncate">{card.name}</span>
        {needsYou
          .filter((row) => row.project === card.name)
          .map((row) => (
            <SessionStateIcon key={row.id} state={row.state} />
          ))}
        <span className="ml-auto text-xs font-normal text-muted-foreground">{card.time}</span>
      </span>
      <span
        className={tile ? 'line-clamp-3 text-sm text-chat-foreground' : 'line-clamp-2 text-row text-chat-foreground'}
      >
        {card.text}
      </span>
    </RowButton>
  )
}

export function ChatFirstStudy({
  layout,
  opened,
  balanced = 'tiles'
}: {
  layout: DashboardLayout
  opened?: 'reply' | 'recap'
  /** Two directions for Balanced: tiles that fold into a strip, or a column that stays. */
  balanced?: 'tiles' | 'column'
}) {
  const tiles = layout === 'overview' && balanced === 'tiles'
  const column = layout === 'overview' && balanced === 'column'
  const reading = layout === 'reading'
  const [entries, setEntries] = useState<Entry[]>(
    opened === 'reply' ? [reply] : opened === 'recap' ? [{ recap: sample.cards[0]! }] : []
  )
  const [about, setAbout] = useState<DashboardCard | undefined>(
    reading || opened === 'recap' ? sample.cards[0] : undefined
  )
  const [draft, setDraft] = useState('')
  const [showOthers, setShowOthers] = useState(false)
  const started = entries.length > 0
  const ask = (question: string) => {
    setEntries([...entries, { ...reply, question }])
    setDraft('')
  }
  // Outside Reading & chat a project opens its recap inside the conversation, ready for a question.
  const choose = (card: DashboardCard) => {
    setAbout(card)
    if (!reading) setEntries([...entries, { recap: card }])
  }
  const projects = sample.cards.map((card) => (
    <Button
      key={card.id}
      size="sm"
      variant="ghost"
      className="shrink-0 text-muted-foreground"
      aria-pressed={about?.id === card.id}
      onClick={() => choose(card)}
    >
      <ProjectIcon /> {card.name}
    </Button>
  ))
  const chat = (
    <section aria-label="Dashboard chat" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
        {started ? (
          <div role="log" className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-6">
            {entries.map((entry, index) =>
              'recap' in entry ? (
                <article key={index} className="flex flex-col gap-2 border-l pl-4">
                  <h2 className="flex items-center gap-2 text-label">
                    <ProjectIcon className="text-muted-foreground" /> {entry.recap.name}
                    <span className="text-xs font-normal text-muted-foreground">{entry.recap.time}</span>
                  </h2>
                  <p className="text-reading whitespace-pre-wrap text-chat-foreground">{entry.recap.text}</p>
                </article>
              ) : (
                <div key={index} className="flex flex-col gap-6">
                  <UserMessage message={{ text: entry.question, timeLabel: '9:41 AM', delivery: 'sent' }} />
                  <AssistantMessage
                    showControls
                    message={{ text: entry.answer, timeLabel: '9:41 AM' }}
                    actions={
                      <>
                        <Button size="xs" variant="ghost">
                          Open session
                        </Button>
                        <Button size="xs" variant="ghost">
                          Message session
                        </Button>
                        <Button size="xs" variant="ghost">
                          Save to notes
                        </Button>
                      </>
                    }
                  />
                </div>
              )
            )}
          </div>
        ) : (
          <div className="mx-auto mt-auto flex w-full max-w-3xl flex-col gap-4 px-4 pb-4">
            {layout === 'priorities' && <h2 className="text-title">Two sessions are waiting for you</h2>}
            {reading && about && <h2 className="text-title">Ask about {about.name}</h2>}
            <div className="flex flex-wrap gap-2" aria-label="Suggested questions">
              {(reading ? ['What changed?', 'What should I do next?'] : sample.suggestions).map((question) => (
                <Button
                  key={question}
                  size="sm"
                  variant="ghost"
                  className="surface-inset font-normal"
                  onClick={() => ask(question)}
                >
                  {question}
                </Button>
              ))}
            </div>
          </div>
        )}
      </div>
      <div className="mx-auto w-full max-w-3xl shrink-0 px-3 pb-3">
        <CardComposer
          draftLabel="Dashboard question"
          draft={draft}
          onDraftChange={setDraft}
          turn="idle"
          sendMode="send"
          onStop={() => {}}
          onSend={() => ask(draft)}
          placeholder={about ? `Ask about ${about.name}…` : 'Ask about any project or message a session…'}
          model={<DashboardModelPicker view={sample} actions={sampleActions} />}
          place={
            <>
              <Button size="sm" variant="ghost">
                <span>@</span> <span>Session</span>
              </Button>
              <Button size="sm" variant="ghost" className="mr-auto">
                <NotepadIcon /> <span>Notes {sample.notes.length}</span>
              </Button>
              {about && !reading && (
                <Button size="sm" variant="ghost" onClick={() => setAbout(undefined)}>
                  <ProjectIcon /> <span>{about.name}</span> <XIcon />
                </Button>
              )}
            </>
          }
        />
      </div>
    </section>
  )
  const glance = <UsageGlance usage={limits} history={sample.history!} />
  return (
    <div className="surface-panel flex h-full min-h-0 w-full flex-col overflow-hidden text-foreground">
      <Header sessions={layout !== 'priorities' && !(tiles && !started)}>{reading ? projects : null}</Header>
      {tiles &&
        (started ? (
          <div className="mx-4 flex shrink-0 items-center gap-1 surface-inset px-2 py-1">
            <div className="flex min-w-0 flex-1 gap-1 overflow-x-auto">{projects}</div>
            <UsageGlance strip usage={limits} history={sample.history!} />
          </div>
        ) : (
          <div className="flex shrink-0 flex-col gap-3 px-4 pt-1">
            <div className="flex gap-3">
              {sample.cards.map((card) => (
                <ProjectRecap key={card.id} tile card={card} onChoose={() => choose(card)} />
              ))}
            </div>
            <div className="grid grid-cols-2 gap-3">
              <section aria-label="Sessions" className="surface-inset flex flex-col gap-1 p-4">
                <h2 className="text-label">Waiting for you {needsYou.length + toReview.length}</h2>
                <div className="-mx-2 flex flex-col">
                  {[...needsYou, ...toReview].map((row) => (
                    <SessionRow key={row.id} row={row} />
                  ))}
                </div>
              </section>
              <div className="surface-inset p-4">{glance}</div>
            </div>
          </div>
        ))}
      <div className="flex min-h-0 flex-1">
        {reading && about && (
          <div className="flex w-2/5 shrink-0 flex-col border-r">
            <article className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 py-6">
              <h2 className="text-title">{about.title}</h2>
              <p className="text-reading whitespace-pre-wrap text-chat-foreground">{about.text}</p>
              <RowButton className="text-row text-muted-foreground">Open session ↗</RowButton>
            </article>
            <div className="border-t px-6 py-4">{glance}</div>
          </div>
        )}
        {chat}
        {column && (
          <aside aria-label="Overview" className="flex w-80 shrink-0 flex-col overflow-y-auto border-l">
            <div className="border-b p-4">{glance}</div>
            <div className="flex flex-col gap-2 p-2">
              <h2 className="px-2 pt-2 text-label">Projects</h2>
              {sample.cards.map((card) => (
                <ProjectRecap key={card.id} card={card} onChoose={() => choose(card)} />
              ))}
            </div>
          </aside>
        )}
        {layout === 'priorities' && (
          <aside aria-label="Priorities" className="flex w-72 shrink-0 flex-col gap-6 overflow-y-auto border-l p-3">
            <div>
              <h2 className="px-2 pb-1 text-label">Needs you {needsYou.length}</h2>
              {needsYou.map((row) => (
                <SessionRow key={row.id} row={row} detail />
              ))}
            </div>
            <div>
              <h2 className="px-2 pb-1 text-label">To review {toReview.length}</h2>
              {toReview.map((row) => (
                <SessionRow key={row.id} row={row} detail />
              ))}
            </div>
            <div>
              <Button
                size="sm"
                variant="ghost"
                className="text-muted-foreground"
                aria-expanded={showOthers}
                onClick={() => setShowOthers(!showOthers)}
              >
                {others.length} other sessions <ChevronDownMdIcon className={showOthers ? 'rotate-180' : undefined} />
              </Button>
              {showOthers && others.map((row) => <SessionRow key={row.id} row={row} />)}
            </div>
            <div className="mt-auto border-t px-2 pt-4 pb-1">{glance}</div>
          </aside>
        )}
      </div>
    </div>
  )
}
