// Fixed data for the compaction notice fixtures. Token figures are the spec's
// live Claude Code probe.
import type { CompactionNoticeView } from './compaction-notice-view'

/** The time the running notices' fixtures show: 12 seconds after they started. */
export const compactionNow = Date.UTC(2026, 11, 25, 13, 0, 12)
const startedAtMs = compactionNow - 12_000

export const compactionNotices = {
  running: { state: 'running', trigger: 'manual' },
  awayRunning: { state: 'running', trigger: 'beforeCacheExpires', startedAtMs },
  returnRunning: { state: 'running', trigger: 'onReturn', startedAtMs },
  completedWithTokens: { state: 'completed', trigger: 'manual', tokens: { before: '29,516', after: '9,196' } },
  completedWithoutTokens: { state: 'completed', trigger: 'manual' },
  beforeCacheExpires: {
    state: 'completed',
    trigger: 'beforeCacheExpires',
    tokens: { before: '214,880', after: '38,412' }
  },
  onReturn: { state: 'completed', trigger: 'onReturn', tokens: { before: '245,031', after: '41,207' } },
  stopped: { state: 'stopped', trigger: 'manual' },
  failed: {
    state: 'failed',
    trigger: 'manual',
    reason: 'Antigravity did not compact the conversation.',
    details: 'stopReason: end_turn\nagent message: "I can summarize our conversation so far: …"'
  }
} satisfies Record<string, CompactionNoticeView>
