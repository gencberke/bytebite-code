// Messages the Extensions page prepares for an agent. The user finishes and sends them.
export function findExtension(text: string) {
  const wanted = text.trim()
  return wanted ? 'Find and set up ' + wanted + '.' : 'Find and set up an extension that can '
}
export const changeSetup = 'Change my extensions: '
export function changeExtension(name: string) {
  return 'Change how ' + name + ' is set up: '
}
