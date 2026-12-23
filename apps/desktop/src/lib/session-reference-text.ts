// A reserved trailing paragraph survives the existing draft, queue, receipt and history paths.
// Titles are local display data. Only an opaque id and the existing tool name travel to the agent.
const reference = /^\[\[read_session session_id="([a-zA-Z0-9_.:-]{1,128})"\]\]$/

export function splitSessionReferences(message: string) {
  const ids: string[] = []
  let end = message.length
  while (end && message.endsWith(']]', end)) {
    const separator = message.lastIndexOf('\n\n', end - 1)
    const match = reference.exec(message.slice(separator < 0 ? 0 : separator + 2, end))
    if (!match) break
    ids.push(match[1]!)
    end = Math.max(0, separator)
  }
  return { text: message.slice(0, end), ids: ids.reverse() }
}

export function withSessionReferences(text: string, ids: string[]) {
  return [text, ...ids.map((id) => `[[read_session session_id="${id}"]]`)].filter(Boolean).join('\n\n')
}
