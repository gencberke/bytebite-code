# UI composite

Building or changing a product piece of the UI (`../design/STYLEGUIDE.md`, "Layers").

1. Read the matching section of `../reference/orca-screens.md`, then the detail behind it in `../reference/orca-*-findings.md`. Read Orca itself only where those are silent (`reference-port.md`).
2. Check the capability is Keep in `../reference/t3code-inventory.md`. Later work is only listed, not built.
3. Put the composite in `apps/desktop/src/components/<feature>/`. Next to it:
   - `<feature>-view.ts`: the view types the component takes as props. They describe what is shown, not engine state; no store and no engine model (`../architecture.md`, "UI and engine seam").
   - `<feature>-samples.ts`: fixed sample data.
   - `<name>.fixture.tsx`: one named export per meaningful state (`../design/STYLEGUIDE.md`, "Verifying UI work").
4. Need a primitive? Add it with `pnpm dlx shadcn@latest add <name>` in `apps/desktop`, then fix the result as `STYLEGUIDE.md`, "Components", says: point the `cn` import at `@/lib/class-names` and run `pnpm remove cn`, and replace `shadow-md` and `shadow-lg` with `shadow-floating`.
5. Use tokens only. A value no token covers becomes a token in `apps/desktop/src/styles/main.css` first, in light and dark.
6. Verify in the gallery (`pnpm fixtures`) at a fixed viewport, in light and in dark. For animated pieces, check `motion=full` and `motion=reduced` too.
7. Run `pnpm check` in `apps/desktop`. Search the changed files for raw values: hex colors, `text-[`, `rounded-[`, `shadow-[`. There should be none.
   If the change wires a user flow to the engine, also run that flow in the actual Tauri app (`../testing.md`); fixture rendering and browser mocks do not prove it works.
8. Show the owner the composite in the gallery. Record their changes in `../reference/orca-screens.md` ("Owner answers", or the composite's section) in the same change.
9. Record anything copied or adapted from Orca in `THIRD_PARTY_NOTICES.md`. Add work that was agreed but not done to `../design/ui-backlog.md`; remove the entries this change completes.

Done when: every state has a fixture that looks right in light and dark, `pnpm check` passes, the raw-value search is empty, and the owner has seen it.
