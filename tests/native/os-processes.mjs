/**
 * Facts about an acceptance host's own processes, by exact process id: which process renders its
 * page, and each process's resident memory, CPU time and start time for resource sampling.
 * macOS takes the renderer from the host's acceptance-only WKWebView getter and the facts from
 * ps. Windows takes the renderer from the host's WebView2 process tree, which the host does not
 * report itself, and the facts from one PowerShell session kept open while sampling.
 */
import assert from 'node:assert/strict'
import { execFile, spawn } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { promisify } from 'node:util'
import { hostPid } from './app-quit.mjs'

/** A process outside the provider tree that must survive shutdown and recovery. */
export function startSentinel() {
  return spawn(process.execPath, ['-e', 'setTimeout(() => {}, 120000)'], { stdio: 'ignore', windowsHide: true })
}

const run = promisify(execFile)
const windows = process.platform === 'win32'
const encoded = (script) => Buffer.from(script, 'utf16le').toString('base64')
const powershell = (script) =>
  run('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', encoded(script)], {
    windowsHide: true,
    timeout: 60000
  })

/** Identify the work child independently of the peer that announced its PID. */
export async function windowsParent(pid) {
  assert.ok(Number.isSafeInteger(pid) && pid > 1)
  const { stdout } = await powershell(`(Get-CimInstance Win32_Process -Filter "ProcessId=${pid}").ParentProcessId`)
  return Number(stdout.trim())
}

/** How the renderer was found, for the sample's attribution. */
export const rendererAttribution = windows
  ? 'the only renderer of the WebView2 browser process the host started, from the process tree'
  : 'acceptance-only exact WKWebView getter; guarded int signature'

/** What the CPU figures are, for the sample's limits. */
export const sampledCpu = windows ? 'CPU is process time; Windows has no sampled CPU percentage' : 'ps CPU is sampled'

/**
 * A reader of the host and its page's renderer, `{ host, webContent, valid }`. macOS reads the
 * host's getter record on every call. On Windows the host starts one WebView2 browser process,
 * which starts the page's renderer; anything but exactly one of each is not valid, so the
 * identity is never a guess. The process tree is read until it is valid and then kept: a later
 * renderer change shows as a missing process in the facts.
 */
export function rendererIdentities(control) {
  if (!windows) return async () => JSON.parse(await readFile(join(control, 'renderer-process.json'), 'utf8'))
  let found
  return async () =>
    found ?? (await treeIdentity(control).then((identity) => (identity.valid ? (found = identity) : identity)))
}

async function treeIdentity(control) {
  const host = await hostPid(control)
  const { stdout } = await powershell(
    `$all = @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,CommandLine)
$browsers = @($all | Where-Object { $_.ParentProcessId -eq ${host} -and $_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -notmatch '--type=' })
$renderers = @($all | Where-Object { $browsers.ProcessId -contains $_.ParentProcessId -and $_.CommandLine -match '--type=renderer' })
ConvertTo-Json -Compress -InputObject @{ browsers = @($browsers | ForEach-Object { $_.ProcessId }); renderers = @($renderers | ForEach-Object { $_.ProcessId }) }`
  )
  const { browsers, renderers } = JSON.parse(stdout)
  const valid = browsers.length === 1 && renderers.length === 1
  return { host, webContent: valid ? renderers[0] : 0, valid, browsers, renderers }
}

const cpuMilliseconds = (time) => time.split(':').reduce((total, value) => total * 60 + Number(value), 0) * 1000

/** The macOS facts: one ps call per sample. */
async function psFacts(identity) {
  const { stdout } = await run('/bin/ps', [
    '-p',
    `${identity.host},${identity.webContent}`,
    '-o',
    'pid=,rss=,pcpu=,time=,lstart=,comm='
  ])
  return stdout
    .trim()
    .split('\n')
    .map((line) => {
      const [pid, kib, cpu, time, ...parts] = line.trim().split(/\s+/)
      const started = parts.slice(0, 5).join(' ')
      const command = parts.slice(5).join(' ')
      const role = Number(pid) === identity.host ? 'host' : 'webContent'
      if (role === 'webContent')
        assert.ok(command.includes('WebContent'), 'getter identifies a real WebContent process')
      return {
        pid: Number(pid),
        role,
        started,
        rssBytes: Number(kib) * 1024,
        psCpuPercent: Number(cpu),
        cpuMilliseconds: cpuMilliseconds(time)
      }
    })
}

const SAMPLE_LOOP = `[Console]::OutputEncoding = [Text.Encoding]::UTF8
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $rows = foreach ($id in ($line -split ',')) {
    $p = Get-Process -Id ([int]$id) -ErrorAction SilentlyContinue
    if ($p) { [pscustomobject]@{ pid = $p.Id; name = $p.ProcessName; rss = $p.WorkingSet64; cpu = $p.TotalProcessorTime.TotalMilliseconds; started = $p.StartTime.ToUniversalTime().ToString('o') } }
  }
  [Console]::Out.WriteLine((ConvertTo-Json -Compress -InputObject @($rows)))
  [Console]::Out.Flush()
}`

/** The Windows facts: a PowerShell session that answers one line of process ids per sample. */
function powershellFacts() {
  const child = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', encoded(SAMPLE_LOOP)], {
    stdio: ['pipe', 'pipe', 'ignore'],
    windowsHide: true
  })
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
  const facts = async (identity) => {
    child.stdin.write(`${identity.host},${identity.webContent}\n`)
    const { value, done } = await lines.next()
    if (done) throw new Error('The process facts session ended')
    return JSON.parse(value).map(({ pid, name, rss, cpu, started }) => {
      const role = pid === identity.host ? 'host' : 'webContent'
      if (role === 'webContent') assert.equal(name, 'msedgewebview2', 'the renderer is a WebView2 process')
      return { pid, role, started, rssBytes: rss, psCpuPercent: null, cpuMilliseconds: Math.round(cpu) }
    })
  }
  facts.close = () => {
    child.stdin.end()
  }
  return facts
}

/**
 * A reader of `{ pid, role, started, rssBytes, psCpuPercent, cpuMilliseconds }` for the host and
 * its renderer. Call `close` when sampling ends. Windows has no sampled CPU percentage like ps's,
 * so `psCpuPercent` is null there.
 */
export function processFacts() {
  if (windows) return powershellFacts()
  const facts = (identity) => psFacts(identity)
  facts.close = () => {}
  return facts
}
