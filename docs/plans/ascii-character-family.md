# ByteBite's ASCII identity: the ocean scene, the character family and where they appear

Status: active. The owner accepted the direction from the prototype on
2026-11-26 ([GEN-271](https://linear.app/gencberke/issue/GEN-271)). Steps 1 to 4
are GEN-272 to GEN-275; step 1's look pass is built and waits for the owner.
The look is worked out in detail while building, from pictures; the choices
still open are listed under [Owner's answers](#owners-answers-and-what-stays-open).

## Goal

ByteBite Code has one ASCII hammerhead today, in one pose, on two screens. The
owner wants the app to have a character of its own: an ocean drawn in
characters behind New session, with ByteBite circling and the crew passing by,
a faint sea blue in the water, and the same animals as still drawings on a few
quiet surfaces and in the app icon. A still but richer background is already
enough; a slowly moving one is the wish, on one condition: it must cost next to
nothing.

## What is settled

- **The drawing style stays.** Generated pictures painted in the text color and
  those pictures converted to characters were both tried and rejected on
  2026-11-25 ([GEN-270](https://linear.app/gencberke/issue/GEN-270)). The
  hammerhead works because it was built for characters: one silhouette from
  above as polygons in body coordinates, posed along a centerline, filled with
  a density ramp that grows denser where the body is thick. Everything in this
  plan is built that way.
- **The scene's direction is accepted** (owner, 2026-11-26, from the
  prototype): this view, this cast, blue in the water. Its look is refined
  while building.
- **Two style guide rules may give way** (owner, 2026-11-26): the hammerhead is
  "still characters" drawn as text, and "nothing moves for decoration". Both
  yield to the scene if it looks good and its cost is proven small. "Nothing
  moves for decoration" gave way to the scene with the go on movement
  (2026-11-26, D-68).
- **Movement follows the app's own Motion setting** (owner, 2026-11-26):
  Settings, Appearance, Motion, with System, Full and Reduced. No new setting.

## One source, three uses

A silhouette in body coordinates is the only thing drawn by hand. From it come:

| Use | What it is | Drawn as |
| --- | --- | --- |
| The ocean scene | The sea from above behind New session: light on the water, ByteBite, the crew | One canvas, characters picked on the GPU |
| Character drawings | ByteBite in a pose, or a crew member, on an empty surface | Text in a `<pre>`, as today |
| The app icon | The Solid silhouette as layers | SVG layers, as today |

A new pose is a new centerline; a new animal is a new silhouette; both then
appear in all three uses.

## The ocean scene

### What the reader sees

The sea from straight above, filling the area behind the greeting and the
composer. The water carries a slow net of light, brighter toward the top right
where today's glow sits, drawn in a faint sea blue. Swimmers are drawn in the
text color with the hammerhead's shading. Depth is ink, not size alone: ByteBite
is nearest, largest and fully inked and circles one loop; a second hammerhead
circles lower and fainter; crew members cross far below, faint and small. A
later swimmer passes over an earlier one.

### How it is drawn

Two passes on one WebGL 2 canvas (`ocean-renderer.ts`):

1. **The scene, one pixel for each character cell.** A picture as small as the
   grid (266 × 80 for a 960 × 600 area) holds, per cell, its character, how
   strongly it is inked and whether a swimmer is there. The water is a few
   sines; each swimmer is looked up in a sheet that holds, per point, the signed
   distance to the silhouette's outline and the direction out of it, rotated to
   its heading, with the tail's swing and the bow of a turning body applied in
   the lookup. Cells the outline passes through, within half a cell of it on
   either side, take a stroke from `_ | / \ -` chosen by the outline's direction
   measured in cells; cells inside take the ramp ` .,:-=+*#%@`, denser where the
   body is thick; the next cell out stays clear, so water and deeper swimmers
   never run into an outline. So a body thinner than a cell is still one
   unbroken stroke.
2. **The characters.** Every pixel of the canvas finds its cell, reads that one
   value and copies its pixel of the character from a sheet of the ramp and the
   strokes, drawn once with the app's mono font in whole device pixels. Water
   cells take the water color, swimmer cells the text color.

This is the usual ASCII-shader method (brightness sampled down to a cell grid,
then a glyph sheet) with the picture replaced by a scene computed directly at
cell size, so there is no large picture to shrink. The processor's share of a
frame is writing nine swimmers into one array and issuing two draws: uniform
places are looked up once, everything but the time and the swimmers is set only
when the size, theme or look changes, and a frame allocates nothing. The
per-pixel pass uses no integer division, which on the GPU cost more than the
rest of the pass.

### The prototype

Fixture only; the app does not use it. `apps/desktop/src/components/brand/`:
`ocean-scene.tsx` (the component, its water densities, quiet zone, composed
moments and rest rules), `ocean-renderer.ts` (the two passes),
`ocean-swimmers.ts` (the cast and its courses), `ocean-sprites.ts` and
`assets/brand/ocean-sprites.png` (43 KB, generated by `scripts/ocean-sprites.mjs`
from `scripts/hammerhead-silhouette.mjs`), and `ocean-scene.fixture.tsx` with
the states `still`, `moving`, `movingWithPreferences`, `cost`,
`behindNewSession` (medium water), `behindNewSessionSparse`,
`behindNewSessionDense`, `behindNewSessionMoving`, `moments` and
`chooseWater`. The scene sits in New session's `backdrop`, which otherwise holds
today's glow. The moving states move whatever the Motion setting and focus are,
so they can be looked at and measured; `movingWithPreferences` rests as the app
would. `scripts/ocean-scene-cost.mjs` repeats the measurements below.

What it proves: the scene draws in characters with the hammerhead's shading, in
light and dark, alone and behind the real New session greeting and composer; it
moves; its cost in Chromium is small.

The look pass (GEN-272) answered what was weak in the first prototype:

- **Water.** Three densities: `sparse` (the first prototype's thin net),
  `medium` (the net with a glow beside it) and `dense`. The owner picked
  `medium` (2026-11-26); it is the default, and step 2 ships it alone.
- **Outlines.** Every swimmer has outline strokes, so a far swimmer reads as a
  drawn shape rather than a blob, and a fish is an outlined body several
  characters long.
- **ByteBite.** A wider, deeper hammer than the sketch's build, so it reads as a
  hammer across the body, not an arrowhead; its bow follows the loop's
  curvature where it is, at a little over half of what a body following the
  loop exactly would show.
- **Quiet zone.** A superellipse, nearly a rounded rectangle, under the greeting
  and the composer: no swimmer is inked inside it and the water keeps a trace.
  The courses keep to the open water around it: ByteBite circles where the
  drawing used to be, the manta and the school cross above, the turtle and the
  second hammerhead below. In the fixture the zone is placed by hand; step 2
  places it from where the column really is.
- **Composed moments.** Four scene times where ByteBite is whole and out of the
  quiet zone, heading a different way each time, with the manta, the school and
  the turtle whole in view and nothing within reach of another
  (`OCEAN_MOMENTS`). A visit picks one; moving starts from it. They were chosen
  for a window about New session's default size; other sizes are unchecked.
- **Color.** The water's light is the `--ocean-water` token, exposed as
  `--color-ocean-water`, and follows the color theme (owner, 2026-11-26,
  replacing the one blue for every theme): the text color in Neutral, Warm and
  Graphite, the first blue in Cool and Midnight, green in Forest, each with a
  light and a dark value. On white the water steps back further than on black,
  so the animals stay the subject.
- **Lifetime.** The scene is set up once for its canvas and a change of its
  props updates it in place; before, a change of props after the first draw left
  the canvas blank. It is sized in whole device pixels and refits when the
  window moves to a display of another density. `chooseWater` switches the
  density live on one scene.
- In the fixture, the scene replaces New session's glow and dot grid instead of
  sitting over them.

Still open in the look: the crew is three stand-in shapes (manta, turtle, fish),
not the nine members, and the small ones read as outlined shapes rather than as
animals; recognizable crew is step 6. The scene takes the Turn sketch's place on
New session (owner, 2026-11-26), so ByteBite swims in it.

### Measurements

Apple M2, 2026-11-26. One core is 100%. The first prototype's numbers; the look
pass's are after the table.

| What | Where | Result |
| --- | --- | --- |
| One frame, script and GPU together, on a 3200 × 2000 pixel canvas (458 × 134 characters) | Chromium, GPU forced to finish each frame (`cost` state) | 0.76 ms; at 12 frames a second that is 0.9% of a core |
| Still scene alone, over 15 s | Headless Chrome 158 | Main thread 0.03%, GPU process 0.08%: nothing |
| New session with the still scene behind it | Headless Chrome 158 | Main thread 0.17%, page process 0.7%, GPU process 0.05%: the page's own idle |
| New session with the moving scene behind it, 1920 × 1200 pixel canvas, 12 frames a second | Headless Chrome 158 | Main thread 0.9% (script 0.26%), page process 2.8%, GPU process 3.3% |
| Memory over 15 s of movement | Headless Chrome 158 | No growth |
| Download | The sprite sheet | 3.4 KB |

So in Chromium the moving scene costs about 6% of one core in all, most of it
the browser presenting a changed canvas, not the scene's own work; the still
scene costs one draw and then nothing.

After the look pass (GEN-272), same machine and browser, the first prototype
measured again beside it in the same page:

| What | First prototype | After the look pass |
| --- | --- | --- |
| One frame on a 3200 × 2000 canvas, script and GPU (`cost`, four runs each) | 0.79 to 0.84 ms | 0.66 to 0.67 ms |
| New session with the moving scene: main thread, script, page process, GPU process | 0.91%, 0.24%, 2.86%, 3.32% | 0.89%, 0.19%, 2.95%, 3.44% |
| Memory over 15 s of movement | 272 KB | 10 KB |
| The still scene, alone and behind New session | Nothing beyond the page's own idle | The same |
| Download, bundled with the app | 3.4 KB | 43 KB: distance and direction per point, inside and a little way outside, instead of depth |

The richer look costs no more, within the runs' own noise of a few tenths of a
percent; the frame is cheaper because the per-pixel pass no longer divides
integers. The moving fixture's own readout once cost
more than the scene (React rendering a line of text twelve times a second); it
now writes to the page directly, so those states measure the scene.

**Not measured, and it decides the question:** the app runs in WKWebView in a
transparent window. A moving gradient there once cost a quarter of a core
(GEN-193, style guide, Motion). A canvas is its own layer and is not repainted
the way that gradient was, but what the window costs to present twelve changed
frames a second is unknown until it is measured in the packaged app. Energy use
and typing latency with the scene moving are also unmeasured.

### Where cost can come from, and what answers each

| Source of cost | Answer in the prototype | Further lever if the budget is missed |
| --- | --- | --- |
| Scene math | Computed at cell size: 21,000 cells, not 2.3 million pixels | None needed |
| Characters, per pixel | Two texture reads a pixel; 0.76 ms for the largest window | None needed |
| Waking up | One timer and one display refresh a frame at 12 frames a second, not 60 to 120 refreshes; characters change in steps anyway | 8, then 6 frames a second |
| Presenting the canvas in the transparent window | Unmeasured | Lower rate; move only while the pointer or keyboard was used recently; keep the water still and move only the swimmers on a smaller canvas; fall back to the still scene |
| Running when nobody looks | Rests when the window is hidden, not focused, the canvas is off screen, or motion is reduced; scene time does not advance while resting | Rest after a minute without input, so an app left open on New session stops |
| Competing with real work | The scene exists only on New session, where nothing streams; it is removed when a Session opens | Rest for a moment after each keystroke in the composer |
| Starting up | One small picture, two small shaders | Create the scene after the first paint so launch is not delayed |
| Memory | One WebGL context; the canvas's own pixels are the large part (about 9 MB a buffer at 1920 × 1200) | Release the context when New session leaves, which `dispose` does |
| Garbage | Nine small objects a frame | Write swimmer values straight into the two arrays; look uniform locations up once |

Considered and not needed: drawing in a worker with `OffscreenCanvas` (script is
a quarter of a percent), and drawing the moving scene as text in the DOM (21,000
changing characters would lay out and paint every frame, which is the cost this
design exists to avoid).

To build before the scene ships, missing from the prototype: handling a lost
WebGL context, the fallback where WebGL 2 is unavailable (today's glow and Turn
sketch stay), the app's oldest supported macOS checked for WebGL 2, and a calm
zone so no swimmer's ink sits under the greeting or the composer (a static mask
on the canvas, as today's glow has).

### Budget and stop rule

The moving scene ships only if, in the packaged app on the owner's machine with
a default-size window:

- the app's processes together use at most 5% of one core more than with the
  still scene, over a minute;
- typing in the composer and opening a Session feel and measure the same with
  the scene moving as with it still;
- at rest the scene causes no wake-ups at all.

If the first measurement misses, the levers above are tried in order (rate,
recent-input rule, swimmers only). If it still misses, the scene stays still.
The still scene carries no such risk and does not wait for this.

### Step 3: the first measurement in the release build (provisional)

Night of 2026-11-26, Apple M2, release measurement build (`native:build
--release --stage --measure`), `idle-window` workload: New session at the
default size, opaque window, 60 seconds open, three runs each, medians. The
owner was away, so these await the owner's look; nothing was turned on.

| Build | Host CPU | WebContent CPU | Wake-ups (host) | Device GPU | Over the still scene |
| --- | --- | --- | --- | --- | --- |
| Still (Motion Reduced) | 1.6 ms/s | 0.1 ms/s | 0/s | 0% | — |
| Moving, 12 frames a second | 18.5 ms/s | 31.9 ms/s | 13.7/s | 4% | +4.9% of one core |
| Moving, 8 frames a second | 14.9 ms/s | 23.5 ms/s | 4.3/s | 3% | +3.7% of one core |
| Moving, 12 a second, drawn from the timer without `requestAnimationFrame` | 20.7 ms/s | 35.1 ms/s | 14.0/s | 6% | no better (+5.4%; compiles ran beside it) |

- The still scene meets its own rule: one draw, then no CPU and no wake-ups.
- Moving at 12 frames a second sits just inside the 5% budget, without the
  WebKit GPU process, which the workload does not sample. The first lever, 8
  frames a second, gives 3.7%. The cost is per frame in WebKit's compositing
  of a full-window canvas (about 4 ms of CPU a frame across host and
  WebContent), not in the scene's own drawing (0.66 ms a frame).
- Typing and Session opening with the scene moving were not measured yet.
- Recommendation for the owner's go or stop: if movement is wanted, 8 frames a
  second; otherwise the still scene, which costs nothing.
- **The owner's go (2026-11-26): move at 8 frames a second** (D-68). Step 4
  turned it on in New session the same day.

### Motion and the reader's settings

- The scene is decoration: hidden from assistive technology, takes no pointer,
  never carries meaning.
- Whether it may move is the app's Motion setting, read through
  `motionReduced()` (`lib/motion-preference.ts`) like every other motion in the
  app: Reduced keeps the scene still, Full lets it move, System follows macOS.
  The setting's default is Full, so the scene moves on a Mac that has Reduce
  Motion on unless the reader picks System or Reduced. The prototype already
  reads it and reacts when it changes.
- A still scene need not be the same picture every time: it can show one of a
  few composed moments, so New session differs a little from visit to visit at
  no cost.

### Color

The water's light is the only colored thing; swimmers, text and controls keep
the monochrome rules. This is a second identity exception to "color is for
state" beside the model makers' marks. It becomes one token per theme, used by
the scene alone. The prototype's values (`ocean-scene.tsx`) are placeholders.

## Character drawings

**No faces.** A silhouette carries two eyes and nothing else. Mood comes from
the pose and at most one small mark beside the animal (`z`, `!`, `?`, bubbles).

### ByteBite

| Pose | What it shows | First use |
| --- | --- | --- |
| Turn | The body on an arc, head swinging up. Exists and is approved (D-57). | Onboarding welcome; New session until the scene replaces it |
| Glide | Straight and level, a few bubbles behind. | Onboarding welcome, if the scene takes New session |
| Rest | Straight, low, a `z` above. | An empty surface: nothing here yet |
| Circle | A tight turn, nose near tail. | Looking for something |
| Dive | Head down and away, leaving the frame. | Finished, nothing left to show |
| Rise | Head toward the reader with a `!`. | Kept for later: something needs you |

Each pose is drawn in two builds: a fine one for the `hero` size and a bolder
one with fewer columns for the `mark` size.

### The crew

Each member is drawn from the view that makes it recognizable, with one feature
that sets it apart. The generated pictures in the art pack are reference for
proportions only.

| Member | View | The feature that identifies it | In the scene |
| --- | --- | --- | --- |
| Manta, manta ray | from above | Diamond wings, two horns, a whip tail | Yes |
| Tide, sea turtle | from above | Oval shell with seams cut out of the fill, four flippers | Yes |
| Kali, octopus | from above | Round mantle, eight curling arms | Yes |
| Puff, pufferfish | from above | A ball with short spikes | Yes |
| Bala, whale shark | from above | Broad blunt head, spots cut out of the fill | Yes |
| Thres, thresher shark | from above, turning | A tail as long as the body | Yes |
| Reef, reef shark | from above | Pointed snout, small, fin tips denser than the body | Yes |
| Lumo, anglerfish | from the side | Round body, a lure on a stalk, a wide jaw | No: drawing only |

The order above is the build order. A member is done when the owner recognizes
it at the `mark` size without its caption. The crew is the cast for Bots, which
is still a proposed feature (glossary); until a Bot surface exists the crew
lives in the scene and on a fixture sheet.

## Where things go

Rules, to be added to the style guide when this is accepted:

- The scene appears behind New session only. Onboarding may take it later.
- One drawing on a screen, never two, and none on a screen that has the scene.
- A drawing goes only where a surface is empty or introducing itself. Never in
  the timeline, a row, a notice, a picker, a dialog or the status bar.
- Drawings are still. Only the scene may move, under the rules above.
- Beside the real text, never instead of it; hidden from assistive technology;
  it gives way when the surface is short, as the hero does today.
- A pose that claims a state (Rise, Circle) appears only where that state is real.

| Surface | Today | Proposed |
| --- | --- | --- |
| New session | Glow, dot grid and the Turn sketch | The ocean scene, still first; the sketch and the dot grid go |
| Onboarding welcome | The same Turn, hero | Unchanged for now |
| Sidebar with no Project | Nothing; the section is empty | Rest, mark, above "No projects yet" and the Add project button |
| Usage with no history in the period | One line of text | Dive, mark, above the line |
| Files panel, workspace without files | One line of text | Rest, mark, above the line |

Possible later, each the owner's call: the Changes panel when the tree is clean;
the search palette before any session exists; an About section in Settings.

## The app icon

Today's icon is already this family: the Solid hammerhead from the same
silhouette, built as layers so macOS can draw its Clear and Tinted looks, and
approved in every appearance (D-57, `hammerhead-appearances.fixture.tsx`). The
character picture tried as an icon is dropped. After the silhouettes are
improved, two or three compositions are shown beside today's in the same
appearance sheet (`fixtures/macos-icon-appearances.tsx`), and the owner keeps
today's or picks one. A chosen icon is checked once in the real Dock from a
packaged build, which needs the owner's word.

## Steps

1. **Scene look pass, on fixtures only.** Outline characters, clearer far
   swimmers, ByteBite's turn, two or three water densities, the calm zone, a few
   composed moments, the water token in light and dark and in the color themes.
   Ends with pictures for the owner and an independent design review, since
   this is a new composite.
2. **The still scene in New session.** Replaces the glow, dot grid and sketch;
   context loss and the fallback; the parity workflow. This step alone gives
   the app its background and has no cost risk.
3. **Measure movement in the packaged app** against the budget, together with
   the owner, and apply the levers if needed. The owner wants to look at the
   numbers there (2026-11-26); each native run still needs the owner's word
   when it happens. Ends in a go or a stop, recorded as a decision.
4. **Turn movement on**, under the app's Motion setting. Only after a go.
5. **Drawing kit.** Split `scripts/hammerhead-sketches.mjs` into the renderer
   and the character definitions (the silhouette is already apart in
   `scripts/hammerhead-silhouette.mjs`); add more centerlines, a bolder build
   per size, shapes cut out of the fill and marks beside the animal. Guard: the
   regenerated Turn sketch is identical, character for character.
6. **ByteBite's poses and the crew**, each silhouette once, used by the scene's
   sprite sheet and the drawings. Pending fixture sheets in light and dark.
7. ~~**The first drawing surfaces**~~: dropped by the owner on 2026-11-26
   after seeing the pending states (Projects, Usage and Files with a drawing);
   the app keeps its plain empty states.
8. **The icon compositions.** The first round (today's pose in characters at
   14, 18 and 24 across) did not convince; the second round draws the
   hammerhead in characters in today's pose and four of ByteBite's poses.
9. **Retire the picture route**: the raster drawings and their script, the
   converter and its generated drawings, and their fixtures.

Steps 1 to 4 are the scene and run in that order. Steps 5 to 8 are the
drawings; step 6 feeds step 1's cast, so the crew's top-down silhouettes are
best drawn early. Each step becomes an issue when the owner accepts the plan.
Step 9 waits until no session is editing the converter.

## Scope and exclusions

In: the scene on New session, its measurement and setting, the drawings, their
fixtures, icon compositions. Out: drawings on the app's other surfaces (owner,
2026-11-26), the scene behind
a Session or any working surface, swimmers bound to live session state, sound,
pointer interaction with the scene, any Bot surface, a new About page, changing
today's icon without the owner's pick.

## Owners, dependencies, checks

- Completion owner: the session that takes each issue. Paths:
  `apps/desktop/src/components/brand/`, `scripts/ocean-sprites.mjs`,
  `scripts/hammerhead-*.mjs`, `apps/desktop/src/components/new-session/` for
  step 2, the `ascii-art` rule and the new token in
  `apps/desktop/src/styles/main.css`, and the components of the drawing surfaces.
- Depends on nothing in the engine. Steps 2 and 7 touch components other work
  may be editing; coordinate through the issue. Another session has uncommitted
  work in `scripts/bytebite-ascii.mjs` and its generated file.
- Checks by impact: `pnpm check --quick` for every step; captures of the changed
  fixture states in light and dark; `node scripts/ocean-scene-cost.mjs` when the
  scene's drawing changes; the parity workflow and design review for steps 1, 2
  and 7; the native measurement of step 3 and a packaged build for the icon
  only with the owner's word.

## Known decisions

D-53 and D-57 make the still ASCII hammerhead the mark, put the Turn sketch,
glow and dot grid on New session, and make the Solid silhouette the icon; D-58
keeps them. They stand until the scene is adopted. Step 2 records a new
decision with the look the owner accepts there: it replaces New session's
sketch and dot grid with the scene, allows one canvas for the scene alone, adds
the water color as an identity exception, and adds ByteBite, the crew and the
ocean scene to the glossary. Step 3's go or stop extends it with the one
decorative motion or its refusal.
The style guide's identity and Motion sections change with each.

## Owner's answers and what stays open

Answered on 2026-11-26:

- The scene's direction is right. Denser water, clearer animals and the rest of
  the look are worked out while building, from pictures.
- Movement uses the app's existing Motion setting; no setting is added.
- The numbers are examined in the app with the implementing session, so the
  order stands: the still scene first, movement after the measurement.

Answered on 2026-11-26, from the look pass's pictures (GEN-272):

- The water behind New session is `medium`.
- The Turn sketch leaves New session; the scene, with ByteBite swimming in it,
  takes its place. (An answer to keep the sketch came from a misunderstanding
  and was withdrawn the same day.)
- Nori, the seahorse, leaves the crew: it does not fit the family.

Answered on 2026-11-26, from the pending fixtures:

- No drawings on the app's other surfaces: step 7 is dropped.
- The icon in characters needs another round, in other poses.

Still open, each asked where it comes up and not before:

1. Mood by pose and one mark, with no faces: acceptable? Before step 6.
2. Icon: which pose in characters, if any, replaces today's Solid icon?

## Implementation review

- **State:** steps 2 to 5 are built (the scene moves at 8 frames a second
  since the owner's go); steps 6 and 8 are pending fixtures; step 7 is
  dropped.
- **Last review:** three independent Codex passes (GPT-6.2 Sol, max effort) on
  the night of 2026-11-26, over every commit since 2026-11-25 13:34; reports in
  `artifacts/review/codex-2026-11-26/`. Pass 3's findings on the scene (it woke
  for unrelated root changes, a failed first draw left a blank canvas, a failed
  setup kept its GL objects, the art slot changed height across the fallback)
  are fixed.
- **Open findings:** none known on the scene. Native WebGL 2 on the oldest
  supported macOS and the moving scene's cost while typing and while a Session
  opens are unverified.

## Next step

Step 1's look is settled (GEN-272). Step 2 is built (GEN-273, D-68): the still
scene behind New session, its quiet zone measured from the greeting and
composer, context loss handled and the glow with the Turn sketch as the
fallback. Steps 6 and 8 wait for the owner as pending fixtures: ByteBite's
poses (`bytebite-poses.fixture.tsx`), the crew without Nori
(`crew.fixture.tsx`) and the icon's second round, the hammerhead in characters
in five poses with Rise in the Dock (`icon-compositions.fixture.tsx`). Step 7
is dropped. Steps 3 and 4 are done: the owner
said go, and New session's scene moves at 8 frames a second under the Motion
setting. Its cost while typing and while a Session opens is measured next,
when the owner allows a native run.
