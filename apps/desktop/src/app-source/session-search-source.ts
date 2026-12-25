import type {
  SessionFindQuery,
  SessionFindResults,
  SessionSearchQuery,
  SessionSearchResults
} from '../generated/contracts'

export interface SessionSearchSource {
  search(query: SessionSearchQuery): Promise<SessionSearchResults>
  /** Title ranking only, independent of a pending message index build. */
  titles?(query: SessionSearchQuery): Promise<SessionSearchResults>
  find(query: SessionFindQuery): Promise<SessionFindResults>
}
