import type { DashboardQuery, DashboardReply, UsageHistory } from '../generated/contracts'

export interface DashboardSource {
  usage(): Promise<UsageHistory>
  request(query: DashboardQuery): Promise<DashboardReply>
  cancel(requestId: string): Promise<void>
}
