// PLANNED (D-106): samples for the shown-models preview. Lists as long as the real ones: on 2027-01-01 OpenCode reported
// about forty models from two sources, and a user with many sources gets thousands.
import { providers } from '@/components/session-list/session-list-samples'
import type { ProviderView } from '@/components/session-list/session-list-view'

/** `name` is the provider's own text. A source is whose models they are; only OpenCode has several. */
export type ModelSource = { id: string; label?: string; names: string[] }
export type ProviderModelsView = { id: string; provider: ProviderView; version: string; sources: ModelSource[] }

const list = (names: string) => names.trim().split(/\s*,\s*/)

const go = list(`claude-haiku-5-5, deepseek-v4-pro, deepseek-v4.1-flash, deepseek-v4.1-flash-fast, gemini-4-argon,
  glm-5.3, glm-5.3-flash, glm-5.4, gpt-5.6-luna, gpt-6-luna, grok-4.7, hy4, hy4-flash, kimi-k3, kimi-k3.1-pro,
  kimi-k3.2-flash, longcat-2.5, mimo-v2.6-flash, mimo-v2.6-pro, minimax-m3, minimax-m3.1-flash, minimax-m4,
  muse-ember-1.1, qwen3.7-plus, qwen3.8-flash, qwen3.8-max, qwen4-max, step-5, subq-savant-1.4, subq-savant-1.5`)
const free = list(`deepseek-v4.1-flash-free, flint-v1.1-free, hy4-flash-free, mimo-v2.6-flash-free,
  muse-ember-1.1-free, nemotron-3.5-lightning-free, nemotron-3.5-super-vl-free`)

export const openCode: ProviderModelsView = {
  id: 'opencode',
  provider: providers.opencode,
  version: '2.4.5',
  sources: [
    { id: 'opencode-go', label: 'opencode-go', names: go },
    { id: 'opencode', label: 'opencode', names: free }
  ]
}

const grown = (count: number) =>
  Array.from({ length: count }, (_, i) => {
    const maker = ['glm', 'qwen', 'kimi', 'llama', 'mistral', 'deepseek', 'gemma', 'phi', 'nova', 'command'][i % 10]
    const turn = Math.floor(i / 10)
    return `${maker}-${3 + Math.floor(turn / 3)}${['', '-flash', '-pro'][turn % 3]}`
  })

/** Several sources signed in: too many to lay out at once. */
export const manySources: ProviderModelsView = {
  ...openCode,
  sources: [
    ...openCode.sources,
    { id: 'openrouter', label: 'openrouter', names: grown(190) },
    { id: 'groq', label: 'groq', names: grown(20) },
    { id: 'amazon-bedrock', label: 'amazon-bedrock', names: grown(70) }
  ]
}

export const codex: ProviderModelsView = {
  id: 'codex',
  provider: providers.codex,
  version: '0.180.0',
  sources: [
    {
      id: 'codex',
      names: list(`GPT-6.3-Astra, GPT-6.2-Astra, GPT-6.2-Sol, GPT-6.1-Terra, GPT-6.1-Sol, GPT-6-Astra, GPT-6-Sol,
        GPT-6-Luna, GPT-5.6-Luna`)
    }
  ]
}

export const providerModels: ProviderModelsView[] = [
  {
    id: 'claude',
    provider: providers.claude,
    version: '2.1.311',
    sources: [{ id: 'claude', names: ['Opus 5.5', 'Opus 5.5 1M', 'Sonnet 5.5', 'Haiku 5.5'] }]
  },
  codex,
  {
    id: 'antigravity',
    provider: providers.antigravity,
    version: '1.6.4',
    sources: [
      {
        id: 'antigravity',
        names: ['Gemini Pro', 'Gemini Flash', 'Gemini Flash Lite', 'Claude Opus 5.5', 'Claude Sonnet 5.5']
      }
    ]
  },
  openCode
]

/** What a user who works with a handful of models keeps. */
export const handful = {
  opencode: ['glm-5.4', 'kimi-k3.1-pro', 'qwen4-max', 'deepseek-v4-pro', 'minimax-m4', 'deepseek-v4.1-flash-free'],
  codex: ['GPT-6.3-Astra', 'GPT-6.2-Sol', 'GPT-6-Luna']
}
