import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ComposerFlow } from '../../apps/desktop/src/app/composer-flow.ts'
import { ComposerDraftStorage } from '../../apps/desktop/src/app/composer-draft-storage.ts'
import { RealProviders } from '../../apps/desktop/src/real-source/provider-source.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { CommandCatalog, SkillSelection, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */

// GEN-75: Skills chosen in the `/` menu ride beside the text through the same first, next,
// queued and steering operations as attachments.

const receipt = (extra = {}) => ({
  commandId: 'id',
  accepted: true,
  sessionId: null,
  projectId: null,
  turnId: null,
  error: null,
  ...extra
})

/** @type {(name: string, extra?: Partial<SkillSelection>) => SkillSelection} */
const skill = (name, extra = {}) => ({
  providerInstance: 'codex',
  workspace: '/w',
  name,
  path: `/w/.agents/skills/${name}/SKILL.md`,
  source: /** @type {const} */ ('project'),
  userInvocationOnly: false,
  ...extra
})

function flowFor(target, answers, workControl) {
  const calls = []
  const flow = new ComposerFlow(
    {
      commandId: () => 'id',
      workControl,
      submit: async (command) => {
        calls.push(command)
        return answers.shift() ?? receipt()
      }
    },
    () => ({ target, beforeSend: () => undefined, firstMessageAccepted: () => undefined })
  )
  return { flow, calls }
}

test('a message with Skills is sent with them and the accepted draft leaves text and pills', async () => {
  const { flow, calls } = flowFor({ kind: 'session', id: 's' }, [])
  flow.setDraft('focus on errors')
  flow.addSkill(skill('review'))
  flow.addSkill(skill('review'))
  flow.addSkill(skill('ship'))
  assert.deepEqual(
    flow.readSkills().map((chosen) => chosen.name),
    ['review', 'ship'],
    'a Skill already chosen is not added twice'
  )
  await flow.send()
  assert.deepEqual(calls, [
    {
      kind: 'submitAttachedMessage',
      commandId: 'id',
      target: { kind: 'session', sessionId: 's' },
      text: 'focus on errors',
      attachmentIds: [],
      skills: [skill('review'), skill('ship')]
    }
  ])
  assert.equal(flow.readDraft(), '')
  assert.deepEqual(flow.readSkills(), [])
  flow.close()
})

test('a refused message keeps its text and pills with the reason, and a Skill alone can be sent', async () => {
  const refusal = 'review is no longer available in Codex.'
  const { flow, calls } = flowFor({ kind: 'draft', id: 'draft' }, [receipt({ accepted: false, error: refusal })])
  flow.addSkill(skill('review'))
  await flow.send()
  assert.equal(calls[0].target.kind, 'draft')
  assert.equal(calls[0].text, '')
  assert.equal(flow.status().error, refusal)
  assert.deepEqual(
    flow.readSkills().map((chosen) => chosen.name),
    ['review']
  )
  // New session moved to another folder: the pill chosen for the earlier one leaves.
  flow.keepSkillsOf({ kind: 'draft', id: 'draft' }, 'codex', '/other')
  assert.deepEqual(flow.readSkills(), [])
  flow.close()
})

test('a message with Skills queues with the next model, or steers carrying them', async () => {
  const selection = { provider: 'Codex', model: 'gpt-6-luna', effort: 'medium' }
  const steers = []
  const workControl = {
    read: () => ({ sessions: { s: { next: { selection } } } }),
    steerCommand: (sessionId, text, commandId, expectedTurnId, skills) => {
      steers.push(skills)
      return {
        command: {
          kind: 'steerTurn',
          commandId,
          sessionId,
          text,
          expectedTurnId,
          expectedProviderInstance: 'codex',
          ...(skills ? { skills } : {})
        }
      }
    },
    queueCommand: () => assert.fail('a message with Skills queues with them')
  }
  const { flow, calls } = flowFor({ kind: 'session', id: 's' }, [], workControl)
  flow.setDraft('after this turn')
  flow.addSkill(skill('review'))
  await flow.send('queue')
  assert.deepEqual(calls[0].target, { kind: 'queue', sessionId: 's', modelSelection: selection })
  assert.deepEqual(calls[0].skills, [skill('review')])

  flow.setDraft('focus on errors')
  flow.addSkill(skill('review'))
  await flow.send('steer', 'turn')
  assert.deepEqual(steers, [[skill('review')]])
  assert.equal(calls[1].kind, 'steerTurn')
  assert.deepEqual(calls[1].skills, [skill('review')])
  assert.deepEqual(flow.readSkills(), [], 'the accepted steer leaves the pills')
  flow.close()
})

test('editing a queued message changes its Skills only when the pills change', async () => {
  const edits = []
  const workControl = {
    read: () => ({ sessions: { s: { queue: [{ id: 'm' }] } } }),
    editCommand: (sessionId, messageId, text, attachmentIds, commandId, skills) => {
      edits.push(skills)
      return { command: { kind: 'editQueuedMessage', commandId, sessionId, messageId, text, attachmentIds } }
    }
  }
  const { flow } = flowFor({ kind: 'session', id: 's' }, [], workControl)
  flow.beginEdit('s', { id: 'm', text: 'again', skills: [skill('review')] })
  assert.deepEqual(
    flow.editing().skills.map((chosen) => chosen.name),
    ['review']
  )
  flow.setEditText('again, briefly')
  await flow.saveEdit()
  assert.deepEqual(edits, [undefined], "unchanged pills keep the message's Skills")

  flow.beginEdit('s', { id: 'm', text: 'again', skills: [skill('review')] })
  flow.addSkill(skill('ship'))
  flow.removeSkill('review')
  assert.deepEqual(flow.readSkills(), [], "the Session's own draft keeps no pill from the edit")
  await flow.saveEdit()
  assert.deepEqual(
    edits[1].map((chosen) => chosen.name),
    ['ship']
  )
  flow.close()
})

test('a menu without a list says why an instance cannot work instead of loading', async () => {
  const { slashMenuStatus } = await import('../../apps/desktop/src/screens/slash-menu-mapping.ts')
  assert.equal(slashMenuStatus(undefined, 'Codex'), 'Loading commands…')
  assert.equal(
    slashMenuStatus(undefined, 'Codex', 'Provider instance is unavailable.'),
    'Provider instance is unavailable.'
  )
})

test('saved pills are read back only when the engine can read them', (t) => {
  const values = new Map([
    [
      'sphyrna.composerSkills.v1:draft',
      JSON.stringify([skill('review'), { name: 'broken' }, { ...skill('ship'), source: 'elsewhere' }, null])
    ]
  ])
  const localStorage = {
    get length() {
      return values.size
    },
    key: (index) => [...values.keys()][index] ?? null,
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, value),
    removeItem: (key) => values.delete(key)
  }
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { configurable: true, value: { localStorage } })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else delete globalThis.window
  })
  const drafts = new ComposerDraftStorage().read()
  assert.deepEqual(
    drafts.draft.skills.map((chosen) => chosen.name),
    ['review']
  )
})

test('a catalog changing publishes only to its own readers, once', () => {
  const source = new RealProviders(async () => partialWire({ accepted: true }))
  /** @type {CommandCatalog} */
  const catalog = {
    providerInstance: 'codex',
    workspace: '/w',
    generation: 1,
    state: { kind: 'ready' },
    refreshing: false,
    checkedAtMs: 1,
    entries: []
  }
  // The connection keeps a part's array until that part changes.
  /** @type {Snapshot} */
  const base = partialWire({ providerChecks: [], providerProfiles: [], restartContinuations: [], draft: null })
  /** @type {(commandCatalogs: CommandCatalog[]) => Snapshot} */
  const snapshot = (commandCatalogs) => ({ ...base, commandCatalogs })
  source.update(snapshot([]))
  const providers = source.read()
  let providerUpdates = 0
  let catalogUpdates = 0
  source.subscribe(() => providerUpdates++)
  source.subscribeCommandCatalogs(() => catalogUpdates++)
  source.updateCommandCatalog('codex', '/w', catalog)
  assert.deepEqual(source.readCommandCatalogs(), [catalog])
  // The connection's own copy of the same list, in the next snapshot, changes nothing.
  source.update(snapshot([catalog]))
  assert.equal(catalogUpdates, 1)
  assert.equal(providerUpdates, 0, 'the provider list, and the screens reading it, are untouched')
  assert.equal(source.read(), providers)
})
