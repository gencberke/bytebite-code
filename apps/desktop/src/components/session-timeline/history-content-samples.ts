import type { HistoryContentView } from './history-content-view'
export const loadingHistoryContent: HistoryContentView = { pending: true }
export const failedHistoryContent: HistoryContentView = { pending: false, error: 'Content could not be loaded.' }
