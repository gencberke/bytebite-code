import type {
  EngineEvent,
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
  /** A retained history may retry an interrupted read after the transport catches up. */
  onReconnect?(listener: () => void): () => void
  control(sessionId: string): Promise<SessionControl>
  /** Controls and the history changes through their exact sequence. No updates
   * field means the reader must repair its bounded window from a snapshot. */
  resume?(
    sessionId: string,
    epoch: string,
    after: number
  ): Promise<{ control: SessionControl; updates?: EngineEvent[] }>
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
