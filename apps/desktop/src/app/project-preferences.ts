/** Device-local launch preferences. Project ids are resolved against the current snapshot. */
const lastKey = 'bytebite.lastProject'
const draftKey = 'bytebite.draftProject'
const modelKey = (id: string) => 'bytebite.projectModel.' + id

function read(key: string) {
  try {
    return window.localStorage.getItem(key)
  } catch {
    return null
  }
}

function save(key: string, value: string | null) {
  try {
    if (value === null) window.localStorage.removeItem(key)
    else window.localStorage.setItem(key, value)
    return true
  } catch {
    return false
  }
}

export const lastProject = (draft = false) => read(draft ? draftKey : lastKey)
export function rememberProject(id: string | null, draft = false) {
  if (draft) save(draftKey, id)
  if (id) save(lastKey, id)
}

export type ProjectModel = { instance: string; model: string }

export function projectModel(id: string): ProjectModel | undefined {
  try {
    const value = JSON.parse(read(modelKey(id)) ?? 'null')
    if (typeof value?.instance === 'string' && typeof value.model === 'string') return value
  } catch {
    // A malformed preference must not prevent opening a project.
  }
  return undefined
}

export function saveProjectModel(id: string, choice?: ProjectModel) {
  return save(modelKey(id), choice ? JSON.stringify(choice) : null)
}
