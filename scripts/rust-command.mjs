import { runTool } from './toolchain.mjs'
const result = runTool('cargo', process.argv.slice(2), { stdio: 'inherit' })
if (result.error) console.error(`cargo could not start: ${result.error.message}`)
process.exit(result.status ?? 1)
