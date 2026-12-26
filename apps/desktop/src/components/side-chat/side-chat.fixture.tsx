// GEN-398 pins the approved layout in answered. GEN-374 owns integration. Every state is live: type,
// quote, hide the panel or close the tab from any of them. Nothing answers, so Send stays working
// until Stop.
import { defineFixture } from '@/fixtures/define-fixture'
import { SideChatDemo } from './side-chat-demo'
import {
  answeredChat,
  failedChat,
  followUpDraft,
  passageQuote,
  sideReply,
  stoppedChat,
  workingChat
} from './side-chat-samples'

/** "+" in the side panel lists Side chat with the other tools. */
export const entry = defineFixture({ width: 1280, render: () => <SideChatDemo panel="open-page" /> })

/** Just opened: what it knows and may do, beside an empty box. Nothing has been sent. */
export const empty = defineFixture({ width: 1280, render: () => <SideChatDemo panel="side-chat" focus="side" /> })

/** A passage of a reply is selected; the panel is still closed. */
export const passageSelected = defineFixture({ width: 1280, render: () => <SideChatDemo selected /> })

/** Ask in side chat put the passage in the side draft, unsent. The main draft is untouched. */
export const quoteWaiting = defineFixture({
  width: 1280,
  render: () => <SideChatDemo panel="side-chat" sideDraft={{ quotes: [passageQuote] }} focus="side" />
})

/** Both conversations work, each with its own Stop and its own unsent text. */
export const working = defineFixture({
  width: 1280,
  render: () => <SideChatDemo panel="side-chat" chat={workingChat} sideDraft={{ text: followUpDraft }} />
})

/** It can do what the Session can: the expanded work shows the edit and test. */
export const answered = defineFixture({
  width: 1280,
  render: () => <SideChatDemo panel="side-chat" chat={answeredChat} />
})

/** Add to main draft: the answer waits as a removable quote above the text already there. */
export const answerInMainDraft = defineFixture({
  width: 1280,
  render: () => (
    <SideChatDemo
      panel="side-chat"
      chat={answeredChat}
      mainQuotes={[{ quote: sideReply.text, comment: '' }]}
      focus="main"
    />
  )
})

/** Stopped with a follow-up already typed: it stays in the box. */
export const stoppedKeepsDraft = defineFixture({
  width: 1280,
  render: () => <SideChatDemo panel="side-chat" chat={stoppedChat} sideDraft={{ text: followUpDraft }} />
})

/** The answer failed: Try again repeats the question and leaves the follow-up alone. */
export const failedKeepsDraft = defineFixture({
  width: 1280,
  render: () => <SideChatDemo panel="side-chat" chat={failedChat} sideDraft={{ text: followUpDraft }} />
})

/** Side chat asks for its own approval, on the shared card above its own box. */
export const needsApproval = defineFixture({
  width: 1280,
  render: () => <SideChatDemo panel="side-chat" chat={workingChat} approval />
})

/** Closing the tab while it works asks first. Hiding the panel never does. */
export const closeWhileWorking = defineFixture({
  width: 1280,
  render: () => <SideChatDemo panel="side-chat" chat={workingChat} closing="asking" />
})

/**
 * The tab was closed: Undo brings back the conversation and its draft. It stays here for review;
 * closing the tab in any other state gives the real ten seconds.
 */
export const closedWithUndo = defineFixture({
  width: 1280,
  render: () => (
    <SideChatDemo panel="open-page" chat={answeredChat} sideDraft={{ text: followUpDraft }} closing="closed" />
  )
})

/** The smallest window with the sidebar open: the panel is at its 320 px minimum. */
export const narrow = defineFixture({
  width: 840,
  render: () => <SideChatDemo panel="side-chat" chat={answeredChat} />
})
