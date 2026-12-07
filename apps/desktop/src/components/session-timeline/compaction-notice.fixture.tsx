// Pending (GEN-73): a compaction in the conversation, in two variants for the owner to compare
// (docs/specs/idle-compaction.md, "What is visible"). Only the completed one-line notice exists in
// the app today; nothing here is built or wired. No icon marks a settled line, as the real
// "Context compacted" line has none. A manual compaction is an ordinary Turn opened by
// the user's `/compact`; an automatic one has no message, so its notice opens its Turn.
import type { ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { CompactionNotice, CompactionNoticeWithStop } from './compaction-notice'
import { compactionNotices } from './compaction-notice-samples'
import type { CompactionNoticeView } from './compaction-notice-view'
import { SessionTurn } from './session-turn'
import { bars } from './timeline-samples'
import { UserMessage } from './user-message'

const noop = () => {}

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
  ['Automatic, before the cache expired', compactionNotices.beforeCacheExpires],
  ['Automatic, on return', compactionNotices.onReturn],
  ['Stopped', compactionNotices.stopped],
  ['Stopped by Send now on a queued message', compactionNotices.skippedForQueued],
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
      <State name="Automatic, running: the notice opens its Turn">{notice(compactionNotices.running)}</State>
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
 * Variant A (recommended): one faint line per state, the spinner while running, Stop only in the
 * composer as for every running Turn; a failure is the toned notice with Details.
 */
export const noticeA = defineFixture({
  render: () => (
    <Notices notice={(view, turnLineShown) => <CompactionNotice view={view} turnLineShown={turnLineShown} />} />
  )
})

/** Variant B: the same lines with Stop inline on the running one; the composer's Stop stays. */
export const noticeB = defineFixture({
  render: () => (
    <Notices
      notice={(view, turnLineShown) => (
        <CompactionNoticeWithStop view={view} turnLineShown={turnLineShown} onStop={noop} />
      )}
    />
  )
})

/** Both variants in a narrow conversation (the side panel open at the minimum width). */
export const noticeNarrow = defineFixture({
  render: () => (
    <div className="flex w-96 flex-col gap-6 bg-chat-canvas px-4 py-6 text-chat-foreground">
      <State name="A, automatic, running">
        <CompactionNotice view={compactionNotices.running} />
      </State>
      <State name="B, automatic, running">
        <CompactionNoticeWithStop view={compactionNotices.running} onStop={noop} />
      </State>
      <State name="Automatic, before the cache expired">
        <CompactionNotice view={compactionNotices.beforeCacheExpires} />
      </State>
      <State name="Failed, with Details">
        <CompactionNotice view={compactionNotices.failed} />
      </State>
    </div>
  )
})
