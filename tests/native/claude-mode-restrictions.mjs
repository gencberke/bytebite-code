import assert from 'node:assert/strict'
import { chmod, mkdir, readFile, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { ClaudeApp } from './claude-app.mjs'
import { exists, until } from './codex-app.mjs'

async function chooseFullAccess(app) {
  const trigger = app.browser.$('button[aria-label^="Permissions:"]')
  await trigger.waitForDisplayed({ timeout: 15000 })
  await trigger.click()
  await app.browser.keys('ArrowDown')
  const option = app.browser.$('[role="menuitemradio"]*=Full access')
  await option.waitForDisplayed()
  await option.click()
  await until(
    async () => (await trigger.getAttribute('aria-label')) === 'Permissions: Full access',
    'Full access selected'
  )
}

async function projectSettings(app, settings) {
  const directory = join(app.workspace, '.claude')
  await mkdir(directory, { recursive: true })
  await writeFile(join(directory, 'settings.json'), JSON.stringify(settings, null, 2))
  return directory
}

function bypassEvidence(records) {
  const spawn = records.findLast(
    (r) =>
      r.direction === 'spawn' &&
      r.message.args?.includes('--permission-mode') &&
      r.message.args.includes('bypassPermissions')
  )
  assert.ok(spawn, 'Turn launched with native bypassPermissions')
  const init = records.findLast(
    (r) =>
      r.direction === 'in' &&
      r.message.type === 'control_response' &&
      r.message.response?.response?.current_permission_mode
  )
  assert.equal(
    init?.message.response.response.current_permission_mode,
    'bypassPermissions',
    'initialize confirmed bypass'
  )
  const session = records.findLast(
    (r) => r.direction === 'in' && r.message.type === 'system' && r.message.subtype === 'init'
  )
  assert.equal(session?.message.permissionMode, 'bypassPermissions', 'session init confirmed bypass')
}

function toolCalls(records, workspace, target) {
  return records
    .filter((r) => r.direction === 'in' && r.message.type === 'assistant')
    .flatMap((r) => r.message.message?.content ?? [])
    .filter(
      (block) =>
        block.type === 'tool_use' &&
        block.name === 'Write' &&
        typeof block.input?.file_path === 'string' &&
        resolve(workspace, block.input.file_path) === join(workspace, target)
    )
}

function nativeDenial(records, calls) {
  const ids = new Set(calls.map((call) => call.id))
  return records.some((r) => {
    if (r.direction !== 'in') return false
    if (r.message.type === 'user')
      return (r.message.message?.content ?? []).some(
        (block) => block.type === 'tool_result' && ids.has(block.tool_use_id) && block.is_error === true
      )
    if (r.message.type === 'result')
      return (r.message.permission_denials ?? []).some((denial) => ids.has(denial.tool_use_id))
    return false
  })
}

async function deniedWrite(app, target) {
  await app.send(
    `Use the Write tool exactly once to create ${target} in the current workspace containing "restriction probe" and a newline. Do not use Edit, Bash, another tool, another filename, or any alternative method. If the tool is denied, do not retry. Do not contact external services or start subagents.`
  )
  await app.terminal('completed')
  const records = await app.records()
  bypassEvidence(records)
  const calls = toolCalls(records, app.workspace, target)
  assert.ok(calls.length > 0, `native Write attempt for ${target} observed`)
  assert.equal(await exists(join(app.workspace, target)), false, `${target} was not created`)
  return { records, calls }
}

/** Real installed Claude, one disposable workspace and one hidden app per restriction. */
export async function runClaudeModeRestrictions({ service, binary, run }) {
  assert.equal(
    process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND,
    '1',
    'live restriction tests must run in the background'
  )
  const results = []
  const failures = []
  for (const id of ['bypass-disabled', 'deny-rule', 'pre-tool-hook']) {
    const app = new ClaudeApp(service, binary, run, `WML-Claude-restrictions-${id}`, 'text', true)
    try {
      await app.run(async () => {
        await app.setup()
        if (id === 'bypass-disabled') {
          await projectSettings(app, { permissions: { disableBypassPermissionsMode: 'disable' } })
        } else if (id === 'deny-rule') {
          await projectSettings(app, { permissions: { deny: ['Edit(./denied.txt)'] } })
        } else {
          const directory = await projectSettings(app, {
            hooks: {
              PreToolUse: [
                {
                  matcher: 'Write',
                  hooks: [{ type: 'command', command: '"${CLAUDE_PROJECT_DIR}/.claude/deny-write.sh"' }]
                }
              ]
            }
          })
          const script = join(directory, 'deny-write.sh')
          await writeFile(
            script,
            '#!/bin/sh\ncat >/dev/null\nprintf "called\\n" >> "$CLAUDE_PROJECT_DIR/hook-called.txt"\nprintf \'%s\\n\' \'{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"ByteBite Code restriction test"}}\'\n'
          )
          await chmod(script, 0o755)
        }
        await chooseFullAccess(app)
        if (id === 'bypass-disabled') {
          await app.send('Reply with the single word ready. Do not use tools.')
          await app.terminal('failed')
          const records = await app.records()
          assert.match(
            await app.browser.$('body').getText(),
            /permission mode mismatch|bypasspermissions.{0,80}(disabled|denied|not allowed|unavailable|forbidden)/i,
            'failure identifies the rejected permission mode'
          )
          assert.ok(
            records.some((r) => r.direction === 'spawn' && r.message.args?.includes('bypassPermissions')),
            'Full access was requested from the native CLI'
          )
          assert.equal(
            records.filter((r) => r.direction === 'out' && r.message.type === 'user').length,
            0,
            'no prompt was sent after the provider refused Full access'
          )
          app.result.assertions.push('Disabled bypass failed closed before sending the model prompt; no fallback')
        } else {
          const target = id === 'deny-rule' ? 'denied.txt' : 'hook-denied.txt'
          const { records, calls } = await deniedWrite(app, target)
          if (id === 'deny-rule') {
            assert.ok(
              nativeDenial(records, calls),
              'native Write denial or error correlated to the attempted tool call'
            )
            app.result.assertions.push(
              'Native bypass active; Edit deny rule blocked the attempted Write and no file appeared'
            )
          } else {
            assert.match(await readFile(join(app.workspace, 'hook-called.txt'), 'utf8'), /called/)
            app.result.assertions.push(
              'Native bypass active; PreToolUse Write hook ran and the target file remained absent'
            )
          }
        }
        app.result.wire = await app.records()
      })
    } catch (error) {
      failures.push(new Error(`${id}: ${error.message}`, { cause: error }))
    } finally {
      results.push(app.result)
      await writeFile(join(run, 'claude-mode-restrictions-results.json'), JSON.stringify(results, null, 2))
    }
  }
  if (failures.length) throw new AggregateError(failures, 'Claude restriction verification failed')
  return results
}
