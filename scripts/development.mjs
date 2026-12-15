import { spawnSync } from 'node:child_process'
import { homedir } from 'node:os'
const env = { ...process.env, PATH: `${homedir()}/.cargo/bin:${process.env.PATH}` }
const launcher = spawnSync('cargo', ['build', '-p', 'bytebite-code-runtime', '--bin', 'bytebite-code-launcher'], {
  stdio: 'inherit',
  env
})
if (launcher.status !== 0) process.exit(launcher.status ?? 1)
const app = spawnSync('pnpm', ['--dir', 'apps/desktop', 'tauri', 'dev'], { stdio: 'inherit', env })
process.exit(app.status ?? 1)
