/** Whether one folder is the other or lies inside it, by path segments (`/work` is not in `/workshop`). */
export function foldersOverlap(a: string, b: string) {
  const inside = (child: string, parent: string) =>
    child === parent || child.startsWith(parent.endsWith('/') ? parent : `${parent}/`)
  return inside(a, b) || inside(b, a)
}
