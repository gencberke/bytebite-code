// Debian, Ubuntu and Arch builds use the production identity and a sibling process launcher.
// Installation and publication are separate operations.
import { execFileSync } from 'node:child_process'
import { constants } from 'node:fs'
import { access, copyFile, mkdir, mkdtemp, readFile, readdir, rename, rm, stat, writeFile } from 'node:fs/promises'
import { basename, join, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { prepareArch } from './arch-package.mjs'
import { fileSha256 } from './process-staging.mjs'
import { sourceChanged, sourceIdentity } from './source-identity.mjs'
import { stageUpdate, updateBuild } from './update-package.mjs'
import { runTool, toolEnvironment } from './toolchain.mjs'

const output = (name, ...args) => execFileSync(name, args, { encoding: 'utf8' }).trim()

// dpkg sorts a hyphenated beta *after* the final release. Keep the application
// version untouched and use Debian's pre-release ordering in control metadata.
export const debianVersion = (version) => version.replace('-', '~')

async function checkProductionBinaries(bin) {
  for (const name of ['bytebite-code', 'bytebite-code-launcher']) {
    const binary = await readFile(join(bin, name))
    if (binary.readUInt32BE() !== 0x7f454c46 || binary[4] !== 2 || binary[5] !== 1 || binary.readUInt16LE(18) !== 62)
      throw new Error(`Expected an x86_64 Linux executable: ${name}`)
    for (const marker of ['wdio-webdriver', 'bytebite-code-fake-provider', 'BYTEBITE_CODE_TEST_DRIVER'])
      if (binary.includes(marker)) throw new Error(`Test marker in the production host: ${marker}`)
  }
}

async function checkProductionPage() {
  const dist = 'apps/desktop/dist'
  for (const path of await readdir(dist, { recursive: true })) {
    if (
      /fixture/i.test(path) ||
      (path.endsWith('.js') && /__BYTEBITE_CODE_|defineFixture/.test(await readFile(join(dist, path), 'utf8')))
    )
      throw new Error(`Test code in production page: ${path}`)
  }
}

export function linuxOptions(args) {
  const { values } = parseArgs({
    args,
    options: {
      channel: { type: 'string' },
      format: { type: 'string', default: 'deb' },
      'from-deb': { type: 'string' },
      'prepare-only': { type: 'boolean' }
    }
  })
  const arch = values.format === 'arch'
  if (arch && values.channel !== undefined) throw new Error('Signed Linux updates require a Debian package.')
  if (!arch && values.format !== 'deb') throw new Error('Use --format deb or --format arch.')
  if (!arch && (values['from-deb'] !== undefined || values['prepare-only']))
    throw new Error('--from-deb and --prepare-only require --format arch.')
  if (values['from-deb'] === '') throw new Error('Specify the verified Debian package record.')
  return { arch, record: values['from-deb'], prepareOnly: values['prepare-only'] ?? false }
}

export async function packageForLinux(channel) {
  const { arch, record, prepareOnly } = linuxOptions(process.argv.slice(2))
  const triple = 'x86_64-unknown-linux-gnu'
  if (!record && /host: (\S+)/.exec(output('rustc', '-vV'))?.[1] !== triple)
    throw new Error('Build this package on Linux x86_64 with glibc.')
  const source = sourceIdentity()
  const env = toolEnvironment(
    {},
    Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.toUpperCase().includes('BYTEBITE_CODE')))
  )
  const run = (name, args) => {
    const result = runTool(name, args, { stdio: 'inherit', env })
    if (result.status !== 0) throw new Error(`${name} ${args.join(' ')} failed: ${result.error ?? result.status}`)
  }
  const root = 'apps/desktop/src-tauri'
  const { version } = JSON.parse(await readFile(join(root, 'tauri.conf.json'), 'utf8'))
  const configArgs = updateBuild(channel, env, { dirty: source.uncommittedFiles !== 0 }, version)
  const build = { source, triple, version, prepareOnly, env }
  if (record) {
    // Accept only a locally verified Debian build from this exact checkout.
    const deb = JSON.parse(await readFile(record, 'utf8'))
    if (deb.version !== version || deb.triple !== triple || sourceChanged(source, deb.source))
      throw new Error('Debian package provenance does not match this checkout.')
    if (!deb.file.endsWith('.deb') || (await fileSha256(deb.file)) !== deb.sha256)
      throw new Error('The verified Debian package changed.')
    const stage = await mkdtemp(resolve('target/.arch-'))
    try {
      run('dpkg-deb', ['--extract', deb.file, stage])
      await checkProductionBinaries(join(stage, 'usr/bin'))
      await prepareArch({ ...build, debian: { root: stage, sha256: deb.sha256 } })
    } finally {
      await rm(stage, { recursive: true, force: true })
    }
    return
  }
  const started = Date.now()
  run('cargo', ['build', '--locked', '--release', '-p', 'bytebite-code-runtime', '--bin', 'bytebite-code-launcher'])
  const launcher = 'bytebite-code-launcher'
  await mkdir(join(root, 'binaries'), { recursive: true })
  await copyFile(join('target/release', launcher), join(root, 'binaries', `${launcher}-${triple}`))
  run('pnpm', [
    '--dir',
    'apps/desktop',
    'tauri',
    'build',
    '--config',
    'src-tauri/tauri.package.conf.json',
    '--config',
    'src-tauri/tauri.package.linux.conf.json',
    ...configArgs,
    ...(arch ? ['--no-bundle'] : ['--bundles', 'deb']),
    '--',
    '--locked'
  ])
  await checkProductionPage()
  if (arch) {
    await checkProductionBinaries('target/release')
    await prepareArch(build)
    return
  }
  const bundle = resolve('target/release/bundle/deb')
  const fresh = []
  for (const name of await readdir(bundle)) {
    const file = join(bundle, name)
    if (name.endsWith('.deb') && (await stat(file)).mtimeMs >= started) fresh.push(file)
  }
  if (fresh.length !== 1) throw new Error('Expected one newly built Debian package.')
  const [file] = fresh
  const folder = resolve('artifacts/package', new Date().toISOString().replaceAll(':', '-'))
  await mkdir(folder, { recursive: true })
  const stage = await mkdtemp(join(bundle, '.inspect-'))
  try {
    const unpacked = join(stage, 'app')
    run('dpkg-deb', ['--raw-extract', file, unpacked])
    const control = join(unpacked, 'DEBIAN/control')
    const fields = await readFile(control, 'utf8')
    if (!fields.split('\n').includes(`Version: ${version}`)) throw new Error('Unexpected Debian package version.')
    if (!/^Package: byte-?bite-code$/m.test(fields)) throw new Error('Unexpected Debian package name.')
    // Tauri derives the package name from the display name and appends the
    // legacy WebKit and GTK dependencies. Keep one install identity across
    // upgrades, with the time64 GTK package first on current distributions.
    const { bundle: config } = JSON.parse(await readFile(join(root, 'tauri.package.linux.conf.json'), 'utf8'))
    const dependencies = config.linux.deb.depends
    const original = fields.match(/^Depends: (.+)$/m)?.[1].split(', ') ?? []
    const known = new Set(dependencies.flatMap((group) => [group, ...group.split(' | ')]))
    if (!original.length || original.some((dependency) => !known.has(dependency)))
      throw new Error('Review the dependencies added by the Linux bundler.')
    const updated = fields
      .replace(/^Package: .*$/m, 'Package: bytebite-code')
      .replace(/^Version: .*$/m, `Version: ${debianVersion(version)}`)
      .replace(/^Depends: .*$/m, `Depends: ${dependencies.join(', ')}`)
    await writeFile(control, updated)
    const normalized = join(stage, 'package.deb')
    run('dpkg-deb', ['--build', '--root-owner-group', unpacked, normalized])
    await rename(normalized, file)
    for (const [field, expected] of Object.entries({
      Package: 'bytebite-code',
      Version: debianVersion(version),
      Architecture: 'amd64'
    })) {
      if (output('dpkg-deb', '--field', file, field) !== expected) throw new Error(`Unexpected ${field}.`)
    }
    const bin = join(unpacked, 'usr/bin')
    const names = (await readdir(bin)).sort()
    if (names.join(',') !== `bytebite-code,${launcher}`) throw new Error(`Unexpected executables: ${names}`)
    for (const name of names) await access(join(bin, name), constants.X_OK)
    if ((await fileSha256(join(bin, launcher))) !== (await fileSha256(join('target/release', launcher))))
      throw new Error('The packaged launcher differs from the release build.')
    const files = await readdir(unpacked, { recursive: true })
    for (const name of ['LICENSE', 'THIRD_PARTY_NOTICES.md']) {
      const resource = files.find((path) => basename(path) === name)
      if (!resource || (await fileSha256(join(unpacked, resource))) !== (await fileSha256(name)))
        throw new Error(`Missing or mismatched ${name}.`)
    }
    const desktop = files.find((name) => name.endsWith('.desktop'))
    if (
      !desktop ||
      !/^Exec=(?:\/usr\/bin\/)?bytebite-code(?:\s|$)/m.test(await readFile(join(unpacked, desktop), 'utf8'))
    )
      throw new Error('The application menu cannot start ByteBite Code.')
    await checkProductionBinaries(bin)
    if (sourceChanged(source, sourceIdentity())) throw new Error('Source changed during packaging.')
    const sha256 = await fileSha256(file)
    await writeFile(join(bundle, 'SHA256SUMS'), `${sha256}  ${basename(file)}\n`)
    await writeFile(
      join(folder, 'package.json'),
      JSON.stringify({ source, triple, version, file, sha256, files }, null, 2)
    )
    if (channel) {
      // The Arch updater receives exactly the same checked host and launcher.
      // Build both packages before signing either of them.
      const archFile = await prepareArch({ ...build, debian: { root: unpacked, sha256 } })
      env.TAURI_SIGNING_PRIVATE_KEY_PATH = env.TAURI_SIGNING_PRIVATE_KEY
      delete env.TAURI_SIGNING_PRIVATE_KEY
      for (const [format, installer] of [
        ['deb', file],
        ['arch', archFile]
      ]) {
        run('pnpm', ['--dir', 'apps/desktop', 'tauri', 'signer', 'sign', '--app-version', version, installer])
        stageUpdate({ source, triple, version, installer, format }, channel, started)
      }
    }
    console.log(`Verified ${file}\nSHA-256 ${sha256}`)
  } finally {
    await rm(stage, { recursive: true, force: true })
  }
}
