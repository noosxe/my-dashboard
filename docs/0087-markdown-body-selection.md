# 0087 — Selecting and copying rendered Markdown bodies

- **Date:** 2026-11-30
- **Amends:** docs/0017 (the render side of D3/D4/D5; parser and model
  are unchanged)

## 1. Problem

Nothing in a rendered Markdown body can be selected or copied. An error
message, a command in a code block or a sentence to quote has to be
retyped or fetched from github.com.

## 2. Scope

Every Markdown body drawn by the docs/0017 renderer becomes selectable.
One renderer, one behaviour:

| Surface | Bodies |
|---|---|
| PR page, Conversation | description, comments, review bodies |
| PR page, Files | review thread comments, suggestion blocks included |
| Issue page | description, comments |
| New-issue and new-PR pages | the preview |

Every body draws parsed (docs/0017 D6); there is no raw-text fallback.
A queued review draft in the Files tab (docs/0030 D4) is a body too. The
notification page draws metadata only, with no Markdown body, so there
is nothing to do there; its hand-off lands on the PR or issue page.
Text editors already select and copy.

A body with no text (an empty one, such as the preview of an empty draft,
or one holding only a rule) has nothing to select: it is drawn without the
selectable wrapper.

## 3. Verified upstream facts

Read in the pinned checkouts: gpui-component v0.11.0 (`e97fe438`) and
gpui-fast 0.1.19.

**Window selection (`gpui_base`, `text_selection.rs`, `root.rs`)**

- `Root` mounts `TextSelectionLayer`, which handles left-button drag,
  double-click (word), triple-click (line), shift-click (extend) and
  drag auto-scroll of the scrollable ancestor. The app already uses
  `gpui_component::Root`.
- A *participant* is a `TextSelectionHandle`. Each frame it registers
  bounds, text bounds, a hitbox and a `document_order`, and calls
  `update_runs` with `(text, TextLayout, bounds)` runs. It gets back the
  selected byte range of each run.
- Selection is geometric. A drag covers every participant in the active
  scope between the two points, so it crosses blocks and bodies. Text
  that is not a participant is never copied. Dialogs and sheets have
  their own scopes.
- `TextSelection::selected_text` sorts participants by `document_order`
  and joins them with `\n`, dropping blank ones. `copy_with` replaces a
  participant's text. Without it, a participant's runs are concatenated
  with **no separator**.
- `update_runs` and `register` *replace* what the handle held. Several
  elements sharing one handle in one frame leave only the last one.
- `Root` binds Cmd+C (macOS) or Ctrl+C (elsewhere) and writes the
  selected text with both ends trimmed, which would strip the
  indentation of a first selected code line.
- There is no pointer select-all and no Escape handling.
  `set_local_selection` plus `copy_with` is the select-all seam.
- Any left press clears the selection unless it lands on an element
  marked `keep_text_selection`. Buttons suppress starting a new one.
- `with_rendered_element` keeps a participant registered while a cached
  view replays its frame. A participant that stops being rendered is
  dropped, and the selection is cleared if an endpoint was in it.

**Widgets built on it**

- `SelectableText` is one `StyledText` run: no links, and it repaints
  through `Window::refresh`.
- `TextView` (upstream's Markdown view) has selection, select-all, link
  click that stands down when text is selected, and a11y text runs. The
  a11y run builder and the triple-click and table-cell refinements are
  `pub(crate)`.
- The diff view is the model for a custom participant: one wrapper
  element collects the layouts of its children, calls `update_runs`
  once, and supplies its own copy text, SelectAll and Copy handlers.

**gpui**

- `KeyBinding::new` in gpui-fast does not accept `secondary-`: it panics.
- `InteractiveText::on_click` fires when press and release fall in the
  same link range, so dragging across part of a link also opens it.
- `StyledText` has no a11y node. `InteractiveText` is a `Label`. So
  today only paragraphs that contain links reach the a11y tree.

## 4. Interaction

| Gesture | Result |
|---|---|
| Drag | selects from press to pointer, across the blocks of the body pressed and never outside it; auto-scrolls at the edges |
| Double-click | word |
| Triple-click | logical line: a whole paragraph, heading or table cell; one line of a code block |
| Shift-click | extends the current selection, within its body |
| Cmd/Ctrl+C | copies the selection |
| Cmd/Ctrl+A | selects the whole body last pressed, never the page; no effect if no body has focus |
| Escape | in a body with selected text, clears it and nothing else; otherwise the key goes on up to the page |
| Press elsewhere | clears the selection |

- Pressing in a body focuses it (not a tab stop). Without this, a
  focused composer would keep receiving Cmd/Ctrl+C and Cmd/Ctrl+A.
- **One selection, one body.** A drag that starts in a body stays in it:
  over the next body, an author line or the diff, it adds nothing from
  there. A drag that starts on a diff line stays the diff's. A desktop app
  keeps its contexts apart, unlike a web page, so a copy never mixes one
  comment's text with another's or with code from the diff.
- Escape never closes or navigates a page, in a body or elsewhere. Passed
  up from a body, it dismisses what the page has open (0043 D7, 0022 §11)
  or does nothing.
- The pointer is an I-beam over body text and a hand over links.
- No context menu in this version (§10, Q2).

### Elements

- **Links** open only on a plain click: one click, no Shift, pointer
  moved less than a few pixels between press and release. Anything else
  selects. This replaces the bare `InteractiveText` rule.
- **Task-list markers** are read-only glyphs today and stay so. They are
  not selectable runs; their marker appears in the copied text.
- **Images** are already alt-text links (docs/0017) and copy as such.
- **Inline code** is part of its paragraph's run. Its tint paints over
  the selection, so it is the text colour at 6%: the selection shows
  through, which it does not through a surface colour such as `muted`.
- **Code blocks** select like any text, whitespace preserved.
- **Tables:** when both ends of a drag are in one cell, only that cell
  is selected. Otherwise the selection runs in reading order (left to
  right, then down). The clamp is needed because the geometric rule
  would otherwise pick up neighbouring cells of a wrapped row.

## 5. Clipboard text

Plain rendered text, composed from the `Block` tree. Not Markdown source.

| Element | Copied as |
|---|---|
| Paragraph, heading | text; soft break is a space, hard break a newline |
| Emphasis, strike, inline code | text without delimiters |
| Link, autolink, cross-reference | visible text, not the URL |
| Image | alt text |
| List item | `- ` or `N. ` prefix, two spaces of indent per level |
| Task item | `- [x] ` or `- [ ] ` |
| Code block, suggestion | exact selected text, no fences |
| Quote | its text, no `> ` (§10, Q3) |
| Alert | the label (`Warning`) as its own line, then the text |
| Table | cells joined by tab, rows by newline |
| Rule | nothing |

Separators: a blank line between blocks, a single
newline between list items and table rows. A list or task prefix is
added only when the selection includes the item's first character.
Leading whitespace is kept; trailing newlines are removed.

## 6. Architecture

### D1 — One participant per body (recommended)

A new module tree, `crates/modules/github/src/markdown/selection/`
(`markdown.rs` is already large, so nothing new goes into it beyond the
call sites):

- **`SelectableBody`**, a wrapper element around the rendered block
  tree. It owns the registration: one `TextSelectionHandle`. A body with
  no leaves gets neither wrapper nor handle registration.
- **Leaves.** Each text node becomes a small element around the existing
  `StyledText` / `InteractiveText`. At build time it hands the wrapper
  its text, its `TextLayout` handle, its separator, prefix and table
  cell. At paint it draws its selection quads (theme `selection` token)
  and then the text.
- **Preformatted leaves** (code blocks, suggestion code) are drawn as one
  `StyledText` per source line, cut as gpui cuts lines within one text,
  and report one run per line (§7). The leaf stays one: one plan entry,
  one a11y node, ranges in offsets of its whole text. No run holds a
  newline, so the wrapper tests each against the selection points by
  upstream's own rule for a character.
- **Paint order:** the wrapper calls `update_runs` once with every run,
  stores the ranges where leaves can read them, then paints its child.
  Quads therefore sit above code-block and table-header backgrounds and
  below glyphs.
- **Copy text:** `copy_with` calls a pure function over (leaf metadata,
  selected ranges). All of §5 lives there and needs no window.
- List markers and the alert label: markers are prefix metadata; the
  label is a leaf.
- `gpui_base` becomes a dependency of the github module (already a
  workspace dependency).

### D2 — State and actions

- Pages keep handles in `PageBodies`, which also holds the parsed
  bodies (docs/0017 D6), keyed by the comment's **node id**, not its list
  index (the newest-100 window shifts indices). A handle is replaced only
  when its body text changes, so a background refetch does not drop a
  selection. A body drawn before the page resyncs is parsed on the spot
  and is not selectable for that frame.
- Bodies are given no `document_order`. Only the body a selection started
  in reports text (D4), so the order in which bodies would join never
  matters.
- Each page handles `Copy` itself and writes `selected_text` without
  `Root`'s full trim, propagating when it is empty.
- The body has its own key context, `MarkdownBody`, for SelectAll and
  Escape. SelectAll is bound per platform, `cmd-a` on macOS and `ctrl-a`
  elsewhere, because `secondary-a` panics (§3).
- Escape is the body's own action: with
  `TextSelection::selected_text` empty it propagates, otherwise it clears
  the selection and stops. `has_selection` is not usable here, since a
  plain click on text already counts.

### D3 — Repaint (docs/0086 §3)

Each handle is subscribed once; the callback calls `cx.notify()` on the
page entity that draws the bodies. Select-all and Escape notify the same
way. No new `Window::refresh`, and neither `SelectableText` nor
`refresh_window_on_change` is used.

### D4 — Keeping a selection in its context

The window's selection is geometric and offers a drag to every participant
between its two ends, so confinement is done by the participants.

- **A body** reports selected ranges only when it holds the anchor and the
  press landed inside it. A press beside every participant, which the
  window hands to a neighbour, therefore selects nothing.
- **The diff** around the thread cards is upstream's participant. The
  window gives the moving end of a drag to the smallest participant under
  the pointer, and the diff drops its whole selection when that is not the
  diff itself. So the diff is wrapped in a press guard: while a press that
  started outside them is held, the cards' bodies register in a separate
  selection scope, where the drag cannot see them. They stay registered,
  because dropping a participant makes the window clear any selection it
  was an end of.
- Not covered: a Shift-click on a card clears a diff selection instead of
  extending it. The window picks the end point on the press itself, before
  the card can stand aside
  ([#978](https://github.com/noosxe/my-dashboard/issues/978)).

### Alternatives

| Option | Why not |
|---|---|
| Replace our renderer with `TextView` | Selection comes free, but it is another parser and renderer: it renders HTML and loads images (both excluded by docs/0017), and cross-reference autolinks, alerts and suggestion cards would have to be rebuilt as plugins and hooks |
| One `SelectableText` per run | No links; repaints by `Window::refresh`; blocks join with a bare `\n`, losing blank lines, tabs and list prefixes; one participant per node |
| `SelectableText` sharing a handle per body | Does not work: only the last element's text and bounds survive (§3) |
| Our own selection layer | Duplicates drag, multi-click, auto-scroll and scoping, and would fight the upstream layer already in `Root` |

## 7. Performance

- Parsing stays once per payload (docs/0017 D6).
- With no selection, `update_runs` does no per-character work. During
  one, runs wholly inside or outside the selected band are settled
  without a walk; only the runs holding an endpoint are walked character
  by character, with two `TextLayout::position_for_index` calls each, and
  each call scans the layout's lines from the first. A run therefore costs
  characters times lines, which is why preformatted text is one run per
  line (D1).
- A drag notifies the page on pointer moves, re-rendering it.
- **Measure before merge:** drag on the docs/0041 §10 PR-page workload
  and on a body with a 2,000-line code block. If main-thread time per
  frame is not acceptable, in this order: one run per code line; each
  body as its own entity so a drag re-renders only bodies.

### Measured

Main-thread CPU per drawn frame on the container's hardware renderer
(docs/0071 D10, integrated GPU). Builds at opt-level 3 with debug
assertions on, which the fixtures need. Each phase is 300 pointer events
about 30 ms apart; two rounds per cell, with the three builds taking
turns. The bar applied is one 60 Hz frame, 16.7 ms.

- `main`: 1f5bed3.
- One run per block: selection with a code block as a single text (93af72e).
- One run per line: selection as built.

| Page | Phase | `main` | One run per block | One run per line |
|---|---|---|---|---|
| Fixture PR #102 Conversation, 252 rows | drag | 9.5–9.7 ms | 10.7–11.2 ms | 10.9 ms |
| | scroll | 9.9–10.0 ms | 11.3 ms | 11.2–12.2 ms |
| A body that is one 2,000-line code block, drag at its top | drag | no frame drawn | **199–200 ms** | **4.2 ms** |
| | scroll | 2.8–2.9 ms | 3.0–3.1 ms | 4.1–4.2 ms |
| The same, drag at its end | drag | no frame drawn | **202–211 ms** | **4.0–4.1 ms** |
| | scroll | 2.8–2.9 ms | 3.0–3.8 ms | 3.9–4.1 ms |

- **Both workloads meet the bar.** The second remedy, bodies as their own
  entities, is not needed.
- **The PR page** costs 1.2 to 2 ms a frame more than on `main` whether or
  not a drag is under way (an animation keeps that page drawing): the price
  of the leaves, not of selecting.
- **The 2,000-line block** drags in 4 ms where one run took 200 ms. The
  price is paid on frames that select nothing: with 2,000 text elements to
  lay out, scrolling it takes about 4 ms a frame, up to about 1 ms more
  than as one text.
- A third round ran while the host was busy with other work. It raised
  every build's figures, `main`'s included, and is left out; its drag
  figures with one run per line were 5.3 and 6.2 ms.

## 8. Accessibility

- Every leaf gets an id and the `Label` role, so plain paragraphs,
  headings, code and cells reach screen readers, which they do not
  today.
- Selection works by keyboard only as whole-body select-all, and only
  after a press. Keyboard range selection and exposing the selected
  range to assistive technology are non-goals (§11).
- Leaf nodes change the `tree` dump: the PR and issue goldens are
  re-captured in the same PR, with `audit` and `tree --tab-stops`
  receipts showing no new tab stops.

## 9. Tests and receipts

**Pure unit tests:** every row of §5; partial selection at each end;
prefix only from the item start; nested lists; table cell clamp and
tab/newline joining; code indentation preserved; multi-byte text;
separators between bodies. For preformatted leaves: line offsets, joining
line ranges, and the newline test.

**`#[gpui::test]`:** drag across two blocks; a drag into the next body
copies only the first; double, triple and shift-click; one run per code
line, a drag across lines (an empty one included) and one inside a line;
drag over a link does not open it and a click does; Ctrl/Cmd+A and
Ctrl/Cmd+C with a composer previously focused; Escape clears a selection; a refetch with the
same body keeps the selection; a selection change re-renders the page
(retained mode); an empty preview has no selectable body.

**Files tab:** a drag from a diff line into a thread card keeps the diff's
selection and copies only diff lines; a drag from a card onto a diff line
copies only the card; select-all in a card takes the card, not the diff;
the diff's own selection and copy still work.

**Container receipts** (docs/0071). The bridge drives these (docs/0010
D13): a held-button `mouse move`, click-count and modifier flags, and
verbs that read and assert the window's selected text. Fixture PR #122 has
a description with every element of §5, a comment after it and a review
thread with a suggestion between diff lines.
`crates/debug/verify/body-selection.txt` is the drag-and-assert script.
With it go the goldens, `audit`, and critique frames of a selection over
code, a table, inline code and a link, in a light and a dark theme.

## 10. Questions, as settled

1. **Escape.** In a body with selected text, Escape clears it and stops
   there: that press closes nothing. With no selected text the key goes on
   up, where it can dismiss a confirm or picker but never close a page.
2. **Context menu.** Not in this version: keyboard copy first, the menu is
   deferred.
3. **Quotes.** Copied quote lines carry no `> `, to keep "rendered text"
   consistent.
4. **Cross-body selection.** Not allowed: a drag is confined to the body,
   or the diff, where it started (§4, D4). Upstream would allow it; a
   desktop app keeps its contexts apart.

## 11. Non-goals

Each gets a `deferred` issue before the implementation merges.

- Context menu (Copy, Copy link address).
- Copy as Markdown source.
- Copy buttons on code blocks or bodies.
- Selection outside Markdown bodies (titles, timeline rows, rail, check
  logs).
- Linux primary selection and middle-click paste.
- Keyboard range selection; exposing the selected range to assistive
  technology.
- Touch selection design.
- Keeping a selection after its thread card scrolls out of the
  virtualized Files list (it is cleared).
- Rectangular cell-range selection in tables.
- Word boundaries for scripts upstream does not classify (double-click
  selects a single character there).

## 12. Implementation plan

One issue after this doc merges, one PR, in this order: clipboard
composition and its tests; leaves and wrapper; page wiring (handles,
actions, notify); bridge additions; fixtures, receipts and the
measurement; docs/0017 amendment note.
