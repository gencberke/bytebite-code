import type {
  SessionFindQuery,
  SessionFindResults,
  SessionSearchQuery,
  SessionSearchResults
} from '../generated/contracts'

export interface SessionSearchSource {
  search(query: SessionSearchQuery): Promise<SessionSearchResults>
  find(query: SessionFindQuery): Promise<SessionFindResults>
}
