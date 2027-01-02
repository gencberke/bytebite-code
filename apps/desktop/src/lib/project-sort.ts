/** How one Project orders its Sessions in Projects view. */
export const projectSorts = ['created', 'activity', 'name'] as const
export type ProjectSort = (typeof projectSorts)[number]

/** The Projects whose order the user changed, by `projectSortKey`. A Project left out orders by creation. */
export type ProjectSortChoices = Readonly<Record<string, ProjectSort>>

/** Another computer's Projects carry its id, as their saved folds do. */
export const projectSortKey = (projectId: string, remoteComputer?: string) =>
  remoteComputer === undefined ? projectId : `${remoteComputer}/${projectId}`

/** Undefined when every Project keeps the default, so nothing is stored for it. */
export function withProjectSort(
  choices: ProjectSortChoices | undefined,
  key: string,
  sort: ProjectSort
): ProjectSortChoices | undefined {
  const next = { ...choices }
  delete next[key]
  if (sort !== 'created') next[key] = sort
  return Object.keys(next).length ? next : undefined
}

/** Reads stored choices leniently: an unknown order falls back to the default. */
export function readProjectSorts(value: unknown): ProjectSortChoices | undefined {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return undefined
  const entries = Object.entries(value).filter(
    (entry): entry is [string, ProjectSort] => entry[1] === 'activity' || entry[1] === 'name'
  )
  return entries.length ? Object.fromEntries(entries) : undefined
}

export function sameProjectSorts(a: ProjectSortChoices = {}, b: ProjectSortChoices = {}) {
  const keys = Object.keys(a)
  return keys.length === Object.keys(b).length && keys.every((key) => a[key] === b[key])
}
