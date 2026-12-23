import type { ProviderMarkId, ProviderView } from '@/components/session-list/session-list-view'

// Keep each provider's color stable across sorting, filters, metrics and surfaces.
const inks = {
  codex: { bar: 'bg-chart-1', stroke: 'stroke-chart-1', fill: 'fill-chart-1/20' },
  claude: {
    bar: 'bg-provider-claude provider-mono:bg-chart-2',
    stroke: 'stroke-provider-claude provider-mono:stroke-chart-2',
    fill: 'fill-provider-claude/20 provider-mono:fill-chart-2/20'
  },
  opencode: { bar: 'bg-chart-3', stroke: 'stroke-chart-3', fill: 'fill-chart-3/25' },
  antigravity: {
    bar: 'bg-provider-antigravity provider-mono:bg-chart-4',
    stroke: 'stroke-provider-antigravity provider-mono:stroke-chart-4',
    fill: 'fill-provider-antigravity/20 provider-mono:fill-chart-4/30'
  }
} satisfies Record<ProviderMarkId, { bar: string; stroke: string; fill: string }>

export function seriesInk({ mark }: ProviderView) {
  return mark ? inks[mark] : { bar: 'bg-chart-4', stroke: 'stroke-chart-4', fill: 'fill-chart-4/30' }
}
