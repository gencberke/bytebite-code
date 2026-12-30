// Use the same private home and clean Git configuration on both sides of a comparison.
import { execFileSync } from 'node:child_process'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'

export async function privateEnvironment(home, temporary, { remote = false } = {}) {
  const overrides = /^(?:GIT_|WEBVIEW2_|BYTEBITE_CODE_|CODEX_|OPENAI_|ANTHROPIC_|CLAUDE_|OPENCODE_|GEMINI_|GOOGLE_)/i
  const locations =
    /^(?:XDG_(?:CACHE|CONFIG|DATA|STATE)_HOME|HOME|USERPROFILE|CFFIXED_USER_HOME|APPDATA|LOCALAPPDATA|TEMP|TMP|TMPDIR)$/i
  const env = Object.fromEntries(
    Object.entries(process.env).filter(([key]) =>
      remote
        ? /^(?:PATH|SystemRoot|windir|ComSpec|PATHEXT|LANG|LC_ALL|TERM|CHROME_BIN)$/i.test(key)
        : !overrides.test(key) && !locations.test(key)
    )
  )
  const windows = process.platform === 'win32'
  const folders = windows
    ? { USERPROFILE: home, APPDATA: join(home, 'Roaming'), LOCALAPPDATA: join(home, 'Local') }
    : {
        ...(process.platform === 'darwin' ? { CFFIXED_USER_HOME: home } : {}),
        XDG_CONFIG_HOME: join(home, '.config'),
        XDG_DATA_HOME: join(home, '.local', 'share'),
        XDG_CACHE_HOME: join(home, '.cache'),
        XDG_STATE_HOME: join(home, '.local', 'state')
      }
  for (const path of Object.values(folders)) await mkdir(path, { recursive: true, mode: 0o700 })
  return {
    ...env,
    ...folders,
    HOME: home,
    TEMP: temporary,
    TMP: temporary,
    TMPDIR: temporary,
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CONFIG_GLOBAL: windows ? 'NUL' : '/dev/null'
  }
}

export async function initializeWorkspace(root, project, env, seed = () => {}) {
  const git = (...args) => execFileSync('git', args, { env, cwd: root, windowsHide: true })
  git('init', '-q', '-b', 'main', '--template=' + join(root, 'template'), project)
  await seed(git)
  git(
    '-C',
    project,
    '-c',
    'user.name=QA',
    '-c',
    'user.email=local@example.invalid',
    '-c',
    'commit.gpgsign=false',
    'commit',
    '-q',
    '--allow-empty',
    '-m',
    'initial'
  )
  return git
}
