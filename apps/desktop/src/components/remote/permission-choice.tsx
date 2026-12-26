import { Checkbox } from '@/components/ui/checkbox'
import { permissions, type Permission } from './remote-view'

/** Reading stays on: every other permission builds on it, and importing builds on operating. */
export function PermissionChoice({
  offered,
  chosen,
  disabled,
  onChange
}: {
  offered: Permission[]
  chosen: Permission[]
  disabled?: boolean
  onChange(chosen: Permission[]): void
}) {
  return (
    <fieldset className="flex flex-col gap-2 text-row" disabled={disabled}>
      <legend className="sr-only">Permissions</legend>
      {offered.map((right) => (
        <label key={right} className="flex items-start gap-2">
          <Checkbox
            className="mt-0.5"
            checked={chosen.includes(right)}
            disabled={disabled || right === 'read' || (right === 'import' && !chosen.includes('operate'))}
            onCheckedChange={(checked) =>
              onChange(
                checked
                  ? [...chosen, right]
                  : chosen.filter((item) => item !== right && !(right === 'operate' && item === 'import'))
              )
            }
          />
          {permissions[right]}
        </label>
      ))}
      {chosen.includes('terminal') ? (
        <p className="text-xs text-status-warning-text">
          A terminal can run any command and reach files outside your projects.
        </p>
      ) : (
        chosen.includes('fileWrite') && (
          <p className="text-xs text-status-warning-text">Uploads can replace files in your projects.</p>
        )
      )}
    </fieldset>
  )
}

export function permissionSummary(rights: Permission[]) {
  const files = rights.some((right) => right === 'fileRead' || right === 'fileWrite')
  const shell = rights.includes('terminal')
  const base = rights.includes('operate') || rights.includes('respond') ? 'Sessions and requests' : 'Reading sessions'
  return [base, files && 'files', shell && 'terminal'].filter(Boolean).join(', ')
}
