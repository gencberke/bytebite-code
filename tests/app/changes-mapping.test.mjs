import assert from 'node:assert/strict'
import { test } from 'node:test'
import { changesBoundary } from '../../apps/desktop/src/screens/changes-mapping.ts'
/** @import { SessionChanges } from '../../apps/desktop/src/app-source/changes-source.ts' */

test('the baseline notice describes the selected scope and never labels untracked work as a captured diff', () => {
  /** @type {SessionChanges} */
  const state = {
    git: 'available',
    baselinePosition: 0,
    selectedScope: 'all',
    turns: [{ turnId: 'seven', position: 6, status: 'ready', files: [] }],
    data: { kind: 'ready', files: [] }
  }
  assert.equal(changesBoundary(state).title, 'From the initial workspace baseline')
  assert.equal(changesBoundary({ ...state, selectedScope: 'seven' }).title, 'From before Turn 7')
  state.baselinePosition = 3
  assert.equal(changesBoundary(state).title, 'Tracking from before Turn 4')
  assert.equal(changesBoundary({ ...state, selectedScope: 'seven' }).title, 'From before Turn 7')
  state.turns[0].status = 'untracked'
  assert.equal(changesBoundary({ ...state, selectedScope: 'seven' }).title, 'Turn 7 is untracked')
})
