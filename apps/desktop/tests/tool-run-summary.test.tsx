import assert from 'node:assert/strict'
import test from 'node:test'
import { toolRunSummary } from '../src/components/session-timeline/tool-call-wording'
import type { ToolCallView } from '../src/components/session-timeline/timeline-view'

const call = (kind: ToolCallView['kind'], target: string): Pick<ToolCallView, 'kind' | 'status' | 'target'> => ({
  kind,
  status: 'succeeded',
  target
})

test('a folded run lists what it did with commas and no closing "and" (D-62)', () => {
  const reads = ['a.rs', 'b.rs', 'c.rs', 'd.rs'].map((path) => call('read', path))
  assert.equal(
    toolRunSummary([...reads, call('command', 'cargo test'), call('command', 'git status')], false),
    'Read 4 files, ran 2 commands'
  )
  assert.equal(
    toolRunSummary([call('list', 'src'), call('command', 'ls'), call('read', 'README.md')], false),
    'Listed 1 directory, ran 1 command, read 1 file'
  )
  assert.equal(toolRunSummary([call('read', 'a.rs')], false), 'Read 1 file')
})
