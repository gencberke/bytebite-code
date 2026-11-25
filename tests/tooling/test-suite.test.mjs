import assert from 'node:assert/strict'
import { test } from 'node:test'
import { DOMAINS, HOLISTIC_JOURNEYS } from '../domain-manifest.mjs'
import {
  auditDomainManifest,
  buildExecutionPlan,
  formatSuiteReport,
  parseSuiteArguments
} from '../../scripts/test-suite-lib.mjs'

test('repository domain manifest passes full anti-manipulation and orphan-coverage audit', () => {
  const result = auditDomainManifest()
  assert.deepEqual(result.errors, [], `Domain manifest audit failed:\n${result.errors.join('\n')}`)
  assert.equal(result.ok, true)
  assert.ok(result.stats.domains >= 10)
  assert.ok(result.stats.journeys >= 1)
  assert.ok(result.stats.appTests >= 40)
  assert.ok(result.stats.componentTests >= 40)
})

test('test-suite CLI strictly enforces D-48 window safety and rejects invalid selectors', () => {
  const ws = parseSuiteArguments(['--domain', 'workspace-files'])
  assert.deepEqual(
    ws.selectedDomains.map((d) => d.id),
    ['workspace-files']
  )
  assert.equal(ws.native, false)
  assert.equal(ws.measure, false)
  assert.deepEqual(ws.layers, ['app', 'component', 'tooling', 'engine'])

  const planHeadless = buildExecutionPlan(ws)
  assert.ok(planHeadless.length >= 3)
  assert.ok(planHeadless.every((step) => step.opensWindow === false))

  const wsNative = parseSuiteArguments(['--domain', 'workspace-files', '--native'])
  const planNative = buildExecutionPlan(wsNative)
  assert.ok(planNative.some((step) => step.layer === 'native' && step.opensWindow === true))
  assert.ok(planNative.every((step) => step.evidenceTier !== 'native-live-provider'))

  // Holistic journeys require explicit --native unless inspecting with --dry-run.
  assert.throws(() => parseSuiteArguments(['--journey', 'daily-driver']), /pass --native/)
  const journeyDry = parseSuiteArguments(['--journey', 'daily-driver', '--dry-run'])
  const journeyPlan = buildExecutionPlan(journeyDry)
  assert.equal(journeyPlan.length, 1)
  assert.equal(journeyPlan[0].id, 'journey:daily-driver')
  assert.equal(journeyPlan[0].opensWindow, true)

  // Windowed layers cannot sneak in via --layer without explicit opt-in flags.
  assert.throws(() => parseSuiteArguments(['--domain', 'workspace-files', '--layer', 'native']), /pass --native/)
  assert.throws(() => parseSuiteArguments(['--domain', 'workspace-files', '--layer', 'measure']), /pass --measure/)
  assert.throws(() => parseSuiteArguments(['--domain', 'providers-codex', '--live']), /--live requires --native/)

  // Unknown flags, merged shell words, and empty selections are refused.
  assert.throws(() => parseSuiteArguments([]), /Select what to verify/)
  assert.throws(() => parseSuiteArguments(['--unknown']), /Unknown argument/)
  assert.throws(() => parseSuiteArguments(['--domain workspace-files']), /Unknown argument/)
  assert.throws(() => parseSuiteArguments(['--domain', 'nonexistent']), /Unknown domain/)
  assert.throws(() => parseSuiteArguments(['--tag', 'nonexistent']), /Unknown tag/)
  assert.throws(() => parseSuiteArguments(['--journey', 'nonexistent', '--dry-run']), /Unknown journey/)
  assert.throws(() => parseSuiteArguments(['--list', '--all']), /--list takes no other/)
  assert.throws(() => parseSuiteArguments(['--audit', '--all']), /--audit takes no other/)
})

test('anti-manipulation audit catches mislabeled fake-adapter evidence and unlabeled live suites', () => {
  const tamperedDomains = [
    {
      ...DOMAINS[0],
      id: 'tampered',
      nativeCases: [
        {
          id: 'fake-disguised-as-real',
          args: ['--case', 'A2'],
          evidenceTier: 'native-scripted-provider',
          description: 'Dishonestly labeled fake adapter case'
        },
        {
          id: 'unmarked-live',
          args: ['--live'],
          evidenceTier: 'native-live-provider',
          description: 'Live case missing live: true guard'
        }
      ]
    }
  ]

  const audit = auditDomainManifest({ domains: tamperedDomains, journeys: HOLISTIC_JOURNEYS })
  assert.equal(audit.ok, false)
  assert.ok(audit.errors.some((e) => e.includes("evidenceTier='native-test-adapter'")))
  assert.ok(audit.errors.some((e) => e.includes('MUST set live: true')))
})

test('formatSuiteReport separates evidence tiers and records skipped windowed layers truthfully', () => {
  const md = formatSuiteReport({
    createdAt: '2026-11-25T16:00:00Z',
    status: 'passed',
    source: { commit: 'abcdef123456', uncommittedFiles: 0 },
    sourceChangedDuringRun: false,
    selection: { domains: ['workspace-files'], journeys: [], layers: ['app', 'component'] },
    steps: [
      {
        id: 'app:workspace-files',
        layer: 'app',
        evidenceTier: 'logic',
        status: 'passed',
        durationMs: 420,
        description: '5 app logic test file(s)'
      }
    ],
    notExecutedLayers: ['Native WebKit suites were skipped (pass --native to open real app windows, D-48).']
  })
  assert.match(md, /## Step Results by Evidence Tier/)
  assert.match(md, /`logic`/)
  assert.match(md, /## Not Executed \(Explicit Opt-In Required\)/)
})
