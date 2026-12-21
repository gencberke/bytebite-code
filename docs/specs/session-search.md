# Session search and find

Status: agreed

Source under [D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior)
for [O19](../reference/t3code-inventory.md) is T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
particularly `apps/server/src/orchestration-v2/ThreadSearch.ts` and `ThreadFind.ts`.
See [source findings and client paths](../reference/t3code-session-search-findings.md)
and the [palette requirements](../design/engine-needs.md#session-search).

## Purpose

Find a saved Session by its title or something written in it. Open a
matching message and move through occurrences in the conversation.
External conversation discovery and import belong to [GEN-79](https://linear.app/gencberke/issue/GEN-79).

## Behavior

### Search saved Sessions

Open the palette from the sidebar or with ⌘K on macOS, Ctrl+K elsewhere.
With an empty or blank query show up to 12 other Sessions, most recently
opened or written in by the user first. Fall back to creation time.
Include projectless Sessions and those beyond collapsed sidebar groups.
Respect [archive](session-archive.md) and [delegated child visibility](session-delegation.md).

For a nonempty query, the engine ranks results across eligible Sessions,
including the open one. Show up to 20 title matches followed by up to 10
message matches. Show a Session only once, preferring its displayed title
result. A title outside the visible limit does not suppress a message hit.
Give exact titles and phrases priority over loose title matches. Use the
current Project, title, Session state and time for context.

- Limit the query to 200 characters. Search messages once a term reaches
  three characters, or two for CJK. All terms must occur in the same
  message. Terms shorter than four characters must start a word.
  Short terms alone can match a title at a word start.
- Search finished user and assistant messages, including ordinary messages
  with a sender label. Exclude generated notices, delegated Request bodies,
  attachment placeholders, tool output and answers folded into question
  cards. A link is searchable by its label. The hidden URL is excluded.
- Prefer whole words over prefixes and prefixes over interior matches.
  Reward terms together in order, then nearby terms. For equal quality
  within a Session prefer the user's message, then the newer message.
  Across Sessions, previous picks for the query can promote matches within
  their group. Repeated strong hits, usage and recency help break ties.
- Give the author, message time and a two-line excerpt around the match,
  at most 240 characters. Preserve the original spelling, collapse whitespace
  and mark cut edges. Return ordered, disjoint highlight ranges in the
  displayed string, safe for UTF-16 slicing even after case or accent folding.

Arrow keys move the selection. Enter or a click opens it. Escape dismisses
the palette. A title opens the Session normally. A message opens Find at
that Item, even outside the loaded page. Use the phrase as displayed when
present together, otherwise its longest searchable term as displayed.
This lets a search for `cafe` open Find on `Café`.

### Run an action

The palette also offers what the window can do now: start a Session (in a
Project too), go to the next Session that needs the user, add a Project,
open a Settings page, change the theme, and act on the open Session with
the same menu as its row. An action the window cannot do is left out.

A blank query lists a few suggested actions under the recent Sessions. A
query also matches actions whose words start with every typed word, by label
before keyword. Case and accents do not count, so `istanbul` finds a Project
named `İstanbul`. The open Session's title beside an action is not matched:
searching for a Session would otherwise list everything it can do. They sit between title and message matches and appear with
them, so an early action never takes Enter from the Session being typed.
A query starting with `>` lists actions alone and reads no Sessions.

An action closes the palette first. Focus returns to where it was unless the
action moves it, as Settings, Find, Rename and Delete do. This is ByteBite
Code's own addition, not taken from T3 Code.

### Find in the open Session

⌘F on macOS or Ctrl+F elsewhere focuses Find and selects its query.
Honor focused controls that own the shortcut. Search the trimmed literal
text in visible user messages, assistant replies and plans throughout
the Session, including older pages. Ignore case, treat curly and straight
apostrophes alike and preserve accents. Inline formatting does not split
a phrase. Collapse whitespace within a line, including soft breaks in prose.
Code newlines, hard breaks, list items and separate blocks split a phrase.
File link labels remain searchable. Exclude workspace thumbnails and their
temporary fallback labels, code controls and language labels, rendered
request notices, unsent input and canceled queue rows.

Start at the reading position unless a message result supplies the target.
Count non-overlapping occurrences in conversation order. Show the current
position and total. Enter advances and Shift+Enter goes back, wrapping at
either end. Escape closes Find without stopping work. Switching Sessions
closes it. A temporary Settings overlay preserves it. Jump to latest cancels
a pending reveal, including a late history page. Manual scrolling cancels
pending centering. A failed read is distinct from a missing match. An unsuccessful Session
selection keeps the palette open for retry.

## Invariants

- Search reads local history. It never sends input, resumes a provider,
  restores an archive or changes the draft. Normal Session selection
  applies only when opening a result.
- Keep the [paged history boundary](paged-history-contract.md). Return
  bounded rows and navigation data. Reveal the selected Turn, Item and
  text window without transferring the entire conversation to the UI.
- Count and position describe one history snapshot. Preserve the selected
  Item and occurrence when refreshing streamed text. Refresh counts when
  display eligibility changes even if the text stayed the same. Discard stale responses
  after a query, Session or engine change. If a scan is still running,
  start only the latest pending query when it finishes.

## Failure modes

Distinguish loading, zero matches and a failed read. Allow another search
after failure. If the selected Item disappeared or became inaccessible,
refresh the results and explain the missing target. Never jump to an
unrelated occurrence or open an archived Session as a side effect.

## Acceptance

1. After restart, find a message in a Session outside the sidebar's first
   page. Check title precedence, one best excerpt per remaining Session,
   user and assistant ties, and exclusion of archived and hidden Sessions.
2. Open a match beyond the loaded history and text preview. Verify its
   highlight after an emoji and across inline formatting. Walk multiple
   occurrences in both directions, including wraparound.
3. Change the query during a read, append a reply during Find, then remove
   a target before opening it. Verify counts, focus, draft and live controls.
   A failed read must remain distinguishable from a successful empty result.
