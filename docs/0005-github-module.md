# 0005 — GitHub Module (Notifications, Repositories, Pull Requests)

- **Date:** 2026-08-29
- **Depends on:** 0003 (module contract, navigator), 0004 (paths, persistence
  primitives), 0002 (shell chrome, D7-as-superseded decoration rule)


> **Amended by 0007 (PR-era note):** the REST fetching model described in
> §3.3, §7 and parts of §5 is superseded by the GraphQL global snapshot
>(docs/0007): user/orgs/repos/PR-walk/selected-PR fetches moved to one
> GraphQL query; notifications stay REST (no GraphQL API upstream);
> auth (§3.1–§3.2), UI specification (§6) and the degradation matrix are
> unchanged. 0007 is the authority for the fetching model; this doc
> remains the authority for everything else.

> **Amended by 0011 (token lifecycle):** the token-lifecycle parts of
> §3.1/Q5 (single long-lived access token) and Q9's "401 → reconnect"
> semantics are superseded by docs/0011: the keychain holds one JSON
> credential document (access + single-use refresh token + expiry),
> expiring tokens are refreshed proactively on the tick loop and
> reactively on 401, and only a spent or failed refresh lands in the
> reconnect state. 0011 is the authority for the token lifecycle; this
> doc remains the authority for everything else.
## 1. Summary

The first real data module, and the first consumer of everything 0003/0004
built. v1 ships:

- **Auth**: GitHub OAuth App **device flow**, token stored in the **OS
  keychain** (policy: any token material lives in keychains, never in
  files). Client ID is public and committed, exactly like `gh` CLI.
- **Home card**: counts only — unread notifications + total open PRs across
  the user's repos.
- **Module page** (specified layout): two columns. Left = fixed-ish
  width, org dropdown (default: the user's personal account) with the repo
  list for the selected org below it, independently scrollable, selectable.
  Right = nothing until a repo is selected; then repo name + description as
  two text rows on top, and a content area of `GroupBox`es per category —
  v1: one **Open PRs** GroupBox and one **repo-scoped Notifications**
  GroupBox. Right column independently scrollable.

## 2. Goals / Non-goals

**Goals (v1)**

1. Connect flow end-to-end on Hyprland (browser handshake, keychain token).
2. Org/repo browsing for the authenticated user (personal + orgs).
3. Open PR list per repo; unread-notification list per repo.
4. Home card with live counts.
5. [DG]-complete states: loading / empty / error / disconnected.

**Non-goals (v1, recorded for later docs)**

- CI/check-run status per PR (one extra call per PR — deferred).
- Mark-as-read / notification actions; issues; releases; GraphQL migration;
  multi-account; GitHub Enterprise.
- Fine-grained least-privilege (impossible: notifications API excludes
  GitHub App / fine-grained tokens — see §3.1).

## 3. Verified upstream facts

Sources fetched and indexed 2026-08-29: docs.github.com *Authorizing OAuth
apps* (device flow), *Scopes for OAuth apps*, *REST API endpoints for
notifications*, *Rate limits for the REST API*. Pinned gpui-component
`1081d2b2`, zed `8cfa848c`.

### 3.1 Auth — device flow (OAuth App)

- Registration: **OAuth App** (not GitHub App). Verified blocker: *"This
  endpoint does not work with GitHub App user access tokens, GitHub App
  installation access tokens, or fine-grained personal access tokens"* —
  both `/notifications` and repo-scoped notifications. Notifications force
  the OAuth App path.
- Device flow must be **enabled** in the app settings (off by default).
  The OAuth App `my-dashboard` is registered with device flow.
- **Client ID (public, committed): `Ov23lisWKGYvlnBf2OY3`**. No client
  secret exists in this flow (verified: *"The `client_secret` is not needed
  for the device flow"*).
- `POST https://github.com/login/device/code` (`client_id`, `scope`) →
  `device_code`, `user_code` (8 chars, `XXXX-XXXX`),
  `verification_uri=https://github.com/login/device`, `interval=5`,
  `expires_in=900`.
- Poll `POST https://github.com/login/oauth/access_token` (`client_id`,
  `device_code`,
  `grant_type=urn:ietf:params:oauth:grant-type:device_code`) no faster than
  `interval`. Errors: `authorization_pending` (keep polling),
  `slow_down` (+5 s to interval, response carries the new interval),
  `expired_token` (15 min — restart), `access_denied` (user cancelled).
  Success → `access_token` (form-encoded body).
- 50 code submissions/hour cap per app (irrelevant at personal scale).

### 3.2 Scopes

Requested at authorization time (not at registration — OAuth Apps have no
permission UI): **`repo read:org notifications`** (space-delimited).
`repo` grants full read/write on public **and private** repos — coarse, but
it is the only way to a notifications-capable token. Documented in the
consent screen the user approves.

### 3.3 API surface (REST v3, `api.github.com`, `Accept: application/vnd.github+json`)

| Purpose | Endpoint |
| --- | --- |
| Identity | `GET /user` |
| Orgs | `GET /user/orgs` |
| Repos (personal **and** orgs, one endpoint) | `GET /user/repos?sort=pushed&per_page=100` (+ `page`) — filter client-side by `owner.login` for the selected org |
| Open PRs | `GET /repos/{owner}/{repo}/pulls?state=open&per_page=100` (+ `page`) |
| Notifications (global) | `GET /notifications?per_page=100` |
| Notifications (repo) | `GET /repos/{owner}/{repo}/notifications?per_page=100` |

- Pagination: `page`/`per_page` (max 100). Follow until a short page.
- Rate limit: 5,000 req/h (personal budget; OAuth app tokens spend it).
  Every response carries `x-ratelimit-limit/remaining/reset` — parse and
  surface in error states.
- Responses carry `ETag`; re-sending `If-None-Match` yields `304` with an
  empty body. We use this to keep polling cheap. (Whether 304s also skip
  rate-limit accounting will be verified empirically at implementation by
  logging `x-ratelimit-used` deltas; the design does not depend on it.)

### 3.4 UI capabilities at pinned rev (gpui-component `1081d2b2`, gpui `8cfa848c`)

- `Select<D: SearchableListDelegate>` — the org dropdown.
- `GroupBox` — the per-category panels.
- `List` + `ListDelegate` (virtualized, loading/separator states) — repo
  list; PR/notification rows are plain `v_flex` rows (small n per repo).
- `scrollable` (crates/ui/src/scroll) — the two independent scroll areas.
- `Badge`, `Avatar`, `Spinner`, `Skeleton`, `Button` — row furniture and
  [DG] states.
- `cx.open_url(&str)` exists (gpui `app.rs:1493`) — opens the verification
  URL and PR/notification links. *(Amended by docs/0088 D7: links go
  through `dashboard_core::url_opener::open_url`, which opens the host
  browser in a release build and records the URL in a debug build; the
  `cx.open_url` mentions in this and other docs mean that helper.)*
- **No GitHub icon** in the bundled icon set at this rev — the app bundles
  its own GitHub-mark SVG via its asset source. *(Post-merge: core grew
  `ModuleIcon::Custom` asset-path icons, so the mark now renders in the
  sidebar too — same bundled SVG.)*

## 4. Design decisions

Small-Q format as 0004; Q1–Q4 were pre-approved in review conversation,
Q5–Q10 stand per the silence rule on merge.

- **Q1 — App type: OAuth App.** Notifications endpoints exclude GitHub Apps
  and fine-grained PATs (§3.1). The OAuth App is registered with
  device flow.
- **Q2 — Scopes: `repo read:org notifications`.** Coarseness accepted
  knowingly (§3.2).
- **Q3 — Token storage: OS keychain via `keyring` v3.** Service
  `com.noosxe.my-dashboard`, account `github`. Linux backend: prefer the
  zbus-based Secret Service backend (pure Rust; `zbus` already in the
  lockfile) over libdbus-based ones — exact feature names verified at
  implementation; NixOS has no system libdbus in the devshell by default.
  macOS: `apple-native` (Security.framework already in the lockfile). If no
  Secret Service is reachable on a Linux box: **designed error state**
  ("no keyring service available — start gnome-keyring or an compatible
  agent"), **no file fallback** (policy: tokens never in files).
  *Amended by docs/0088 D4: only release builds use the keychain. A
  debug build or test never creates a keyring entry: `auth::entry()`
  panics there before it touches the OS service, and the module runs on
  an in-memory token store (see §8–§9).*
- **Q4 — HTTP client: `ureq` 2.x** (sync, rustls 0.23 — same major already
  in the lockfile). Called exclusively on `cx.background_executor`; no
  async runtime in the app. `serde`/`serde_json` for payloads (in tree).
  Client injectable via a small `Http` trait so unit tests stub it.
- **Q5 — Token lifecycle:** token read from keychain at module init (lazy,
  once); held inside the client only — never cloned into entities, state
  files, or logs (Authorization headers redacted in any tracing). Sign-out
  = delete keychain entry + drop in-memory token + clear caches; fetches
  already in flight when the user signs out land afterwards but their
  results are dropped at the top of `apply` — they must not repopulate
  state or recreate the just-deleted cache dir (only `Connected` and
  `TokenRejected` sessions accept results; the latter because that user
  is still signed in with a rejected credential, #168). A revoked
  token surfaces as the reconnect state (§6.4), never a raw error dialog.
- **Q6 — Caching:** transient API data is **not** user data → lives under
  the **cache root** (`AppPaths.cache`, 0004): `github/etags.json` (URL →
  ETag) and `github/last-known/` (payload snapshots for the ETag-backed
  kinds — global and per-repo notifications; the GraphQL kinds have no
  conditional path and are never stored). Reuses
  `store::load_json/save_json_atomic` (quarantine on corruption, atomic
  writes). A background refresh that answers **304 re-applies the
  last-known payload to memory** (#84): `etags.json` survives the restart
  but memory does not, so without this a fresh session showed empty
  notification lists until the ETag actually changed. With it, the first
  poll after boot paints the cached generation — no skeleton flash for
  returning users; a warm session re-applies the same generation (a
  no-op).
- **Q7 — Polling cadence (recommendation, amended at implementation):**
  the first beat runs immediately at open; afterwards notifications 60 s;
  PRs of the *selected* repo on selection + 60 s while selected; full repo
  walk (open PR counts for the card) every 5 min using ETags; orgs+repos
  on connect and every 10 min; manual **Refresh** button on card and page.
  Bootstrap (open with a token, or fresh connect) additionally walks PR
  counts over the known repo list — deferred one tick when the list is
  still empty — so the home card shows fresh counts within ~60 s of open.
  All timers follow the tick-loop pattern: state writes end with the §3.12
  unfocused-refresh call (`window_handle.update(... refresh())`).
  *Amended by 0086: state writes end in `cx.notify()` instead; the 10 s
  tick no longer repaints the window.*
- **Q8 — Unfocused window:** 0003 §3.12 pattern is mandatory here (the
  card counts tick while the dashboard is unfocused — the exact scenario
  that bit us with the clock).
- **Q9 — Rate-limit/HTTP errors [DG]:** `401` → reconnect state (token
  revoked); `403` with `x-ratelimit-remaining: 0` → "rate limited until
  {reset}" banner, polling paused until reset, no request storm; network
  errors → inline error + Retry in the affected surface, stderr log,
  stale last-known data stays visible (degrade, don't blank).
- **Q10 — Personal account in the org dropdown:** `GET /user`'s login is
  prepended as the first entry (requirement: personal is the
  default selection), orgs follow in API order.

## 5. Architecture

```
crates/modules/github/
├── Cargo.toml      # deps: dashboard-core, gpui, gpui-component, ureq, keyring, serde, serde_json
└── src/
    ├── lib.rs      # Module impl; init(nav, window, paths, cx) contract v2
    ├── auth.rs     # device flow state machine + keyring get/set/delete
    ├── http.rs     # Http trait + UreqClient (auth header, ETag, rate-limit parse, pagination)
    ├── api.rs      # serde payload structs (§7), endpoint builders
    ├── service.rs  # GithubState entity: caches, poll loops, refresh signals
    ├── card.rs     # home card view (counts)
    └── page.rs     # module page (two-column layout)
```

- `service.rs` owns all state; views are pure observers (`cx.observe`).
  Background fetches: `cx.background_spawn` → send results via entity
  `update` (main thread), then the §3.12 refresh call.
- Boot: init seeds from last-known cache (Q6) and starts poll loops only if
  a token exists; otherwise the module renders the disconnected state.
- No new core crates; `keyring`/`ureq` stay module-local. Core's
  `store`/`paths` are reused as-is.

## 6. UI specification

### 6.1 Home card

> **Amended by 0012:** the connected card gained a third count row,
> `Open Issues {k}` (`k` = Σ open issue `totalCount`s — same semantics as
> the PR row; 0012 D2 is the authority). The disconnected pitch mentions
> issues.

- Normal: GitHub mark, `Notifications {n}` row, `Open PRs {m}` row
  (`m` = Σ open PRs across cached repos, capped at the first 100 repos —
  recorded limitation), `Open Issues {k}` row (same sum semantics).
  Click → navigate to the GitHub page.
- Disconnected: one-line pitch + **Connect GitHub** button.
- Loading (first ever run): `Skeleton` rows. Error: inline message + Retry.

### 6.2 Connect flow (shared by card + page)

Dialog-style panel: shows `user_code` (large, monospace) with a copy
button, **Open github.com/login/device** button (`cx.open_url`, auto-fired
once), and a `Spinner` while polling. Terminal states get their own copy:
`access_denied` ("cancelled — try again"), `expired_token` ("code expired —
restart"), keychain-unavailable (Q3), network error + Retry. Success melts
into the normal page.

### 6.3 Module page (specified)

> **Amended by 0009 (PR-era note):** the shipped org dropdown and repo
> list were hand-rolled (inline popover + eager div rows), not the
> `Select`/`List` from §3.4. 0009 replaces both with those official
> components, search-enabled, and is the authority for the left column's
> componentry; this section remains the layout authority.
>
> **Amended by 0012:** an `Open Issues` GroupBox sits between Open PRs and
> Notifications (0012 D3/D4 is the authority): title counts rendered rows,
> rows mirror PR rows minus the `Draft` badge, first 100 by `UPDATED_AT
> DESC`, empty state "No open issues".

```
┌──────────────┬────────────────────────────────────────────┐
│ [Org ▾]      │  owner/repo                    (row 1)     │
│──────────────│  description (muted)           (row 2)     │
│ ▸ repo A     │────────────────────────────────────────────│
│ ▸ repo B     │ ┌ GroupBox: Open PRs (N) ──────────────── ┐│
│ ▸ repo C     │ │ [Draft] title  #123  @author   2h ago  ││
│   …          │ │ …                                       ││
│  (scrolls)   │ └────────────────────────────────────────┘│
│              │ ┌ GroupBox: Open Issues (N) ───────────── ┐│
│              │ │ title  #9  @author   2h ago            ││
│              │ └────────────────────────────────────────┘│
│              │ ┌ GroupBox: Notifications (N) ─────────── ┐│
│              │ │ …                                       ││
│              │ └────────────────────────────────────────┘│
│              │              (column scrolls)              │
└──────────────┴────────────────────────────────────────────┘
```

- Left: fixed 280 px, `Select` for orgs, `List` of repos below (name +
  private badge), independently scrollable; selection persists in memory
  for the session (not persisted to state dir — navigation, not settings).
- Right: empty state (centered, muted: "Select a repository") until a repo
  is chosen; then the two header rows exactly as above and GroupBoxes.
  Right column scrolls independently (header scrolls with content — it is
  part of the column).
- PR row: `[Draft]` badge when `draft`, title (medium weight), `#number`
  (muted), `Avatar` + author login, right-aligned relative age
  (`updated_at`). Row hover highlight; click → `cx.open_url(html_url)`.
  **Amended (0016 stage 1):** the PR row click now opens the in-app PR
  detail page; the browser hand-off moved to that page's header ↗ button.
  Issue rows keep the browser hand-off. **Amended (0016 stage 2):** the
  page is also the write surface — comment/review submission, description
  editing, and merge/close all happen in-app (docs/0016 §6.2). **Amended
  (0016 stage 3):** the page's Commits and Checks tabs are live — the commit
  list and the checks list (with per-check state and details links) render
  in-app from the detail query (docs/0016 §6.3). **Amended (0016 stage
  4):** the Files changed tab is live too — per-file cards with parsed
  diffs render in-app from a lazy REST fetch of
  `GET /repos/{o}/{r}/pulls/{n}/files` (docs/0016 §6.3 D8).
- Issue row (0012): same treatment as the PR row minus the `[Draft]` badge —
  title (medium weight), `#number` (muted), `Avatar` + author login,
  relative age; hover highlight; click → `cx.open_url(url)`.
- Notification row: subject title, type badge (`pr`/`issue`/…), age. Read
  state v1: list shows unread (`all=false` default) — count and list share
  one source of truth.

### 6.4 States matrix ([DG] — every surface)

| Surface | Loading | Empty | Error |
| --- | --- | --- | --- |
| Card | Skeleton | disconnected pitch + Connect | inline + Retry |
| Org dropdown | Spinner in place | Connect prompt | inline + Retry |
| Repo list | Skeleton rows | "No repositories in {org}" | inline + Retry |
| Right column | — | "Select a repository" | — |
| PR GroupBox | Skeleton rows | "No open PRs" | inline + Retry |
| Notifications GroupBox | Skeleton rows | "No unread notifications" | inline + Retry |
| Auth | code + spinner | — | terminal-state copy (§6.2) |

## 7. Data shapes (serde, minimal fields)

```rust
struct Org        { login: String, avatar_url: String, description: Option<String> }
struct Repo       { id: u64, name: String, full_name: String,
                    owner: Owner, description: Option<String>,
                    private: bool, pushed_at: Option<String> }
struct Owner      { login: String, avatar_url: String }
struct PullRequest{ id: u64, number: u64, title: String, draft: bool,
                    user: Owner, updated_at: String, html_url: String }
struct Notification{ id: String, subject: Subject,
                     repository: RepoRef, updated_at: String, unread: bool }
struct Subject    { title: String, r#type: String, url: String }
struct RepoRef    { full_name: String }
```

Unknown fields ignored (serde default) — forward compatible. GitHub payloads are snake_case (`avatar_url`, `html_url`) — no rename attributes needed; only `subject.type` is renamed (Rust keyword).

## 8. Testing

- **Gate quirk:** clippy on `--all-targets` needs `RUST_MIN_STACK=67108864`
  (the page's gpui builder trees overflow clippy's default stack), and
  `lib.rs` carries `#![recursion_limit = "4096"]` for the same reason.
  The page's two pure-function tests live in `service.rs`'s test module:
  a rustc quirk (recursion error while expanding `#[test]`) triggers when
  they sit in the same file as the deep builder types.

- **Unit (mocked `Http`):** device-flow state machine (pending/slow_down/
  expired/denied/success), pagination follow (short-page stop), ETag
  round-trip + 304 handling, rate-limit header parsing + pause-until-reset,
  payload parsing (fixtures captured from real responses, token-free),
  org grouping incl. personal-account-first ordering.
- **Keychain:** unit tests use keyring's mock credential store; real
  Secret Service covered by human checks. A debug build cannot reach
  either: `KeyringTokenStore` panics before any keyring call, which a
  test pins (docs/0088 D4). A sealed process with no fixture variable
  serves the committed fixtures, signed in with a fake token.
  `DASHBOARD_GITHUB_FIXTURE=signed-out` gives an empty in-memory token
  store and a transport that refuses every request (docs/0088 D6). The human checks above that need the real
  keychain or network run in a release build, by a person.
- **Human checks (Hyprland):** connect end-to-end; `secret-tool
  lookup service com.noosxe.my-dashboard` shows the token; card counts vs
  github.com; repo browsing; PR list matches the repo's open tab; PR click
  opens browser; unfocused card updates (clock regression: does the tick
  survive?); kill keychain agent → designed error, no crash; revoke token
  on github.com → reconnect state; sign-out wipes keychain + caches.

## 9. Security notes

- Token: keychain only (Q3/Q5); HTTPS to `api.github.com`/`github.com`
  only (rustls verification on; no custom certs). Neither is reachable
  from a debug build: `UreqClient::new` panics there and the module never
  builds it (docs/0088 D5).
- Cache payloads contain no secrets (public metadata + ETags).
- Device flow has no secret to leak; the user_code is single-use,
  15-minute, entropy owned by GitHub.
- Logs redact `Authorization` unconditionally (helper wrapper, not
  discipline).

## 10. Open issues / limitations (accepted for v1)

1. `repo` scope is read/write and covers private repos — coarser than
   ideal; impossible to avoid while notifications are required (§3.1).
2. Card PR total caps at the first 100 repos (pagination walk stops there;
   logged when hit).
3. Notification counts cap at 100 (`per_page` max) — counts ≥ 100 display
   as `100+`.
4. Whether 304s skip rate-limit accounting — verify empirically at
   implementation (§3.3); design works either way.
5. No keyring on a Linux box is a hard stop (designed error), per the
   tokens-in-keychains-only policy.
