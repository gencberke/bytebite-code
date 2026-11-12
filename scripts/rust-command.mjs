import { spawnSync } from 'node:child_process'
import { homedir } from 'node:os'
const env = { ...process.env, PATH: `${homedir()}/.cargo/bin:${process.env.PATH}` }
const result = spawnSync('cargo', process.argv.slice(2), { stdio: 'inherit', env })
process.exit(result.status ?? 1)
