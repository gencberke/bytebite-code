// Fixed data for the pending Side chat fixtures (GEN-374).
import type { QuoteView } from '@/components/composer/quote-editor'
import type { AssistantMessageView, ToolRunView, UserMessageView } from '@/components/session-timeline/timeline-view'
import { quotedMessage, type SideChatDraft, type SideChatTurnView, type SideChatView } from './side-chat-view'

const sent = (text: string, timeLabel: string): UserMessageView => ({ text, timeLabel, delivery: 'sent' })

/** The main conversation: one settled Turn to ask about, and one the agent is still working on. */
export const mainPrompt = sent('Add idempotency keys to payments so retries never charge twice.', '1:24 AM')
export const mainReply: AssistantMessageView = {
  text: `Retries now return the original payment instead of charging again.

Each key is stored with its response for 24 hours. A nightly job removes expired keys, so a retry after that window counts as a new payment.

The migration adds one table and leaves existing payments untouched.`,
  timeLabel: '1:29 AM'
}
/** One run of plain text in `mainReply`, so a fixture can select it. */
export const passage = 'Each key is stored with its response for 24 hours.'
export const passageQuote: QuoteView = { quote: passage, comment: '' }

export const mainFollowUp = sent('Now test two requests that arrive at the same time.', '1:31 AM')
export const mainRun: ToolRunView = {
  summary: 'Read 1 file, ran 1 command',
  live: true,
  calls: [
    { id: 'handler', kind: 'read', verb: 'Read', target: 'charge_handler.rs', status: 'succeeded' },
    {
      id: 'test',
      kind: 'command',
      verb: 'Running',
      target: 'cargo test concurrent_charges',
      command: 'cargo test concurrent_charges',
      status: 'running'
    }
  ]
}
export const mainDraft = 'Before you update the API docs, also'

/** What the sample question was written as, for Edit stopped message. */
export const questionDraft: SideChatDraft = {
  text: 'Is 24 hours enough for a phone that was offline? Fix it if not.',
  quotes: [passageQuote]
}
const question = sent(quotedMessage(questionDraft), '1:32 AM')
const reads: ToolRunView = {
  summary: 'Read 2 files',
  live: false,
  calls: [
    { id: 'store', kind: 'read', verb: 'Read', target: 'key_store.rs', status: 'succeeded' },
    { id: 'client', kind: 'read', verb: 'Read', target: 'offline_queue.ts', status: 'succeeded' }
  ]
}
const run: ToolRunView = {
  summary: 'Read 2 files, edited 1 file, ran 1 command',
  live: false,
  calls: [
    ...reads.calls,
    { id: 'edit', kind: 'edit', verb: 'Edited', target: 'key_store.rs', status: 'succeeded' },
    {
      id: 'expiry',
      kind: 'command',
      verb: 'Ran',
      target: 'cargo test key_expiry',
      command: 'cargo test key_expiry',
      output: 'test key_expiry ... ok',
      exitCode: 0,
      durationLabel: '3s',
      status: 'succeeded'
    }
  ]
}
export const sideReply: AssistantMessageView = {
  text: `No. The mobile client keeps unsent payments for up to 72 hours, so a phone that reconnects on day two could charge twice.

Keys now last 96 hours. The expiry test passes.`,
  timeLabel: '1:33 AM'
}

const conversation = (turn: Omit<SideChatTurnView, 'id' | 'user'>): SideChatView => ({
  copiedAtLabel: '1:32 AM',
  turns: [{ id: 'offline', user: question, ...turn }]
})

export const emptyChat: SideChatView = { turns: [] }
export const workingChat = conversation({
  bar: { status: 'working', durationLabel: '4s' },
  run: { ...reads, live: true }
})
export const answeredChat = conversation({
  bar: { status: 'completed', durationLabel: '24s', model: 'Codex Large', tokensLabel: '6k tokens' },
  run,
  // Overlapping Turns have tool receipts but no attributable workspace totals.
  reply: sideReply
})
export const stoppedChat = conversation({
  bar: { status: 'interrupted', durationLabel: '4s', model: 'Codex Large' },
  run: reads
})
export const failedChat = conversation({
  bar: { status: 'failed', durationLabel: '4s', model: 'Codex Large' },
  run: reads,
  failure: 'Codex lost its connection. Your question and draft are still here.'
})
export const followUpDraft = 'Does the web client need the same change?'
