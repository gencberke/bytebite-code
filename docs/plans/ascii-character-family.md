# The ASCII character family and where it decorates the app

Status: draft. Awaits the owner's choices listed under [Owner choices](#owner-choices);
nothing here is approved to build yet ([GEN-271](https://linear.app/gencberke/issue/GEN-271)).

## Goal

ByteBite Code has one ASCII hammerhead today, in one pose, on two screens. The
owner wants that style kept and widened: ByteBite in several poses, the nine
crew members drawn the same way, an app icon from the same shapes, and a few
quiet places in the app that carry a drawing. The app should feel a little more
alive without getting louder.

## Why this route

Two other routes were tried on 2026-11-25 and rejected by the owner
([GEN-270](https://linear.app/gencberke/issue/GEN-270)): generated pictures
painted in the text color, and those pictures converted to characters. Both
start from a cartoon whose identity is its outline and its small face, and
neither survives characters five pixels tall.

The hammerhead works because it was built for characters. `scripts/hammerhead-sketches.mjs`
holds one top-down silhouette as polygons in body coordinates, bends it along a
centerline to pose it, and fills it with a density ramp that grows denser where
the shape is thick. The app icon's layers come from the same silhouette. A new
pose is a new centerline; a new animal is a new silhouette. This plan extends
that script instead of replacing it.

## What gets drawn

**No faces.** A silhouette carries two eyes and nothing else. Mood comes from
the pose and at most one small mark beside the animal (`z`, `!`, `?`, bubbles).

### ByteBite

| Pose | What it shows | First use |
| --- | --- | --- |
| Turn | The body on an arc, head swinging up. Exists and is approved (D-57). | New session |
| Glide | Straight and level, a few bubbles behind. | Onboarding welcome |
| Rest | Straight, low, a `z` above. | An empty surface: nothing here yet |
| Circle | A tight turn, nose near tail. | Looking for something |
| Dive | Head down and away, leaving the frame. | Finished, nothing left to show |
| Rise | Head toward the reader with a `!`. | Kept for later: something needs you |

Each pose is drawn in two builds: a fine one for the `hero` size and a bolder
one with fewer columns for the `mark` size, the way the icon already uses a
bolder build than the sketch.

### The crew

Each member is drawn from the view that makes it recognizable, with one feature
that sets it apart. The generated pictures in the art pack are reference for
proportions only.

| Member | View | The feature that identifies it |
| --- | --- | --- |
| Manta, manta ray | from above | Diamond wings, two horns, a whip tail |
| Tide, sea turtle | from above | Oval shell with seams cut out of the fill, four flippers |
| Kali, octopus | from above | Round mantle, eight curling arms |
| Puff, pufferfish | from above | A ball with short spikes |
| Bala, whale shark | from above | Broad blunt head, spots cut out of the fill |
| Thres, thresher shark | from above, turning | A tail as long as the body |
| Reef, reef shark | from above | Pointed snout, small, fin tips denser than the body |
| Lumo, anglerfish | from the side | Round body, a lure on a stalk, a wide jaw |
| Nori, seahorse | from the side | An S-curve with a curled tail and a snout |

The order above is the build order: the four most distinct shapes first, then
the three sharks (the hard part is keeping them apart from ByteBite and from
each other), then the two side views, which need a second way to pose a shape.
A member is done when the owner recognizes it at the `mark` size without its
caption. The crew is the cast for Bots, which is still a proposed feature
(glossary), so the crew lives on a fixture sheet until a Bot surface exists.

## Where a drawing goes

Rules, to be added to the style guide when this is accepted:

- One drawing on a screen, never two.
- Only where the surface is empty or introducing itself. Never in the timeline,
  a row, a notice, a picker, a dialog or the status bar: those are working
  moments, and the style guide's "truthful and calm" rule governs them.
- Still. Nothing moves for decoration (style guide, Motion).
- Beside the real text, never instead of it; hidden from assistive technology;
  it gives way when the surface is short, as the hero does today.
- A pose that claims a state (Rise, Circle) appears only where that state is real.

Proposed first set:

| Surface | Today | Proposed |
| --- | --- | --- |
| New session | Turn, hero | Unchanged |
| Onboarding welcome | The same Turn, hero | Glide, so the two screens differ |
| Sidebar with no Project | Nothing; the section is empty | Rest, mark, above "No projects yet" and the Add project button |
| Usage with no history in the period | One line of text | Dive, mark, above the line |
| Files panel, workspace without files | One line of text | Rest, mark, above the line |

Possible later, each the owner's call: the Changes panel when the tree is clean
(seen often, so a drawing there may tire); the search palette before any session
exists; an About section in Settings with the large drawing and the version,
which would be a new surface.

## The app icon

Today's icon is already this family: the Solid hammerhead from the same
silhouette, built as layers so macOS can draw its Clear and Tinted looks, and
approved in every appearance (D-57, `hammerhead-appearances.fixture.tsx`). The
character picture tried as an icon is dropped. After the drawing kit exists, two
or three compositions from the improved silhouette are shown beside today's in
the same appearance sheet, and the owner keeps today's or picks one. A chosen
icon is then checked once in the real Dock from a packaged build, which needs
the owner's word.

## Steps

1. **Drawing kit.** Split `scripts/hammerhead-sketches.mjs` into the renderer
   (silhouette to characters, silhouette to icon layers) and the character
   definitions. Add what the family needs: more centerlines, a bolder build per
   size, shapes cut out of the fill, and faint marks beside the animal. One
   generated catalog and one component replace `HammerheadArt`'s single string.
   Guard: the regenerated Turn sketch is identical, character for character, to
   the approved one.
2. **ByteBite's poses**, on a pending fixture sheet in light and dark.
3. **The first surfaces**, as pending fixture states, then the parity workflow
   and an independent design review before the real app changes.
4. **The crew**, on a pending fixture sheet. Can run beside step 3.
5. **The icon compositions**, after step 1.
6. **Retire the picture route**: the raster drawings and their script, the
   converter and its generated drawings, and their fixtures. The shared Dock
   sheet (`fixtures/macos-icon-appearances.tsx`) stays.

Steps 2 to 5 each become an issue when the owner accepts the plan. Step 6 waits
until no session is editing the converter.

## Scope and exclusions

In: the drawings, their fixtures, the surfaces in the first set, icon
compositions. Out: animation, drawings bound to live session state, any Bot
surface, a new About page, changing the approved Turn sketch or today's icon
without the owner's pick.

## Owners, dependencies, checks

- Completion owner: the session that takes each issue. Paths: `scripts/hammerhead-sketches.mjs`
  and its split, `apps/desktop/src/components/brand/`, the `ascii-art` rule in
  `apps/desktop/src/styles/main.css`, and the components of the surfaces above.
- Depends on nothing in the engine. Step 3 touches components other work may be
  editing; coordinate through the issue.
- Checks by impact: `pnpm check --quick` for every step; captures of the changed
  fixture states in light and dark; the parity workflow and design review for
  step 3; a packaged build for the icon only with the owner's word.

## Known decisions

D-53 and D-57 make the still ASCII hammerhead the mark and the Solid silhouette
the icon; D-58 keeps both. Accepting this plan needs a new decision that widens
the mark to a family and records the placement rules, and adds ByteBite and the
crew to the glossary.

## Owner choices

1. Is the first set of surfaces right, or should one be dropped or added?
2. Mood by pose and one mark, with no faces: acceptable?
3. The crew is drawn now and shown only on a sheet until Bots exist: acceptable?
4. Icon: explore new compositions, or keep today's and skip step 5?

## Implementation review

- **State:** not applicable; no implementation yet.
- **Last review:** none.
- **Open findings:** not assessed.

## Next step

The owner answers the four choices. Step 1 then starts.
