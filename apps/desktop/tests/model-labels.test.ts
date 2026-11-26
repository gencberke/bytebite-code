import assert from 'node:assert/strict'
import test from 'node:test'
import type { ProviderInstance, ProviderState } from '../src/app-source/provider-source'
import { modelLabels } from '../src/screens/model-labels'

// The sidebar, Session header and inspector name a Session's model from the provider catalog.
// A Session started on the built-in Claude account kept showing "opus" once that account was
// signed out, though the owner's other Claude account lists "opus" as "Opus 5.5".

function instance(id: string, provider: ProviderInstance['provider'], models: [string, string][]): ProviderInstance {
  return {
    id,
    provider,
    name: id,
    command: provider.toLowerCase(),
    configDirectory: '',
    status: models.length ? 'ready' : 'signed-out',
    version: null,
    models: models.map(([modelId, label]) => ({
      id: modelId,
      label,
      efforts: ['medium'],
      defaultEffort: 'medium',
      isDefault: false
    })),
    catalogStale: false,
    reason: null,
    capabilities: { steer: false, questions: true, plan: false }
  }
}

const providers: ProviderState = {
  selectedId: 'berkedev',
  instances: [
    instance('claude', 'Claude', []),
    instance('codex', 'Codex', [['opus', 'Not a Claude model']]),
    instance('berkedev', 'Claude', [
      ['opus', 'Opus 5.5'],
      ['haiku', 'Haiku 5.5']
    ])
  ]
}

test('a model keeps its name when its own account has no catalog', () => {
  const label = modelLabels(providers, null)()
  assert.equal(label('opus', 'claude'), 'Opus 5.5', 'another Claude account names it')
  assert.equal(label('haiku', 'claude'), 'Haiku 5.5')
  assert.equal(label('opus', 'berkedev'), 'Opus 5.5', 'its own account names it first')
})

test('only a model no account of its provider lists shows as itself', () => {
  const label = modelLabels(providers, null)()
  assert.equal(label('sonnet', 'claude'), 'sonnet')
  assert.equal(label('opus', 'gone'), 'opus', 'an unknown account borrows from no one')
  const withoutClaude: ProviderState = {
    ...providers,
    instances: [instance('claude', 'Claude', []), instance('codex', 'Codex', [['opus', 'Not a Claude model']])]
  }
  assert.equal(modelLabels(withoutClaude, null)()('opus', 'claude'), 'opus', 'another provider never names it')
})
