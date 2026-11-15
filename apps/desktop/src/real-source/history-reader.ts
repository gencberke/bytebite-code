import { invoke } from '@tauri-apps/api/core'
import type { HistoryReader } from '../app-source/history-reader'

/** Read failures stay failures; no empty-page or full-Session fallback. */
export const realHistoryReader: HistoryReader = {
  control: (sessionId) => invoke('read_session_control', { sessionId }),
  turns: (sessionId, window) => invoke('read_session_history', { sessionId, window }),
  items: (sessionId, turnId, collection, window) =>
    invoke('read_turn_items', { sessionId, turnId, collection, window }),
  requests: (sessionId, turnId, window) => invoke('read_turn_requests', { sessionId, turnId, window }),
  questions: (sessionId, requestId, window) => invoke('read_request_questions', { sessionId, requestId, window }),
  selections: (sessionId, requestId, questionId, window) =>
    invoke('read_question_selections', { sessionId, requestId, questionId, window }),
  changes: (sessionId, itemId, window) => invoke('read_item_changes', { sessionId, itemId, window }),
  text: (sessionId, textRef, window) => invoke('read_history_text', { sessionId, textRef, window })
}
