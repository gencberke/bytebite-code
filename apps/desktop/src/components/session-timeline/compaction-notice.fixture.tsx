// A compaction in the conversation (GEN-73, docs/specs/idle-compaction.md, "What is visible"),
// the divider a provider's own compaction inside a Turn already has. A manual compaction is an ordinary Turn opened by the user's
// `/compact`; an automatic one has no message, so its notice opens its Turn.
import type { ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { PresentationClock } from '@/lib/presentation-clock'
import { CompactionNotice, InlineCompaction } from './compaction-notice'
import { compactionNotices, compactionNow } from './compaction-notice-samples'
import type { CompactionNoticeView } from './compaction-notice-view'
import { SessionTurn } from './session-turn'
import { bars } from './timeline-samples'
import { UserMessage } from './user-message'

const clock = { now: () => compactionNow, subscribe: () => () => {} }

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-muted-foreground">{name}</p>
      {children}
    </div>
  )
}

const compactMessage = { text: '/compact', timeLabel: '4:12 PM', delivery: 'sent' } as const

const settled: [string, CompactionNoticeView][] = [
  ['Completed, with tokens (Codex, Claude Code)', compactionNotices.completedWithTokens],
  ['Completed, without tokens (Antigravity)', compactionNotices.completedWithoutTokens],
  ["Automatic, while you're away", compactionNotices.beforeCacheExpires],
  ['Automatic, on return', compactionNotices.onReturn],
  ['Stopped', compactionNotices.stopped],
  ['Failed, with Details', compactionNotices.failed]
]

function Notices({ notice }: { notice: (view: CompactionNoticeView, turnLineShown?: boolean) => ReactNode }) {
  return (
    <ChatFrame>
      <State name="Manual, running: the user's /compact opens the Turn">
        <SessionTurn
          user={<UserMessage message={compactMessage} />}
          bar={{ status: 'working', durationLabel: '3s' }}
          work={null}
          kept={notice(compactionNotices.running, true)}
        />
        <ComposerDemo turn="working" />
      </State>
      <State name="While you're away, running: the notice opens its Turn">
        {notice(compactionNotices.awayRunning)}
      </State>
      <State name="On return, running: the user's message waits in the queue tray">
        {notice(compactionNotices.returnRunning)}
      </State>
      <State name="Manual, completed">
        <SessionTurn
          user={<UserMessage message={compactMessage} />}
          bar={{ ...bars.completed, durationLabel: '8s', model: 'Opus 5.5', tokensLabel: undefined }}
          work={null}
          kept={notice(compactionNotices.completedWithTokens, true)}
        />
      </State>
      {settled.map(([name, view]) => (
        <State key={name} name={name}>
          {notice(view)}
        </State>
      ))}
    </ChatFrame>
  )
}

/**
 * One divider per state, with its time while an automatic one runs, Stop only in the composer as
 * for every running Turn; a failure is the toned notice with Details.
 */
export const noticeA = defineFixture({
  render: () => (
    <PresentationClock.Provider value={clock}>
      <Notices notice={(view, turnLineShown) => <CompactionNotice view={view} turnLineShown={turnLineShown} />} />
    </PresentationClock.Provider>
  )
})

/** A narrow conversation (the side panel open at the minimum width). */
export const noticeNarrow = defineFixture({
  render: () => (
    <PresentationClock.Provider value={clock}>
      <div className="flex w-96 flex-col gap-6 bg-chat-canvas px-4 py-6 text-chat-foreground">
        <State name="On return, running">
          <CompactionNotice view={compactionNotices.returnRunning} />
        </State>
        <State name="Automatic, while you're away">
          <CompactionNotice view={compactionNotices.beforeCacheExpires} />
        </State>
        <State name="Failed, with Details">
          <CompactionNotice view={compactionNotices.failed} />
        </State>
      </div>
    </PresentationClock.Provider>
  )
})

/** The provider's own compaction inside a working Turn: one row, which settles in place. */
export const noticeInline = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Running">
        <InlineCompaction state="running" />
      </State>
      <State name="Completed">
        <InlineCompaction state="completed" />
      </State>
      <State name="Stopped with its Turn">
        <InlineCompaction state="stopped" />
      </State>
      <State name="Failed, while the Turn goes on">
        <InlineCompaction state="failed" />
      </State>
    </ChatFrame>
  )
})
