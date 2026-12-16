import { runTool } from './toolchain.mjs'
const launcher = runTool('cargo', ['build', '-p', 'bytebite-code-runtime', '--bin', 'bytebite-code-launcher'], {
  stdio: 'inherit'
})
if (launcher.status !== 0) process.exit(launcher.status ?? 1)
const app = runTool('pnpm', ['--dir', 'apps/desktop', 'tauri', 'dev'], { stdio: 'inherit' })
process.exit(app.status ?? 1)
