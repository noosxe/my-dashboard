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

The raw-text fallback in `body_card` behaves the same way. The
notification page draws metadata only, with no Markdown body, so there
is nothing to do there; its hand-off lands on the PR or issue page.
Text editors already select and copy.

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

- `InteractiveText::on_click` fires when press and release fall in the
  same link range, so dragging across part of a link also opens it.
- `StyledText` has no a11y node. `InteractiveText` is a `Label`. So
  today only paragraphs that contain links reach the a11y tree.

## 4. Interaction

| Gesture | Result |
|---|---|
| Drag | selects from press to pointer, across blocks and across bodies; auto-scrolls at the edges |
| Double-click | word |
| Triple-click | logical line: a whole paragraph, heading or table cell; one line of a code block |
| Shift-click | extends the current selection |
| Cmd/Ctrl+C | copies the selection |
| Cmd/Ctrl+A | selects the whole body last pressed, never the page; no effect if no body has focus |
| Escape | with selected text, clears it; otherwise does what it does today |
| Press elsewhere | clears the selection |

- Pressing in a body focuses it (not a tab stop). Without this, a
  focused composer would keep receiving Cmd/Ctrl+C and Cmd/Ctrl+A.
- A selection across bodies copies body text only: no author names, no
  timestamps.
- The pointer is an I-beam over body text and a hand over links.
- No context menu in this version (§10, Q2).

### Elements

- **Links** open only on a plain click: one click, no Shift, pointer
  moved less than a few pixels between press and release. Anything else
  selects. This replaces the bare `InteractiveText` rule.
- **Task-list markers** are read-only glyphs today and stay so. They are
  not selectable runs; their marker appears in the copied text.
- **Images** are already alt-text links (docs/0017) and copy as such.
- **Inline code** is part of its paragraph's run. Its tint stays
  translucent so the selection shows through.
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

Separators: a blank line between blocks and between bodies, a single
newline between list items and table rows. A list or task prefix is
added only when the selection includes the item's first character.
Leading whitespace is kept; trailing newlines are removed.

## 6. Architecture

### D1 — One participant per body (recommended)

A new module tree, `crates/modules/github/src/markdown/selection/`
(`markdown.rs` is already large, so nothing new goes into it beyond the
call sites):

- **`SelectableBody`**, a wrapper element around the rendered block
  tree. It owns the registration: one `TextSelectionHandle`, one
  `document_order`.
- **Leaves.** Each text node becomes a small element around the existing
  `StyledText` / `InteractiveText`. At build time it hands the wrapper
  its text, its `TextLayout` handle, its separator, prefix and table
  cell. At paint it draws its selection quads (theme `selection` token)
  and then the text.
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

- Pages keep handles in a map next to the Markdown cache, keyed by the
  comment's **node id**, not its list index (the newest-100 window shifts
  indices). A handle is replaced only when its body text changes, so a
  background refetch does not drop a selection.
- `document_order` follows the on-screen order of the bodies. It must be
  set: with the default, bodies would join in no defined order.
- Each page handles `Copy` itself and writes `selected_text` without
  `Root`'s full trim, propagating when it is empty.
- The body has its own key context for SelectAll (`secondary-a`).
- Escape: each page's dismiss handler first checks
  `TextSelection::selected_text`; if it is not empty, it clears the
  selection and stops. `has_selection` is not usable here, since a plain
  click on text already counts.

### D3 — Repaint (docs/0086 §3)

Each handle is subscribed once; the callback calls `cx.notify()` on the
page entity that draws the bodies. Select-all and Escape notify the same
way. No new `Window::refresh`, and neither `SelectableText` nor
`refresh_window_on_change` is used.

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
  by character. A very large code block is one run, so it is the worst
  case.
- A drag notifies the page on pointer moves, re-rendering it.
- **Measure before merge:** drag on the docs/0041 §10 PR-page workload
  and on a body with a 2,000-line code block. If main-thread time per
  frame is not acceptable, in this order: one run per code line; each
  body as its own entity so a drag re-renders only bodies.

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
separators between bodies.

**`#[gpui::test]`:** drag across two blocks and across two bodies;
double, triple and shift-click; drag over a link does not open it and a
click does; Ctrl/Cmd+A and Ctrl/Cmd+C with a composer previously
focused; Escape clears before dismissing; a refetch with the same body
keeps the selection; a selection change re-renders the page (retained
mode).

**Files tab:** a drag that starts on a diff line and ends in a thread
card, and the reverse, copies both in screen order; the diff's own
selection and copy still work.

**Container receipts** (docs/0071). The bridge cannot do this yet and is
extended in the implementation PR:

- `mouse move` reports no pressed button, which ends a selection drag;
  it needs a held-button option.
- The CLI needs click-count and modifier flags (the protocol has them).
- A verb that returns the window's selected text, so receipts can assert
  it.

The synthetic fixtures get one body with every element of §5. Receipts:
a drag-and-assert script, goldens, `audit`, and critique frames of a
selection over code, a table, inline code and a link, in a light and a
dark theme.

## 10. Open questions

Each has a recommendation that holds unless changed in review.

1. **Escape order.** Should Escape clear a selection before closing the
   page? *Recommended: yes*, matching "Escape closes the topmost thing
   first". The cost is a second press to leave.
2. **Context menu.** Is right-click → Copy needed in the first version?
   *Recommended: no*; keyboard copy first, menu filed as deferred.
3. **Quotes.** Should copied quote lines carry `> `? *Recommended: no*,
   to keep "rendered text" consistent.
4. **Cross-body selection.** Allow it (upstream's behaviour), or confine
   a drag to one body? *Recommended: allow.* Confining it means
   filtering the other participants by hand.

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
