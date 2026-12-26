import { pathToFileURL } from 'node:url'

// Leave one of the five macOS runners for packaging. Windows has room to
// isolate component tests too, so a UI retry doesn't rebuild the host.
export function releaseChecks(focused) {
  const include = []
  for (const [runner, count] of [
    ['macos-15', 3],
    ['windows-2025', 5]
  ]) {
    if (focused) {
      include.push({ runner, group: 'focused' })
      continue
    }
    for (let index = 1; index <= count; index++) include.push({ runner, group: 'engine', shard: `${index}/${count}` })
    if (runner === 'windows-2025') include.push({ runner, group: 'components' })
    include.push({ runner, group: runner === 'windows-2025' ? 'quality' : 'combined' })
  }
  return { include }
}

export function releaseSelection(names, group) {
  if (!['components', 'quality', 'combined'].includes(group)) throw new Error('Unknown release check group')
  const run = names.filter((name) => {
    if (name === 'engine-integration') return false
    if (group === 'combined') return true
    return (name === 'ui-component-tests') === (group === 'components')
  })
  const skipped = names.filter((name) => !run.includes(name)).map((name) => ({ name, reason: 'separate release job' }))
  return { run, skipped }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href)
  console.log('matrix=' + JSON.stringify(releaseChecks(process.env.FOCUSED === 'true')))
