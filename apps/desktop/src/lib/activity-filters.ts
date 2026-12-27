export const filterKeys = ['environment', 'status', 'project', 'provider', 'read', 'worktree', 'date'] as const
export type FilterKey = (typeof filterKeys)[number]
export type ActivityFilters = Partial<Record<FilterKey, string[]>>
export const datePeriods = ['today', 'week', 'month'] as const

export type FilterOption = { id: string; label: string; laptop?: boolean }
export type FilterOptions = Partial<Record<FilterKey, FilterOption[]>>

export function withFilter(filters: ActivityFilters, key: FilterKey, values: string[]) {
  const next = { ...filters }
  if (values.length) next[key] = values
  else delete next[key]
  return next
}
