import type {
  HistoryFileChange,
  HistoryItem,
  HistoryItemCollection,
  HistoryPage,
  HistoryQuestionAnswer,
  HistoryQuestionSelection,
  HistoryRequest,
  HistoryTextChunk,
  HistoryTextRef,
  HistoryTextWindow,
  HistoryWindow,
  SessionControl,
  TurnOverview
} from '../generated/contracts'

/** Both application modes provide the generated bounded read contract. */
export interface HistoryReader {
  control(sessionId: string): Promise<SessionControl>
  turns(sessionId: string, window: HistoryWindow): Promise<HistoryPage<TurnOverview>>
  items(
    sessionId: string,
    turnId: string,
    collection: HistoryItemCollection,
    window: HistoryWindow
  ): Promise<HistoryPage<HistoryItem>>
  /** A Session's provider subagents across all its Turns, in launch order (GEN-308). */
  subagents(sessionId: string, window: HistoryWindow, list: boolean): Promise<HistoryPage<HistoryItem>>
  /** One subagent's own Items, by its `subagent` Item id (GEN-308). */
  subagentActivity(sessionId: string, childItemId: string, window: HistoryWindow): Promise<HistoryPage<HistoryItem>>
  requests(sessionId: string, turnId: string, window: HistoryWindow): Promise<HistoryPage<HistoryRequest>>
  questions(sessionId: string, requestId: string, window: HistoryWindow): Promise<HistoryPage<HistoryQuestionAnswer>>
  selections(
    sessionId: string,
    requestId: string,
    questionId: string,
    window: HistoryWindow
  ): Promise<HistoryPage<HistoryQuestionSelection>>
  changes(sessionId: string, itemId: string, window: HistoryWindow): Promise<HistoryPage<HistoryFileChange>>
  text(sessionId: string, textRef: HistoryTextRef, window: HistoryTextWindow): Promise<HistoryTextChunk>
}
