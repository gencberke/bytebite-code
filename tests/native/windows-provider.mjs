import { statSync } from 'node:fs'
import { delimiter, isAbsolute, join } from 'node:path'

// Live recorders require a native executable. Never invoke npm's cmd shim.
export function windowsProvider(name) {
  const override = process.env['BYTEBITE_CODE_INSTALLED_' + name.toUpperCase()]
  const npm = { claude: '@anthropic-ai/claude-code', opencode: '@opencode/cli' }[name]
  const folders = (process.env.PATH ?? '').split(delimiter).filter(isAbsolute)
  if (process.env.LOCALAPPDATA) folders.push(join(process.env.LOCALAPPDATA, name, 'bin'))
  if (process.env.APPDATA) folders.push(join(process.env.APPDATA, 'npm'))
  const candidates = override
    ? [override]
    : folders.flatMap((folder) => [
        join(folder, name + '.exe'),
        ...(npm ? [join(folder, 'node_modules', npm, 'bin', name + '.exe')] : [])
      ])
  const executable = candidates.find(
    (path) => isAbsolute(path) && /\.exe$/i.test(path) && statSync(path, { throwIfNoEntry: false })?.isFile()
  )
  if (!executable) throw new Error('Cannot find installed ' + name + '.exe')
  return executable
}
