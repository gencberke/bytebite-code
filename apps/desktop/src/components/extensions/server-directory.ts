// Public, operator-documented MCP endpoints. Browsing never contacts them.
// Adding one writes a disabled native entry. Authentication stays with the harness.
export type ServerListing = {
  name: string
  id: string
  description: string
  source: string
  kind: 'MCP server'
}
function server(id: string, name: string, description: string, source: string): ServerListing {
  return { id, name, description, source, kind: 'MCP server' }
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
  'https://developers.openai.com/mcp'
)

export const serverDirectory = [figma, linear, vercel, notion, cloudflare, openai]
export const serverCollections = [
  {
    name: 'Build and deploy',
    description: 'Work from a design through deployment.',
    items: [figma, vercel, cloudflare]
  },
  {
    name: 'Research and plan',
    description: 'Find documentation, organize notes and track work.',
    items: [notion, linear, openai]
  }
]
