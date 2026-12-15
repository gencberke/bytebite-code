#!/usr/bin/env node
/**
 * Permanent, dynamic domain & holistic test runner for ByteBite Code (`pnpm test:suite`).
 *
 * Reads `tests/domain-manifest.mjs` and runs selected domains or holistic
 * multi-domain user journeys across any combination of layers while keeping
 * every evidence tier distinct and honoring the D-48 window-opening rule.
 *
 * Examples:
 *   pnpm test:suite --list
 *   pnpm test:suite --audit
 *   pnpm test:suite --domain workspace-files
 *   pnpm test:suite --domain workspace-files,settings-and-appearance --layer app,component
 *   pnpm test:suite --tag daily-driver
 *   pnpm test:suite --journey daily-driver --native
 *   pnpm test:suite --all --dry-run
 */
import { spawnSync } from 'node:child_process'
import { mkdir, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'
import { DOMAINS, EVIDENCE_TIERS, HOLISTIC_JOURNEYS } from '../tests/domain-manifest.mjs'
import { sourceChanged, sourceIdentity } from './source-identity.mjs'
import {
  SUITE_USAGE,
  auditDomainManifest,
  buildExecutionPlan,
  formatSuiteReport,
  parseSuiteArguments
} from './test-suite-lib.mjs'

let options
try {
  options = parseSuiteArguments(process.argv.slice(2))
} catch (error) {
  console.error(`${error.message}\n\n${SUITE_USAGE}`)
  process.exit(2)
}

if (options.list) {
  console.log('Domains:\n')
  for (const d of DOMAINS) {
    const status = d.enabled === false ? ' [disabled]' : ''
    const counts = [
      `app=${d.appTests.length}`,
      `component=${d.componentTests.length}`,
      `tooling=${d.toolingTests.length}`,
      `engine=${d.engineSuites.length}`,
      `native=${d.nativeCases.length}`,
      `measure=${d.measureCases.length}`
    ].join(', ')
    console.log(`- ${d.id}${status} — ${d.title}`)
    console.log(`    tags: ${d.tags.join(', ')} | ${counts}`)
    console.log(`    ${d.description}`)
  }
  console.log('\nHolistic Journeys (real desktop app; require --native):\n')
  for (const j of HOLISTIC_JOURNEYS) {
    const status = j.enabled === false ? ' [disabled]' : ''
    console.log(`- ${j.id}${status} — ${j.title} [${j.evidenceTier}]`)
    console.log(`    covers: ${j.domainsCovered.join(', ')}`)
    console.log(`    ${j.description}`)
  }
  console.log('\nEvidence Tiers:\n')
  for (const [tier, info] of Object.entries(EVIDENCE_TIERS)) {
    console.log(`- ${tier.padEnd(26)} ${info.label}`)
  }
  process.exit(0)
}

if (options.audit) {
  const result = auditDomainManifest()
  console.log(
    `Manifest audit: ${result.ok ? 'PASSED' : 'FAILED'} ` +
      `(${result.stats.domains} domains, ${result.stats.journeys} holistic journeys, ` +
      `${result.stats.appTests} app, ${result.stats.componentTests} component, ${result.stats.toolingTests} tooling tests)`
  )
  for (const warning of result.warnings) console.warn(`  WARN: ${warning}`)
  for (const error of result.errors) console.error(`  FAIL: ${error}`)
  process.exit(result.ok ? 0 : 1)
}

const plan = buildExecutionPlan(options)
const notExecutedLayers = []
if (!options.native && options.selectedDomains.some((d) => (d.nativeCases ?? []).length)) {
  notExecutedLayers.push('Native WebKit suites were skipped (pass --native to open real app windows, D-48).')
}
if (options.native && !options.live && options.selectedDomains.some((d) => (d.nativeCases ?? []).some((c) => c.live))) {
  notExecutedLayers.push('Live installed provider suites were skipped (pass --native --live to hit real CLIs).')
}
if (!options.measure && options.selectedDomains.some((d) => (d.measureCases ?? []).length)) {
  notExecutedLayers.push('Performance matrix cases were skipped (pass --measure to run staged release benchmarks).')
}

if (options.dryRun) {
  console.log(`Dry run (${plan.length} step(s)):\n`)
  for (const step of plan) {
    const winTag = step.opensWindow ? ' [opens window]' : ''
    console.log(`- [${step.layer} | ${step.evidenceTier}]${winTag} ${step.id}`)
    console.log(`    cmd: ${step.command} ${step.args.join(' ')}`)
  }
  if (notExecutedLayers.length) {
    console.log('\nNot included in this selection:')
    for (const note of notExecutedLayers) console.log(`  - ${note}`)
  }
  process.exit(0)
}

if (!plan.length) {
  console.error('Selection produced zero runnable steps for the chosen layers.')
  for (const note of notExecutedLayers) console.error(`  - ${note}`)
  process.exit(2)
}

const outDir = resolve('artifacts/suite-runs', new Date().toISOString().replaceAll(':', '-'))
await mkdir(outDir, { recursive: true })

const sourceBefore = sourceIdentity()
const env = {
  ...process.env,
  PATH: `${homedir()}/.cargo/bin:${process.env.PATH}`
}

const stepResults = []
let anyFailed = false

// Always run every planned step so one failure never hides the state of the rest,
// while still exiting nonzero if ANY step fails.
for (const [index, step] of plan.entries()) {
  console.log(`\n=== [${index + 1}/${plan.length}] ${step.id} (${step.evidenceTier}) ===`)
  const started = Date.now()
  const child = spawnSync(step.command, step.args, {
    cwd: resolve(step.cwd),
    env,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024
  })
  const durationMs = Date.now() - started
  const logName = `${String(index + 1).padStart(2, '0')}-${step.id.replace(/[^a-z0-9._-]+/gi, '_')}.log`
  const logOutput = `${child.stdout ?? ''}${child.stderr ?? ''}${child.error ? `\n${child.error}\n` : ''}`
  await writeFile(join(outDir, logName), logOutput)
  if (child.stdout) process.stdout.write(child.stdout)
  if (child.stderr) process.stderr.write(child.stderr)

  const status = child.status === 0 ? 'passed' : child.status === 3 && step.layer === 'native' ? 'unverified' : 'failed'
  if (status !== 'passed') anyFailed = true

  stepResults.push({
    id: step.id,
    layer: step.layer,
    domains: step.domains,
    evidenceTier: step.evidenceTier,
    opensWindow: step.opensWindow,
    description: step.description,
    command: `${step.command} ${step.args.join(' ')}`,
    status,
    exitCode: child.status,
    durationMs,
    logFile: logName
  })
}

const sourceAfter = sourceIdentity()
const summary = {
  createdAt: new Date().toISOString(),
  status: stepResults.some((s) => s.status === 'failed')
    ? 'failed'
    : stepResults.some((s) => s.status === 'unverified')
      ? 'unverified'
      : 'passed',
  source: sourceBefore,
  sourceChangedDuringRun: sourceChanged(sourceBefore, sourceAfter),
  selection: {
    domains: options.selectedDomains.map((d) => d.id),
    journeys: options.selectedJourneys.map((j) => j.id),
    layers: options.layers,
    native: options.native,
    measure: options.measure,
    live: options.live
  },
  steps: stepResults,
  notExecutedLayers
}

const report = formatSuiteReport(summary)
await writeFile(join(outDir, 'summary.json'), JSON.stringify(summary, null, 2))
await writeFile(join(outDir, 'report.md'), report)

console.log(`\n${report}`)
console.log(`Suite artifacts: ${outDir}`)
process.exit(anyFailed ? 1 : 0)
