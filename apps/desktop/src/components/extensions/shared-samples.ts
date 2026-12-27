// GEN-386 proposal: one product, set up across harnesses. Fixed examples, never fetched or run.
import { profiles, type Profile } from './extension-samples'
import type { ExtensionKind } from './extension-library'

export type Route = 'MCP server' | 'Plugin' | 'Skill files'
export type Status = 'off' | 'adding' | 'signIn' | 'waiting' | 'ready' | 'failed'
export type Product = {
  id: string
  name: string
  kind: ExtensionKind
  publisher: string
  verified: boolean
  source: string
  description: string
  signIn?: boolean
  routes: Partial<Record<Profile, Route>>
}
export type Install = {
  access: Partial<Record<Profile, Status>>
  /** Set when the product was added to one project only. */
  project?: string
  /** Harnesses on in a project that differs from the defaults. */
  exceptions: Record<string, Profile[]>
  automatic: boolean
  addedBy?: { agent: string; session: string }
}

/** What the sample agent proposes when asked about something already installed. */
export type ProposedChange = { product: Product; kind: 'retry' | 'project' }

export const marks = profiles.map((p) => p.mark)
const everywhere = (route: Route) => Object.fromEntries(marks.map((mark) => [mark, route])) as Record<Profile, Route>
function server(id: string, name: string, source: string, description: string, publisher = name): Product {
  return {
    id,
    name,
    publisher,
    source,
    description,
    kind: 'MCP server',
    verified: true,
    signIn: true,
    routes: everywhere('MCP server')
  }
}

export const elevenLabs = server(
  'elevenlabs',
  'ElevenLabs',
  'api.elevenlabs.io',
  'Create speech, music and sound effects.'
)
export const linear = server('linear', 'Linear', 'mcp.linear.app', 'Find and manage issues and projects.')
const sentry = server('sentry', 'Sentry', 'mcp.sentry.dev', 'Trace errors back to the code that caused them.')
const notion = server('notion', 'Notion', 'mcp.notion.com', 'Search pages and update workspace docs.')
const figma = server('figma', 'Figma', 'mcp.figma.com', 'Bring design context into a session.')
export const hyperFrames: Product = {
  id: 'hyperframes',
  name: 'HyperFrames',
  kind: 'Plugin',
  publisher: 'HeyGen',
  verified: true,
  source: 'github.com/heygen-com/hyperframes',
  description: 'Edit footage and render videos from HTML.',
  routes: { ...everywhere('Skill files'), claude: 'Plugin' }
}
export const codeReview: Product = {
  id: 'code-review',
  name: 'code-review',
  kind: 'Skill',
  publisher: 'Northstar',
  verified: false,
  source: 'github.com/northstar/agent-skills',
  description: 'Review a pull request for regressions and missing tests.',
  routes: everywhere('Skill files')
}
// Stands in for the system folder picker.
export const localSkill: Product = {
  ...codeReview,
  id: 'voice-notes',
  name: 'voice-notes',
  publisher: 'This computer',
  source: '~/skills/voice-notes',
  description: 'Turn a recording into short meeting notes.'
}
export const catalog = [figma, linear, sentry, notion, elevenLabs, hyperFrames, codeReview]
export const productCollections = [
  { name: 'Build and ship', description: 'Work from a design through production.', items: [figma, linear, sentry] },
  { name: 'Audio and video', description: 'Create voiceovers, music and video.', items: [elevenLabs, hyperFrames] }
]
// What an explicit registry search adds below the reviewed listings.
export const registryResults: Product[] = [
  {
    ...server(
      'voice-kit',
      'Voice kit',
      'voice.example.com',
      'Text to speech with your own ElevenLabs key.',
      'example.com'
    ),
    verified: false
  }
]

export const initialInstalls: Record<string, Install> = {
  linear: {
    access: { codex: 'ready', claude: 'ready', antigravity: 'signIn', opencode: 'off' },
    exceptions: {},
    automatic: true
  },
  'code-review': {
    access: { codex: 'ready', claude: 'ready', antigravity: 'off', opencode: 'off' },
    exceptions: { 'ledger-api': ['codex', 'claude', 'opencode'] },
    automatic: true
  }
}
const files: Record<Profile, { user: Record<'MCP server' | 'Skill files', string>; project: string; skills: string }> =
  {
    codex: {
      user: { 'MCP server': '~/.codex/config.toml', 'Skill files': '~/.codex/skills' },
      project: '.codex/config.toml',
      skills: '.agents/skills'
    },
    claude: {
      user: { 'MCP server': '~/.claude.json', 'Skill files': '~/.claude/skills' },
      project: '.mcp.json',
      skills: '.claude/skills'
    },
    antigravity: {
      user: { 'MCP server': '~/.gemini/config/mcp_config.json', 'Skill files': '~/.gemini/config/skills' },
      project: '.agents/mcp_config.json',
      skills: '.agents/skills'
    },
    opencode: {
      user: { 'MCP server': '~/.config/opencode/opencode.json', 'Skill files': '~/.config/opencode/skills' },
      project: 'opencode.json',
      skills: '.opencode/skills'
    }
  }
export function destination(product: Product, mark: Profile, project?: string) {
  const route = product.routes[mark]
  if (route === 'Plugin') return 'Installed by the Claude Code plugin manager'
  if (!route) return ''
  if (!project) return files[mark].user[route]
  return project + '/' + (route === 'MCP server' ? files[mark].project : files[mark].skills)
}
export const profileName = (mark: Profile) => profiles.find((p) => p.mark === mark)!.name
export function list(names: string[]) {
  return names.length < 2 ? (names[0] ?? '') : names.slice(0, -1).join(', ') + ' and ' + names.at(-1)
}
