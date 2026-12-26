import { Checkbox } from '@/components/ui/checkbox'
import type { RemoteScope } from '../contracts'

const labels: Record<RemoteScope, string> = {
  read: 'Read projects, sessions, messages and changes',
  operate: 'Start sessions, send messages and stop turns',
  respond: 'Answer questions and allow or deny requests',
  fileRead: 'Browse and download workspace files',
  fileWrite: 'Upload and replace workspace files',
  terminal: 'Run an interactive shell',
  import: 'Review and import provider sessions in existing projects'
}

export function ScopeList({ scopes }: { scopes: readonly RemoteScope[] }) {
  return (
    <ul className="bbp-rights">
      {scopes.map((scope) => (
        <li key={scope}>{labels[scope]}</li>
      ))}
    </ul>
  )
}

export function Permissions({
  scopes,
  setScopes
}: {
  scopes: RemoteScope[]
  setScopes: (scopes: RemoteScope[]) => void
}) {
  function option(scope: RemoteScope) {
    return (
      <label key={scope} className="bbp-option">
        <Checkbox
          checked={scopes.includes(scope)}
          disabled={scope === 'read' || (scope === 'import' && !scopes.includes('operate'))}
          onCheckedChange={(checked) =>
            setScopes(
              checked
                ? [...scopes, scope]
                : scopes.filter((s) => s !== scope && !(scope === 'operate' && s === 'import'))
            )
          }
        />
        <span>
          {labels[scope]}
          {scope === 'read' && <span className="bb-muted"> · Required</span>}
        </span>
      </label>
    )
  }
  const extra = scopes.filter((s) => s === 'fileRead' || s === 'fileWrite' || s === 'terminal').length
  return (
    <fieldset className="bbp-scopes">
      <legend>Access for this device</legend>
      {option('read')}
      {option('operate')}
      {option('respond')}
      {option('import')}
      <details>
        <summary>Files and terminal{extra > 0 && ' · ' + extra + ' selected'}</summary>
        {option('fileRead')}
        {option('fileWrite')}
        {option('terminal')}
        <p className="bbp-warning">
          File writes can overwrite work. A shell can read and change files outside the workspace.
        </p>
      </details>
      <p className="bb-muted">
        Messages, command output and files may contain secrets.
        {scopes.some((s) => s !== 'read' && s !== 'fileRead') &&
          ' Agent actions, approvals, writes and terminal access can run code as your computer’s user.'}
      </p>
    </fieldset>
  )
}
