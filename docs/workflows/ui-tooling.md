# UI development tooling

Choose a tool for the state under review. The [checkpoint](../design/ui-implementation-checkpoint.md)
pins approved references. The gallery also includes proposals. See the
[style guide](../design/STYLEGUIDE.md#verifying-ui-work) for capture commands
and [UI parity](ui-parity.md) for the real app comparison.

## Affected previews

`pnpm check --quick --dry-run` and the actual quick check flag previews
for review. Run `pnpm fixtures:affected` to list them without opening
anything. The selection uses staged paths first, otherwise all local edits.
It reads files on disk. Keep staged and working copies aligned. For a PR or
release use `pnpm fixtures:affected --base <commit>` to compare the current
tree, including untracked files, with that revision.

The [selector](../../scripts/fixture-impact.mjs) follows local runtime imports,
re-exports and literal lazy imports from the current gallery. It lists removed
fixtures separately. Shared styles, Vite configuration, package dependency
changes and workspace lock changes affect the whole gallery. A desktop version
bump alone reaches the direct manifest consumers.
Check the callers of a removed or renamed state. Computed paths, content
changes in real data, screen mapping and native layout can escape this list.
Always verify visual parity separately. Use the [real app comparison](ui-parity.md)
even when the gallery has no matching state.

For pictures, start the [Vite server](../README.md#development-commands),
then run `node scripts/ui-capture.mjs --affected --out artifacts/ui-capture/after`.
Use the same `--base` if comparing revisions and `--only <path>` to narrow a
shared change. Preview the selection with `--list`. An empty capture fails.
Chrome defaults to the macOS application path. On Windows pass
`--chrome "C:\Program Files\Google\Chrome\Application\chrome.exe"` or the
installed executable's path. Use separate output folders for each revision. Keep approved targets pinned.

## Interactive previews

Run `pnpm --dir apps/desktop cosmos` from the repository root. Cosmos discovers
`apps/desktop/cosmos/**/*.cosmos.tsx` separately from the existing
`*.fixture.tsx` gallery. It uses the application's fonts, tokens and styles;
its decorator supplies the tooltip provider and the gallery's theme, palette
and motion choices. Both local servers bind to loopback and may choose another
port if one is occupied. Restart Cosmos after adding a new fixture directory if
the running server does not discover it.

[Cosmos adapters](../../apps/desktop/cosmos/gallery-fixtures.tsx) select a subset of gallery
exports. Check the adapter before assuming a state is available in both.
The adapters render the original gallery fixtures with the gallery frame and its
declared width. Keep the adapter's frame styles in sync with the gallery.
Follow the [preview lifecycle](ui-composite.md) for pending additions.

The earlier ApplicationSettings pilot remains available and is pending owner
review. The separate **application-settings / Interactive** preview renders the
real Settings components with local state. Change switches and selects, choose a
save status and error text in Cosmos, and use Retry without a provider or store.
The editable **Retry clicks** input records callback activity in the control panel.
SDK checks run separately so developer controls do not become part of the preview.

The fixed Settings reference has a fixed-width frame. A Cosmos viewport change
alone does not establish native narrow-window behavior. Reuse existing fixture
states where useful; do not edit an approved reference to make a check pass.

Cosmos groups named states from one fixture module under its file name. Keep
state names short and specific, and use inputs for values worth changing live;
keep fixed states for repeatable inspection. Existing fixtures that use timers or
random values remain live examples, not deterministic screenshot baselines.
A fixture path and name form its identity, so renaming either changes its link.
To add an established gallery state, list its existing export in the matching
Cosmos adapter; do not duplicate its component, sample data or markup. The explicit
selection keeps future draft exports out until intentionally added. See the upstream [fixture
modules](https://reactcosmos.org/docs/fixtures/fixture-modules) and [fixture
inputs](https://reactcosmos.org/docs/fixtures/fixture-inputs) documentation.

## Selected pattern checks

`pnpm --dir apps/desktop check:cosmos` typechecks Cosmos separately and runs the
selected SDK checks. `pnpm --dir apps/desktop test:ui-patterns` runs only the
SDK tests. The desktop component suite also runs those tests as part of
`pnpm check` and `pnpm check --quick --all`. The desktop typecheck already includes Cosmos.
Quick checks select it for edits to Cosmos previews or their Vite config. The SDK tests exercise the actual ApplicationSettings switch and its
local callback using a simulated DOM, and the dialog Close tooltip's focus
rule. Add a specific pattern check only when
the component and test state fit.

A regression in the dialog check does not fail by itself: the render never
settles, and memory keeps growing until the machine runs short
([GEN-63](https://linear.app/gencberke/issue/GEN-63)). So that test runs last,
with its own timeout, and the script caps the heap at 1 GB, sets a default test
timeout and exits when the tests end (`--test-force-exit`). Keep these limits
when you add a check that renders Radix layers.

`@ui-sdk/core/testing` checks selected WAI-ARIA patterns, including accessible
names, roles, state and keyboard behavior. It dispatches events and can activate
controls: use isolated fixture state, never a real provider, engine, or other
effectful action. The checker is experimental and pinned to `0.1.0-beta.1`.
Its radio-group check produced false positives on `aria-hidden` native inputs in
an SDK-owned RadioGroup during a local probe. Investigate findings against the
actual control; do not suppress genuine failures to keep a suite green.
Simulated events and Cosmos do not establish physical keyboard, screen-reader,
native WebKit or connected app behavior.

## Build boundary

Cosmos, the UI SDK checker and the DOM test environment are development
dependencies. Cosmos source is outside the app TypeScript project and has its own
`tsconfig.cosmos.json`; a real component imported by Cosmos is still typechecked
by both relevant projects. Keep SDK testing imports in Cosmos or test files,
outside product entry points and `*.fixture.tsx` gallery modules.

The app and gallery import `styles/app.css`, which imports the shared
`main.css` tokens/styles but excludes `apps/desktop/cosmos` from production
Tailwind scanning. Cosmos imports `main.css` directly, so its preview-only
classes, project tokens and theme variants still work. Cosmos also has a
separate Vite cache and pre-optimized preview dependencies. Do not import Cosmos
source into a product entry; recheck production output when changing this boundary.
