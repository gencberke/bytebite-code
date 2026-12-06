/**
 * The most rows a branch list mounts at once. A repository can hold thousands of branches; the
 * search still covers every one, and the rest are a search away.
 */
const SHOWN_BRANCHES = 100

/**
 * The rows a search shows: the branch named exactly as typed first, so the cap never hides it
 * behind longer names, then the other matches in the list's order, at most `SHOWN_BRANCHES` of
 * them, and how many more match. Only the shown rows are kept. Shared by the branch picker and
 * the new worktree's base list.
 */
export function visibleBranches<Row extends { name: string }>(branches: readonly Row[], name: string) {
  const needle = name.toLowerCase()
  const exact = name ? branches.find((branch) => branch.name === name) : undefined
  const shown: Row[] = exact ? [exact] : []
  let matched = shown.length
  for (const branch of branches) {
    if (branch === exact || (needle && !branch.name.toLowerCase().includes(needle))) continue
    matched++
    if (shown.length < SHOWN_BRANCHES) shown.push(branch)
  }
  return { shown, more: matched - shown.length, exact }
}
