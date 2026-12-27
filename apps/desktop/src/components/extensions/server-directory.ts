// Public, operator-documented MCP endpoints. Browsing never contacts them.
// Each harness runs its own sign-in and keeps the credentials.
export type ServerListing = {
  name: string
  id: string
  description: string
  source: string
  kind: 'MCP server'
  signIn: boolean
  /** The operator's GitHub repository of Skills. */
  skills?: string
}
function server(id: string, name: string, description: string, source: string, signIn = true): ServerListing {
  return { id, name, description, source, kind: 'MCP server', signIn }
}

const vercel = server('vercel', 'Vercel', 'Search projects, deployments and build logs.', 'https://mcp.vercel.com')
const cloudflare = server(
  'cloudflare',
  'Cloudflare',
  'Manage Cloudflare resources through its API.',
  'https://mcp.cloudflare.com/mcp'
)
const figma = server('figma', 'Figma', 'Bring design context into a session.', 'https://mcp.figma.com/mcp')
const linear = server('linear', 'Linear', 'Find and manage issues and projects.', 'https://mcp.linear.app/mcp')
const notion = server('notion', 'Notion', 'Search pages and update workspace docs.', 'https://mcp.notion.com/mcp')
const openai = server(
  'openai-docs',
  'OpenAI Docs',
  'Look up developer guides and API references.',
  'https://developers.openai.com/mcp',
  false
)
const sentry = server(
  'sentry',
  'Sentry',
  'Trace errors back to the code that caused them.',
  'https://mcp.sentry.dev/mcp'
)
const elevenLabs = server(
  'elevenlabs',
  'ElevenLabs',
  'Create speech, music and sound effects.',
  'https://api.elevenlabs.io/v1/mcp'
)
const hyperFrames: ServerListing = {
  ...server(
    'hyperframes',
    'HyperFrames',
    'Edit footage and render videos from HTML.',
    'https://mcp.heygen.com/mcp/hyperframes/'
  ),
  skills: 'heygen-com/hyperframes'
}

export const serverDirectory = [figma, linear, vercel, notion, cloudflare, openai, sentry, elevenLabs, hyperFrames]
export const serverCollections = [
  {
    name: 'Build and deploy',
    description: 'Work from a design through deployment.',
    items: [figma, vercel, cloudflare, sentry]
  },
  {
    name: 'Audio and video',
    description: 'Create voiceovers, music and video.',
    items: [elevenLabs, hyperFrames]
  }
]
