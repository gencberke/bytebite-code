// GEN-386 design exploration. Values illustrate capabilities, not live provider compatibility.
import { projects, providers } from '@/components/session-list/session-list-samples'

export const folders = Object.values(projects).map((project) => project.name)
export const profiles = [providers.codex, providers.claude, providers.antigravity, providers.opencode]
export type Profile = (typeof profiles)[number]['mark']
export type Rule = 'On' | 'Off' | 'Default'
export type Access = Partial<Record<Profile, Rule>>
export type ExtensionSample = {
  name: string
  kind: 'Plugin' | 'MCP server' | 'Skill'
  source: string
  description: string
  version: string
  update?: { next: string; change: string; effect: string; profile: Profile }
  defaults: Access
  ledger?: Access
  contents?: string
  bundled?: string[]
  projectOnly?: boolean
}

export const reviewSkill: ExtensionSample = {
  name: 'code-review · User',
  kind: 'Skill',
  source: 'Northstar / agent-skills',
  description: 'Review a pull request for regressions, missing tests and changes to public APIs.',
  version: '1.4.0',
  update: {
    next: '1.5.0',
    change: 'Adds checks for breaking changes to API responses.',
    effect:
      'Replaces the Codex user copy for bytebite-code and ledger-api. Project copies stay unchanged. No new scripts or permissions.',
    profile: 'codex'
  },
  defaults: { codex: 'On', claude: 'Off', antigravity: 'Off', opencode: 'Off' },
  ledger: { claude: 'On', opencode: 'Off' }
}

export const projectReview: ExtensionSample = {
  name: 'code-review · Project',
  kind: 'Skill',
  source: 'ledger-api',
  version: 'Local',
  projectOnly: true,
  description: 'Check the payment API and retry behavior in ledger-api.',
  defaults: { codex: 'On' }
}

export const releases: ExtensionSample = {
  name: 'Release tools',
  kind: 'Plugin',
  source: 'Northstar',
  description: 'Prepare release notes and check a build before publishing.',
  version: '2.3.1',
  update: {
    next: '2.4.0',
    change: 'Adds a hook that runs a local command when a session starts.',
    effect:
      'Updates the Claude Code installation shared by bytebite-code and ledger-api. Open sessions keep their current version until reloaded.',
    profile: 'claude'
  },
  defaults: { claude: 'On' },
  contents: '2 Skills · 1 MCP server',
  bundled: ['release-notes', 'build-check', 'Build history']
}

export const inventory: ExtensionSample[] = [
  {
    name: 'Figma',
    kind: 'Plugin',
    version: '1.2.0',
    source: 'Design team',
    description: 'Use design context and component references from Figma.',
    defaults: { codex: 'Off', claude: 'On', antigravity: 'Off' },
    ledger: { codex: 'On' },
    contents: '3 Skills · 1 MCP server',
    bundled: ['design-context', 'match-components', 'export-assets', 'Figma Desktop']
  },
  releases,
  {
    name: 'Linear',
    kind: 'MCP server',
    version: 'Remote',
    source: 'mcp.linear.app',
    description: 'Search, create and update issues in your Linear workspace.',
    defaults: { codex: 'On', claude: 'On', antigravity: 'Off', opencode: 'Off' },
    ledger: { codex: 'On', antigravity: 'On' }
  },
  {
    name: 'PostgreSQL',
    kind: 'MCP server',
    version: '0.8.2',
    source: 'Database team',
    description: 'Inspect the schema and query a read-only development database.',
    defaults: { codex: 'Off', claude: 'Off', antigravity: 'Off', opencode: 'Off' },
    ledger: { codex: 'On', opencode: 'On' },
    update: {
      next: '0.8.3',
      change: 'Fixes schema discovery for quoted table names.',
      effect:
        'Replaces the local server package for Codex in ledger-api. Reconnect to use it. Other installations stay unchanged.',
      profile: 'codex'
    }
  },
  {
    name: 'Playwright',
    kind: 'MCP server',
    version: '1.7.0',
    source: 'Browser tools',
    description: 'Inspect a web page and run browser interactions.',
    defaults: { codex: 'Off', claude: 'Off', antigravity: 'Off', opencode: 'Off' },
    ledger: { claude: 'On', opencode: 'On' }
  },
  reviewSkill,
  projectReview,
  {
    name: 'frontend-design',
    kind: 'Skill',
    version: 'Local',
    source: 'Design tools',
    description: 'Create interfaces with a consistent visual language.',
    defaults: { claude: 'On' },
    ledger: { claude: 'Off' }
  },
  {
    name: 'schema-check',
    kind: 'Skill',
    version: 'Local',
    source: 'ledger-api',
    projectOnly: true,
    description: 'Check migrations against the schema in this repository.',
    defaults: { codex: 'On', claude: 'On', opencode: 'On' }
  }
]

export const types = ['Plugin', 'MCP server', 'Skill'] as const

// Fixed offerings for the design, never fetched or run. Availability belongs to a specific profile.
const allOff: Access = { codex: 'Off', claude: 'Off', antigravity: 'Off', opencode: 'Off' }
function listing(
  name: string,
  kind: ExtensionSample['kind'],
  description: string,
  source: string,
  bundled?: string[]
): ExtensionSample {
  return {
    name,
    kind,
    description,
    source,
    version: kind === 'MCP server' ? 'Remote' : '1.0.0',
    defaults: allOff,
    bundled
  }
}
export const developerTools = [
  listing('GitHub', 'Plugin', 'Review pull requests and follow CI runs.', 'GitHub', [
    'pull-request-review',
    'check-runs',
    'GitHub MCP'
  ]),
  listing('Cloudflare', 'MCP server', 'Inspect Workers, builds and deployments.', 'Cloudflare'),
  listing('Docker', 'Plugin', 'Explore containers, images and logs.', 'Docker', ['container-logs', 'inspect-image']),
  listing('Vercel', 'Plugin', 'Preview deployments and check build logs.', 'Vercel', ['preview-deploy', 'read-logs']),
  listing('Sentry', 'MCP server', 'Trace errors back to the code that caused them.', 'Sentry'),
  listing('Railway', 'MCP server', 'Check service health and deployment history.', 'Railway')
]
export const knowledgeTools = [
  listing('Notion', 'Plugin', 'Find specs and turn notes into tasks.', 'Notion', ['search-pages', 'find-tasks']),
  listing('Obsidian', 'Skill', 'Work with notes in a local vault.', 'Community'),
  listing('Firecrawl', 'MCP server', 'Turn web pages into clean Markdown.', 'Firecrawl'),
  listing('Brave Search', 'MCP server', 'Search the web for current sources.', 'Brave'),
  listing('n8n', 'MCP server', 'Find workflows and inspect executions.', 'n8n'),
  listing('documentation-writer', 'Skill', 'Draft guides from working examples.', 'Northstar')
]
export const codingSkills = [
  listing('api-design', 'Skill', 'Plan endpoints and consistent error responses.', 'Northstar'),
  listing('test-planner', 'Skill', 'Find missing coverage before merging.', 'Northstar'),
  listing('accessibility-review', 'Skill', 'Check keyboard paths and focus order.', 'Design team'),
  listing('release-notes', 'Skill', 'Summarize merged changes for users.', 'Community')
]
export const directory = [
  { title: 'Developer tools', items: developerTools },
  { title: 'Research and knowledge', items: knowledgeTools },
  { title: 'Skills for your codebase', items: codingSkills }
]
export const collections = [
  {
    name: 'Build and deploy',
    description: 'From pull request to production',
    items: [developerTools[0]!, developerTools[2]!, developerTools[3]!, developerTools[4]!]
  },
  {
    name: 'Research the web',
    description: 'Find, read and organize sources',
    items: [knowledgeTools[3]!, knowledgeTools[2]!, knowledgeTools[0]!, knowledgeTools[1]!]
  }
]
export type Collection = (typeof collections)[number]
