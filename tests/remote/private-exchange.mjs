// The native and browser drivers exchange short-lived credentials only inside
// the isolated loopback run. Reject links, broad permissions and stale files.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { constants, mkdtempSync, realpathSync } from 'node:fs'
import { lstat, open, realpath } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const windows = process.platform === 'win32'

function windowsAccess(path, create = false) {
  const script = `
$ErrorActionPreference='Stop'
$me=[Security.Principal.WindowsIdentity]::GetCurrent().User
$path=$env:BYTEBITE_PRIVATE_PATH
if ($env:BYTEBITE_PRIVATE_CREATE -eq '1') {
  $access=New-Object Security.AccessControl.DirectorySecurity
  $access.SetAccessRuleProtection($true,$false)
  $access.SetOwner($me)
  $access.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($me,'FullControl','ContainerInherit,ObjectInherit','None','Allow'))
  if ([IO.Directory]::Exists($path)) {exit 1}
  [void][IO.Directory]::CreateDirectory($path,$access)
}
$item=Get-Item -LiteralPath $path -Force
if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {exit 1}
$acl=$item.GetAccessControl()
if ($acl.GetOwner([Security.Principal.SecurityIdentifier]) -ne $me) {exit 1}
$rules=$acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])
if (!$rules.Count) {exit 1}
foreach($rule in $rules) {
  if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -ne $me) {exit 1}
}
`
  execFileSync(
    join(process.env.SystemRoot, 'System32/WindowsPowerShell/v1.0/powershell.exe'),
    ['-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64')],
    {
      env: { ...process.env, BYTEBITE_PRIVATE_PATH: path, BYTEBITE_PRIVATE_CREATE: create ? '1' : '0' },
      stdio: 'ignore',
      windowsHide: true,
      timeout: 10000
    }
  )
}

export function createPrivateRoot() {
  // Resolve Windows short names and drive casing with the same native API
  // used by fs.promises.realpath when validating the new entries.
  const prefix = join(realpathSync.native(tmpdir()), 'bb-remote-')
  if (!windows) return mkdtempSync(prefix)
  const root = prefix + randomUUID()
  windowsAccess(root, true)
  return realpathSync.native(root)
}

export async function privateDirectory(dir) {
  const stat = await lstat(dir)
  assert.ok(stat.isDirectory() && (await realpath(dir)) === resolve(dir), 'Expected an owned private directory')
  if (windows) windowsAccess(dir)
  else assert.ok(stat.uid === process.getuid() && (stat.mode & 0o777) === 0o700)
}

export async function privateFile(path) {
  const file = await open(
    path,
    windows ? constants.O_RDONLY : constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK
  )
  try {
    const stat = await file.stat({ bigint: true })
    assert.ok(stat.isFile() && stat.nlink === 1n && stat.size <= 65536n)
    if (windows) {
      const entry = await lstat(path, { bigint: true })
      assert.ok(
        entry.isFile() && entry.ino === stat.ino && entry.dev === stat.dev && (await realpath(path)) === resolve(path)
      )
      windowsAccess(path)
    } else assert.ok(stat.uid === BigInt(process.getuid()) && (stat.mode & 0o777n) === 0o600n)
    return JSON.parse(await file.readFile('utf8'))
  } finally {
    await file.close()
  }
}
