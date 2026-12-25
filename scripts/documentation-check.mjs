import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import path from 'node:path'

const args = process.argv.slice(2)
if (args.length && (args.length !== 2 || args[0] !== '--root')) {
  console.error('Usage: node scripts/documentation-check.mjs [--root <directory>]')
  process.exit(1)
}
const root = path.resolve(args[1] ?? '.')
const frozen = new Set(
  ['STYLEGUIDE.orca.md', 'color.md', 'components.md', 'native-chat.md', 'ux-rules.md', 'ux-review-rubric.md'].map(
    (name) => `docs/design/orca-reference/${name}`
  )
)
const errors = []
const artifacts = []
const graph = new Map()
const contents = new Map()
const relative = (file) => path.relative(root, file).split(path.sep).join('/')
const issue = (file, line, message) => errors.push(`${relative(file)}:${line}: ${message}`)

function walk(dir) {
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name)
    // A session's worktree under .claude/worktrees is another checkout, not this repo's documents.
    if (entry.isDirectory()) return entry.name === 'worktrees' || entry.name === 'node_modules' ? [] : walk(file)
    return entry.isFile() && entry.name.endsWith('.md') ? [file] : []
  })
}

function owned(file) {
  const name = relative(file)
  return !frozen.has(name) && (!name.startsWith('docs/archive/') || name === 'docs/archive/README.md')
}

const docs = walk(path.join(root, 'docs')).filter(owned)
const sources = [...docs, ...walk(path.join(root, '.claude')).filter(owned)]
for (const name of [
  'AGENTS.md',
  'CLAUDE.md',
  'README.md',
  'CONTRIBUTING.md',
  'SECURITY.md',
  '.github/pull_request_template.md',
  '.github/ISSUE_TEMPLATE/bug.yml',
  '.github/ISSUE_TEMPLATE/feature.yml',
  '.github/ISSUE_TEMPLATE/feedback.yml'
]) {
  const file = path.join(root, name)
  if (existsSync(file)) sources.push(file)
  else issue(file, 1, 'required navigation file is missing')
}
const archiveIndex = path.join(root, 'docs/archive/README.md')
if (!existsSync(archiveIndex)) issue(archiveIndex, 1, 'archive index is missing')
const claude = path.join(root, 'CLAUDE.md')
if (existsSync(claude) && readFileSync(claude, 'utf8').trim() !== '@AGENTS.md') {
  issue(claude, 1, 'expected only the @AGENTS.md import')
}

// Exclude fenced blocks from both links and headings; retain line numbers for diagnostics.
function linesOf(file) {
  if (contents.has(file)) return contents.get(file)
  let fence = null
  const lines = readFileSync(file, 'utf8')
    .split(/\r?\n/)
    .map((line) => {
      const marker = line.match(/^\s{0,3}(`{3,}|~{3,})/)
      if (marker) {
        if (!fence) fence = marker[1]
        else if (marker[1][0] === fence[0] && marker[1].length >= fence.length) fence = null
        return ''
      }
      return fence ? '' : line
    })
  contents.set(file, lines)
  return lines
}

function slug(text) {
  return text
    .replace(/<[^>]*>/g, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[`*_~]/g, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, '')
    .trim()
    .replace(/\s/g, '-')
}

function headings(file) {
  const seen = new Map()
  const ids = new Set()
  const lines = linesOf(file)
  for (let i = 0; i < lines.length; i++) {
    const match = lines[i].match(/^\s{0,3}#{1,6}\s+(.+?)\s*#*\s*$/)
    const setext = i + 1 < lines.length && /^\s{0,3}(?:=+|-+)\s*$/.test(lines[i + 1])
    if (!match && !(setext && lines[i].trim())) continue
    const base = slug(match ? match[1] : lines[i])
    const count = seen.get(base) ?? 0
    seen.set(base, count + 1)
    ids.add(count ? `${base}-${count}` : base)
  }
  return ids
}

const specIndex = path.join(root, 'docs/specs/README.md')
const indexedSpecs = new Map()
let inIndex = false
if (existsSync(specIndex)) {
  linesOf(specIndex).forEach((line, i) => {
    if (line.startsWith('## ')) inIndex = line === '## Index'
    if (!inIndex || !line.startsWith('- ')) return
    const entry = line.match(/^- \[[^\]]+\]\(([^/()#]+\.md)\)$/)
    if (!entry) return issue(specIndex, i + 1, 'expected a single spec link without status or delivery notes')
    const name = entry[1]
    indexedSpecs.set(name, (indexedSpecs.get(name) ?? 0) + 1)
  })
}

function checkSpec(file, lines) {
  if (indexedSpecs.get(path.basename(file)) !== 1) issue(file, 1, 'list the spec exactly once under ## Index')
  const status = lines.filter((line) => /^Status:/i.test(line))
  if (status.length !== 1 || !/^Status: (draft|agreed)$/.test(status[0]) || lines.indexOf(status[0]) >= 10)
    issue(file, 1, 'expected one decision near the top: Status: draft or Status: agreed')

  for (const [label, heading] of [
    ['Purpose', /^## Purpose( and boundary)?$/],
    ['Acceptance', /^## (Acceptance( scenarios)?|Verification)$/]
  ]) {
    const start = lines.findIndex((line) => heading.test(line))
    if (start < 0) {
      issue(file, 1, `missing ${label} section`)
      continue
    }
    let end = start + 1
    while (end < lines.length && !/^#{1,2} /.test(lines[end])) end++
    if (!lines.slice(start + 1, end).some((line) => line.trim() && !line.startsWith('#')))
      issue(file, start + 1, `empty ${label} section`)
  }
}

for (const file of sources) {
  const name = relative(file)
  const lines = linesOf(file)
  if (name.startsWith('docs/specs/') && file !== specIndex) checkSpec(file, lines)
  if (name.startsWith('docs/plans/') && path.basename(file) !== 'README.md') {
    if (!lines.slice(0, 10).some((line) => /^Status:\s*(draft|queued|active|blocked)\b/i.test(line)))
      issue(file, 1, 'expected a plan Status near the top')
  }
  const edges = new Set()
  graph.set(file, edges)
  // Inline links and reference definitions. Reference uses navigate through their definitions.
  lines.forEach((line, index) => {
    const links = [...line.matchAll(/!?\[[^\]]*\]\(\s*(?:<([^>]+)>|([^\s)]+))(?:\s+["'][^"']*["'])?\s*\)/g)]
    if (name === 'README.md' || name === 'CONTRIBUTING.md') {
      for (const link of line.matchAll(/<(?:a|img|source)\b[^>]*?\b(?:href|src|srcset)="([^"]+)"/gi)) links.push(link)
    }
    const definition = line.match(/^\s{0,3}\[[^\]]+\]:\s*(?:<([^>]+)>|(\S+))/)
    if (definition) links.push(definition)
    for (const link of links) {
      // GitHub forms must link to public files using their repository URLs.
      const target = link[1] ?? link[2]
      const publicRoot = 'https://github.com/gencberke/bytebite-code/blob/main/'
      const local =
        name.startsWith('.github/') && target.startsWith(publicRoot)
          ? path.relative(path.dirname(file), root) + '/' + target.slice(publicRoot.length)
          : target
      if (/^(?:[a-z][a-z\d+.-]*:|\/\/)/i.test(local)) continue
      const [rawPath, rawAnchor] = local.split('#', 2)
      let pathname
      let anchor
      try {
        pathname = decodeURIComponent(rawPath.split('?')[0])
        anchor = rawAnchor === undefined ? undefined : decodeURIComponent(rawAnchor)
      } catch {
        issue(file, index + 1, `invalid URL encoding: ${target}`)
        continue
      }
      let destination = pathname ? path.resolve(path.dirname(file), pathname) : file
      if (existsSync(destination) && statSync(destination).isDirectory()) {
        if (!anchor && (name === 'README.md' || name === 'CONTRIBUTING.md')) continue
        destination = path.join(destination, 'README.md')
      }
      if (!existsSync(destination)) {
        const message = `${name}:${index + 1}: missing target ${target}`
        if (relative(destination).startsWith('artifacts/')) artifacts.push(message)
        else errors.push(message)
        continue
      }
      if (destination.endsWith('.md')) {
        edges.add(destination)
        if (anchor && !headings(destination).has(anchor)) issue(file, index + 1, `missing heading anchor ${target}`)
      }
    }
  })
}

const start = path.join(root, 'AGENTS.md')
const reached = new Set()
const queue = [start]
while (queue.length) {
  const file = queue.pop()
  if (reached.has(file)) continue
  reached.add(file)
  for (const next of graph.get(file) ?? []) queue.push(next)
}
for (const file of docs) if (!reached.has(file)) issue(file, 1, 'active document is unreachable from AGENTS.md')

// Every agent reads these on most tasks, and they grew by accretion: each
// has a word budget, so a new rule has to replace or shorten an old one.
const wordBudgets = {
  'AGENTS.md': 1100,
  'docs/working-agreement.md': 2150,
  'docs/workflows/tracking.md': 1350,
  'docs/testing.md': 2950
}
for (const [name, budget] of Object.entries(wordBudgets)) {
  const file = path.join(root, name)
  if (!existsSync(file)) continue
  const words = readFileSync(file, 'utf8').split(/\s+/).filter(Boolean).length
  if (words > budget)
    issue(file, 1, `${words} words exceeds its budget of ${budget}: shorten or remove a rule before adding one`)
}
for (const message of artifacts) console.log(`Info: ${message}`)
for (const message of errors) console.error(message)
if (errors.length) {
  console.error(`Documentation check failed: ${errors.length} error(s).`)
  process.exitCode = 1
} else {
  console.log(`Documentation check passed: ${docs.length} owned documents reachable.`)
}
