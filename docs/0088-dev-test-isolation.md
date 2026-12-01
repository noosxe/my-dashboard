# 0088 — Dev and test isolation

- **Date:** 2026-12-01
- **Amends:** docs/0004 §4.1 and Q8 (root resolution), docs/0005 Q3
  (keychain in dev builds), docs/0055 D3 (what a session shares with the
  host), docs/0068 D8 (which app the MCP binary finds), docs/0081 §12.1
  (fixture mode is no longer opt-in)

## 1. Problem

A host `cargo test` run wrote fixture data into the installed app's real
cache. Test rigs in `crates/modules/github` build
`GithubCache::new(AppPaths::init())`, and with `DASHBOARD_STATE_DIR`
unset that is `$XDG_CACHE_HOME/my-dashboard/github`. The tests replaced
`last-known/notifications.json`, `snapshot-v3.json` and `etags.json`,
and the running installed app announced a fixture notification (repo
`o/r`, subject `t`) as a toast. It happened on at least four days.

Nothing stops this today: isolation is one environment variable that a
caller has to remember. The same default reaches further than the cache
(§3).

## 2. Requirements

1. Nothing in a dev or test process reads or writes the installed app's
   files: config, data (`usage.db`, drafts), state, cache, logs, or its
   runtime sockets and tokens (`agent.sock`, `debug.sock`).
2. Nothing an agent runs (tests, dev runs, debug sessions, receipts)
   uses the keychain, a real login, GitHub or another third-party
   network service. Everything runs on mock or fixture data.
3. Dev state starts fresh. Nothing is migrated or copied from the
   installed folders.
4. The installed app is the Nix `buildRustPackage` release build. Dev
   builds and tests have `debug_assertions` on. The installed app's
   behaviour does not change.
5. A violation fails loudly in code, and each guard has a test.

**Threat model.** The guards stop accidents by this project's own code
and tooling. They are not a sandbox: a process with a shell as the same
user can read any file and open any socket without going through this
code (§7).

## 3. Audit

Line numbers are at `3105460`.

### 3.1 Storage roots

`AppPaths::init()` (`crates/core/src/paths.rs:36`) resolves the real OS
folders unless `DASHBOARD_STATE_DIR` is set (`:39`, `:45-107`). That
includes the runtime root, `$XDG_RUNTIME_DIR/my-dashboard` (`:89`). The
answer is the same for the installed app, a dev run, a test binary and
the CLI tools.

| Caller | What it reaches with the variable unset |
|---|---|
| `crates/app/src/main.rs:109` | A `cargo run` uses the installed settings, shell state, logs (`:119`) and `usage.db` (`:164`). It runs this branch's schema migrations on that database. `app_db.rs:1006` has a `debug_assert` that a debug build older than the database's schema would trip |
| `crates/modules/github/src/lib.rs:182`, `:186` | Installed GitHub cache and drafts |
| Tests in `crates/modules/github` | 69 `GithubCache::new(AppPaths::init())` calls in 19 test files (the largest: `pr_page.rs` 27, `page.rs` 17, `issue_page.rs` 5). Other tests use `GithubCache::at_tmp`. Drafts are safe: rigs use `DraftStore::at_tmp` |
| Tests in `crates/core`: `shell.rs` (7 calls), `shell/leave/tests.rs` (1) | Pass the roots to a fake module that ignores them. Harmless today |
| `crates/core/src/settings.rs:668` | Prints the themes path. Display only |
| `crates/debug/src/server.rs:31` | A dev run removes the socket at the installed path, binds its own and overwrites the token (`:25-65`) |
| `crates/agent/src/server.rs:41` | The same for `agent.sock` and its token (`:105-120`) |
| `crates/debug/src/bin/dashboard-debug/main.rs:158`, `:180` | Without `--session`, the CLI attaches to the installed app |
| `crates/agent/src/bin/dashboard-agent-mcp.rs:68` | Without `--runtime-dir`, the MCP binary reads the installed token and connects |

The Nix package builds with default features (`flake.nix:110`), so the
installed app includes `debug-tools` and serves `debug.sock`. A bare
`dashboard-debug click …` from a checkout therefore drives the signed-in
installed app, including controls that write to GitHub. `app.quit`
closes it.

### 3.2 Other home and XDG lookups

- `crates/debug/src/panel.rs:76` reads
  `$HOME/.config/dashboard/panel-judges.json`. This is the judge panel's
  own config, not an installed app file.
- `crates/debug/src/session.rs:24` puts sessions under
  `$XDG_RUNTIME_DIR/dashboard-debug`.
- `crates/debug/src/bin/dashboard-debug/receipts.rs:225` and
  `session.rs:130` read `XDG_RUNTIME_DIR` to find the compositor.
  `receipts.rs:225` falls back to a hard-coded `/run/user/1000`.
- `crates/debug/src/a11y.rs:197` takes `current_exe`'s file name and
  matches the first app of that name on the accessibility bus
  (`:207-232`), so the bridge identifies its own app by name only. The
  Nix wrapper renames the installed binary; an unwrapped installed binary
  would share the name with a dev build.
- No crate has a `build.rs` yet.

### 3.3 Keychain

- `crates/modules/github/src/auth.rs:29` names one service,
  `com.noosxe.my-dashboard`, for every build. `entry()` (`:387`) is used
  by `save`, `load` and `delete` (`:365`, `:371`, `:379`).
- `crates/modules/github/src/lib.rs:166` selects `KeyringTokenStore`
  whenever `DASHBOARD_GITHUB_FIXTURE` is unset.

So an ordinary `cargo run` signs in as the installed app. Refresh tokens
are single-use (docs/0011), so a dev run that refreshes rotates the pair
and can sign the installed app out. Sign out in a dev run deletes the
installed app's credential. On macOS, `.cargo/sign-and-run` signs dev
binaries so that the keychain keeps trusting them.

### 3.4 Network and other outward effects

| Path | Reaches |
|---|---|
| `UreqClient` (`github/src/http.rs:93`, chosen at `lib.rs:179`) | `api.github.com` REST and GraphQL, `github.com/login/*` (`auth.rs:22-23`, `api.rs:12`, `gql.rs:27`) |
| gpui's HTTP client (`crates/app/src/main.rs:94`) | Any image URL, avatars above all. **Fixture mode does not replace it.** The committed fixtures use `avatars.invalid`, so they fetch nothing, but another fixture directory can name real hosts |
| `cx.open_url` (links, "Open on GitHub", `app/src/menu.rs:131`, `core/src/settings.rs:743`, device sign-in at `github/src/service.rs:6740`) | The host browser, signed in as the user. The pinned Linux backend runs a system opener or the desktop portal, so a headless debug session reaches it too |
| Clipboard writes (`github/src/commit_row.rs:256`, `files.rs:1805`, `commits.rs:234`, `page.rs:4582` and others) | The host clipboard |
| File dialogs (`favicon/src/page.rs:570`, `:597`, `:685`) and export (`favicon/src/export.rs:190`) | Any folder, including the installed ones, if a path is chosen or typed |
| D-Bus (`debug/src/a11y.rs:138-157`) | The host session bus: `ScreenReaderEnabled` |
| `curl` in `debug/src/panel.rs:83` | Loopback by construction: the base URL is `http://127.0.0.1:<port>` (`:207`) and `panel-judges.json` sets only the port. A proxy variable is not explicitly bypassed |

The favicon module has no network client. Tests use scripted
transports, and gpui's test context has a fake HTTP client and records
`open_url` instead of opening anything.

### 3.5 What existing isolation covers

| Mechanism | Covers | Does not cover |
|---|---|---|
| `DASHBOARD_STATE_DIR` | All five roots | Anything when unset; keychain; network |
| Fixture mode (docs/0081 §12.1) | The GitHub module's transport and token store | It is opt-in, and release builds ignore it. Images, `open_url`, storage roots |
| `dashboard-debug session start` (`session.rs:231`) | Sets `DASHBOARD_STATE_DIR`, own headless compositor | Without the fixture variable the app uses the **real keychain and real GitHub** (docs/0055 D3 shares the session bus on purpose). Network, `open_url`. `--binary` accepts the installed app |
| Verification container (docs/0071) | Host files and keyring: only the repo is mounted, with its own D-Bus session | The network is open. Fixtures are still opt-in |

## 4. Decisions

### D1 — Every build is sealed unless packaging says otherwise

One build identity, decided in `dashboard-core`, with two values:

- **Installed:** behaves exactly as today.
- **Sealed:** the guarded behaviour below.

A process is installed only if **both** hold:

1. It was built with `MY_DASHBOARD_BUILD=installed` in the build
   environment. A new `build.rs` in `dashboard-core` turns that into a cfg
   (`rerun-if-env-changed`, `rustc-check-cfg`), and `compile_error!`
   rejects it together with `debug_assertions`.
2. Its `main` called `identity::claim_binary()` first thing.

Everything else is sealed: every debug build, every release build made by
hand or in CI, and every test, including tests of an installed-cfg build.
`flake.nix` sets the variable in the package derivation, which also
covers the modules, the overlay and `nix profile`.

Why not the obvious alternatives:

- `cfg(debug_assertions)` leaves `cargo test --release` and
  `cargo run --release` pointed at the installed folders.
- `cfg(test)` does not reach dependency crates.
- A cargo feature is switched on by `--all-features`.

The second condition covers a downstream package that turns `doCheck` on:
its tests inherit the build variable, but no test calls `claim_binary`,
so they run sealed. No test-harness detection is needed.

Other crates ask `identity::is_sealed()`; they never test a cfg of their
own. The three existing test hooks, which `debug_assertions` gates today,
move to it: the fixture directory (`github/src/fixture.rs:76`), the pinned
clock (`core/src/freshness.rs:114`) and the usage seed
(`github/src/lib.rs:154`). There is then one meaning of "not the real
app". The installed app reads none of them, as today; a sealed release
build, for example for a measurement, reads all of them.

**A lost marker degrades the real app.** The default is chosen so that the
mistake never touches real data, but it has a cost: an app meant to be
installed and built without the variable, or whose `main` lost the claim,
runs sealed. It starts from an empty dev profile, cannot sign in and
raises no real notifications. Mitigations:

- Every sealed app says so: the window title ends in `(sealed)` and the
  title bar carries a `Sealed build` label.
- Each binary embeds a marker (D8). The Nix derivation's install check
  requires `installed`, and the macOS scripts that build installed apps
  check their output the same way.
- A test requires the claim to be the first statement of each `main`.

The install check does not cover a downstream `overrideAttrs` that
replaces the check along with the variable, or `cargo install`. Those
rely on the visible label.

### D2 — Sealed roots: a per-process test root, a dev profile for binaries

A sealed process resolves `AppPaths` in this order:

1. `DASHBOARD_STATE_DIR`, if set and non-empty (as today), subject to D3.
2. Otherwise, if `main` claimed the binary: the OS folders named
   `my-dashboard-dev` instead of `my-dashboard`, runtime root included
   (with the same `<state>/runtime` fallback when `XDG_RUNTIME_DIR` is
   unset).
3. Otherwise: a fresh per-process root, mode 0700.

Tests never claim, so a test in any crate gets its own root without
opting in, and the 69 calls in §3.1 become safe without being edited.
Claiming after the identity or the roots have been read panics, so a
process cannot change profile half way.

**The per-process root.** A test binary runs from `<target>/…/deps/`, so
the root is `<target>/test-roots/<pid>-<nonce>`. It follows
`CARGO_TARGET_DIR`, needs no `/tmp` and goes with `cargo clean`. A
process that does not run from `deps/` uses the system temp directory
(`TMPDIR`). The root is removed when the process exits, passing or
failing (an `atexit` handler). A killed or aborted process leaves it
behind, so creating a root also removes siblings older than a day.

**The dev profile** is for a person's manual dev runs. Agents use
`dashboard-debug session`, or a `DASHBOARD_STATE_DIR` of their own. That
part is a rule, not a guard: what it protects is dev state, never the
installed app's.

The profile outlives branch switches, and branches can differ in database
schema. So a sealed build names the database after its migration chain,
`usage-<hash of the schema statements>.db`: a different schema starts a
fresh database instead of migrating, or misreading, another branch's. Old
files stay until deleted by hand. The installed app keeps `usage.db`.

One profile, not one per checkout, so the CLI tools find a running dev
app without configuration.

### D3 — No sealed path may reach an installed one

A sealed process computes where the installed app's roots are (the
installed arm of the same resolution, including both possible runtime
roots) and **panics** on a forbidden path, naming the variable or flag and
the path.

- A resolved root, wherever it came from (`DASHBOARD_STATE_DIR`, the dev
  profile, the per-process root and so `TMPDIR`), must not equal an
  installed root, lie inside one or contain one.
- Any other path taken from outside must not equal an installed root or
  lie inside one:
  - `DASHBOARD_GITHUB_FIXTURE` (read);
  - `dashboard-agent-mcp --runtime-dir`, and the socket and token
    `dashboard-debug` is about to connect to;
  - the debug-session directory, which holds a session's state and logs;
  - the judge panel's `--judges` file, its default
    `$HOME/.config/dashboard/panel-judges.json`, and its `--out`
    directory (default `.pi/panel` under the working directory);
  - the favicon export directory.

Paths are compared by components after resolving symlinks in the part
that exists, so `my-dashboard-dev` does not match `my-dashboard`. On
macOS the comparison ignores case.

Root resolution and the check are pure functions of an `Identity`, a
platform, the OS folders (the values `dirs` returns, gathered in one
struct), the runtime directory variable and the override. `dirs` stays the
source of truth in a running app, and both arms and both platforms are
testable on any machine.

### D4 — No keychain

A sealed build never creates a keyring entry. The GitHub module gets an
in-memory token store, and `auth::entry()` panics in a sealed process
before it touches the OS service. A separate keychain service for dev
builds was rejected: requirement 2 excludes the keychain, not one entry in
it.

### D5 — No real network

- The GitHub module never builds `UreqClient` in a sealed process, and
  `UreqClient::new` panics there.
- The app installs a refusing HTTP client for gpui instead of
  `ReqwestClient`. Every request fails and logs its host: at debug level
  for the reserved `.invalid` names the fixtures use, as an error for
  anything else. Receipts assert that no such error was logged.
- The judge panel stays: its endpoint is loopback by construction (§3.4).
  It also passes `curl --noproxy 127.0.0.1`. What `llama-server` does with
  the arguments in `panel-judges.json` is that program's behaviour.

### D6 — Fixtures by default

In a sealed process the GitHub module always runs offline:

| `DASHBOARD_GITHUB_FIXTURE` | Result |
|---|---|
| unset or empty | The committed fixtures of the checkout the binary was built from (`crates/debug/verify/fixtures/github`). A missing directory answers every request 404 |
| a directory | That directory, as today. Fixture mode only reads it; recorded writes stay in memory |
| `signed-out` | An empty in-memory token store and a transport that refuses everything, for the signed-out and connect surfaces |

The default directory is a compile-time path
(`CARGO_MANIFEST_DIR`). It lives in `dashboard-core` behind
`cfg(not(installed_build))`, so an installed binary never embeds a build
path. The installed app never reads the variable, as today.

### D7 — Nothing opens on the host

URLs are opened through a `UrlOpener` global in `dashboard-core`. A sealed
process installs a recorder, which stores and logs the URL and calls
nothing; the installed app installs the real opener, `App::open_url`. With
no global set, the helper behaves as the identity says. Tests assert on
the recorder (the assertions in
`github/src/markdown/selection/body/tests.rs` move to it), and debug
receipts assert on the log line.

Library widgets that open links themselves (gpui-component's `Link` and
link menu items) bypass the opener. Nothing here uses them today; D9 keeps
it that way.

File dialogs stay: they need a person to choose a file. Export writes go
through D3's check.

### D8 — Tooling

- Each binary embeds exactly one marker,
  `my-dashboard-identity:<installed|sealed>`, for its build cfg, in a
  `#[used]` static so that LTO and stripping keep it.
- `dashboard-debug session start` reads the file named by `--binary`
  **before** launching it and refuses it unless it carries the `sealed`
  marker and not the `installed` one. The CLI assembles the strings it
  searches for at run time, so that no binary linking the bridge contains
  the other variant's marker. The installed app's Nix wrapper is a shell
  script with no marker, so it is refused.
- `dashboard-debug` and `dashboard-agent-mcp` built from a checkout find
  the dev app. They can no longer reach the installed app, by default or by
  flag (D3).
- The bridge finds its own app on the accessibility bus by process id,
  not by executable name alone.

### D9 — Lints keep new code inside the guards

`clippy.toml` gains these `disallowed_methods`, checked against the pinned
crates (`dirs` 7.0.0, `keyring` 3.6.3, `ureq` 2.12.1, the pinned
`reqwest_client` and gpui):

| Wraps | Paths |
|---|---|
| Folders | `dirs::{home_dir, cache_dir, config_dir, config_local_dir, data_dir, data_local_dir, preference_dir, runtime_dir, state_dir}`, `std::env::home_dir` |
| Keychain | `keyring::Entry::{new, new_with_target, new_with_credential}` |
| HTTP | `ureq::{agent, builder, request, request_url, get, head, patch, post, put, delete}`, `ureq::Agent::new`, `ureq::AgentBuilder::new`, `reqwest_client::ReqwestClient::{new, user_agent, proxy_and_user_agent}` |
| Browser and host | `gpui::App::{open_url, reveal_path, open_with_system}`, `gpui_component::link::Link::new`, `gpui_component::menu::PopupMenu::{link, link_with_disabled, link_with_icon}`, `gpui_component::menu::PopupMenuItem::link` |

How clippy 1.98 treats these paths, checked with a dependency-free probe
workspace:

- A path through a public re-export (the shape of `gpui::App`) lints
  calls in dependent packages.
- A package that does not depend on the crate gets no warning, so CI's
  `-D warnings` is unaffected.
- A mistyped path into a dependency prints a configuration warning that
  does **not** fail the build, and a path into an unknown crate is silent.

So each allowed wrapping site uses
`#[expect(clippy::disallowed_methods)]`, which fails the gate if its entry
stops matching. For entries with no wrapping site, the PR that adds them
plants a call once and shows the lint firing. The `gpui_component` paths
are verified that way at implementation.

A test in `dashboard-core` scans `crates/` for `"HOME"`, `XDG_*_HOME` and
`claim_binary` outside an explicit allow list.

## 5. Guards and their tests

No test reads or writes a real app folder. Resolution and the D3 check are
tested as pure functions over made-up OS folders; only the symlink and
cleanup tests need to create files.

Tests in one binary share the per-process root, so assertions that depend
on order, such as "the cache is empty", behave as they do today.

| Guard | Test that proves it |
|---|---|
| D1 identity | A test in a dependency crate sees `sealed`. An unclaimed process is sealed whatever the build cfg. CI's existing `cargo check --workspace --release` job (`ci-jobs.yml:386`) is modified to also check with the marker, so installed-only code compiles. The Nix install check requires `installed` |
| D1 installed arm | With `Identity::Installed`, resolution matches today's `resolve` on Linux and macOS, with and without the override and the runtime directory |
| D1 hooks | The three test hooks answer when sealed and not when installed |
| D1 label, claim | A sealed shell renders the `Sealed build` label; the scan test requires the claim in each `main` |
| D2 test root | In `dashboard-module-github`, `AppPaths::init()` with no variable resolves under `test-roots`. A child test process's root is gone after it exits |
| D2 dev profile | Resolution yields `my-dashboard-dev` for all five roots, and `<state>/runtime` with `XDG_RUNTIME_DIR` unset |
| D2 claim order | `claim_binary()` after `AppPaths::init()` panics |
| D2 database name | A changed schema statement changes the sealed file name; installed stays `usage.db` |
| D3 roots | Each installed root, a child, a parent, a symlink to one and a `TMPDIR` inside one panic; `my-dashboard-dev` passes; macOS ignores case |
| D3 external paths | Each input listed in D3 refuses an installed path |
| D4 keychain | `KeyringTokenStore::load` panics before any keyring call |
| D5 network | `UreqClient::new` panics; the gpui client refuses a request |
| D6 fixtures | With no variable the module reports the fixture viewer; `signed-out` reports signed out |
| D7 browser | Opening a URL lands in the recorder |
| D8 session | `session start --binary` refuses, before spawning, a file with no marker, with the `installed` marker, or with both |
| D9 lints | `#[expect]` at the wrapping sites; the scan test fails on a planted string |

## 6. Open questions

**Q1. Mark the installed build, or treat every non-debug build as
installed?** *Recommendation:* mark it (D1). Requirement 4 holds either
way for the Nix package; only the marker also protects release-profile
runs.

**Q2. Which builds outside Nix count as installed?**
`scripts/macos-app.sh` and `scripts/macos-package.sh` produce release
apps that people install. *Recommendation:* both set the marker, except
`macos-app.sh --dev`, which stays sealed. A plain
`cargo build --release` is sealed, and the README's non-Nix instructions
say how to set the marker.

**Q3. How does an MCP client reach the installed app?** The package ships
only `my-dashboard`, so today the MCP binary comes from a checkout, and D3
stops that binary from reaching the installed app. *Recommendation:* the
Nix package also installs `dashboard-agent-mcp`, built with the marker.

**Q4. Should the installed app keep the debug bridge?** It lets any
process of the same user drive a signed-in app. *Recommendation:* build
the package without `debug-tools`. This changes the installed app, which
requirement 4 rules out for this design, so it gets its own issue and
decision.

## 7. Non-goals

- **A live dev build against real GitHub** needs its own design. Until
  then no build from a checkout can reach real data, so human testing of a
  change happens on fixtures, and real data is seen only in the installed
  app.
- Sandboxing agent processes at OS level (files, sockets, network).
- Cutting the network of the verification container or CI as a second line
  of defence. Builds still download dependencies.
- Isolating the host session bus for dev runs: `ScreenReaderEnabled`, the
  desktop portal, file dialogs and the clipboard.
- A distinct app id or icon for dev windows.
- Two dev runs without a session sharing the dev profile and its sockets.
- Giving each test rig its own cache root.
- Removing dev databases left by other schemas.
- Repairing an installed cache that already holds fixture data. The cache
  is re-derivable, so deleting it by hand is safe.

## 8. Implementation plan

One issue and one PR each, in this order. Each carries its tests (§5) and
doc updates.

1. **Identity, storage, keychain and GitHub** (D1–D4, the `UreqClient`
   part of D5, the `signed-out` mode of D6): `build.rs`, `identity` and the
   claim, test hooks moved, dev profile, per-process roots and their
   cleanup, database name, path check on the resolved roots, the visible
   label, the marker in `flake.nix` and the macOS scripts, the install
   check, the CI job change. A sealed process with no fixture directory is
   signed out. Goldens that show the label or the signed-out state are
   re-captured. This ends the incident and closes the keychain and GitHub
   paths; image fetches and `open_url` remain until the next two steps.
2. **Network and fixtures** (the rest of D5 and D6): the refusing gpui
   client, fixtures by default, the receipts and docs/0071 recipes.
3. **Outward effects and tooling** (D7, D8, D3's external inputs): the
   opener, the marker and session check, CLI and MCP checks, the bridge's
   process-id match.
4. **Lints and rules** (D9): `clippy.toml`, the scan test, `AGENTS.md`
   (replacing the interim rule), the README development section.

Documents to bring up to date in those PRs, beyond the pointers added with
this one: docs/0004 §4.1 listing, docs/0005 §8–§9, docs/0010 §3
(discovery), docs/0071 §4 recipes, docs/0081 §12.1, README
("Development", the macOS signing paragraph).
