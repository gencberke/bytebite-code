// A deliberately incomplete wire value or test double, for a test that reads only some
// of its fields. The fields it does give are still checked against the type the call
// expects, so a renamed or retyped contract field fails the type step here too.
export type WirePart<T> = T extends (...args: never[]) => unknown
  ? T
  : T extends readonly (infer Item)[]
    ? WirePart<Item>[]
    : T extends object
      ? { [Key in keyof T]?: WirePart<T[Key]> }
      : T

export function partialWire<T>(value: NoInfer<WirePart<T>>): T {
  return value as T
}
