# 0088 — Dev and test isolation

- **Date:** 2026-12-01
- **Amends:** docs/0004 §4.1 and Q8 (root resolution), docs/0005 Q3
  (keychain in debug builds), docs/0010 D1 (the bridge in release
  builds), docs/0055 D3 (what a session shares with the host), docs/0068
  D8 (which app the MCP binary finds), docs/0081 §12.1 (fixture mode is
  no longer opt-in)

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
4. The installed app is a release build (the Nix `buildRustPackage`
   package, or one made by hand). Dev builds and tests have
   `debug_assertions` on. A release build behaves as today, with one
   deliberate exception: it no longer includes the debug bridge (D8).
5. Agents never build, run or test a release build. Only debug builds,
   which stay isolated.
6. A violation fails loudly in code where that is reasonable, and each
   guard has a test.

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

The Nix package runs `cargo build` at the repository root, where
`default-members` selects the app, and installs what it finds, so it ships
`my-dashboard` alone and not `dashboard-agent-mcp` (`flake.nix:110`). It
builds with default features, so the installed app includes `debug-tools`
and serves `debug.sock`. A bare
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
  Nix wrapper renames the installed binary, but a hand-built release app
  would share the name with a dev build.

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
| `dashboard-debug session start` (`session.rs:231`) | Sets `DASHBOARD_STATE_DIR`, own headless compositor | Without the fixture variable the app uses the **real keychain and real GitHub** (docs/0055 D3 shares the session bus on purpose). Network, `open_url`. `--binary` accepts any binary, the installed app included |
| Verification container (docs/0071) | Host files and keyring: only the repo is mounted, with its own D-Bus session | The network is open. Fixtures are still opt-in |

## 4. Decisions

### D1 — The build profile is the boundary

- **Release builds** (`debug_assertions` off) are the real app: keychain,
  OS folders, GitHub, exactly as today. That holds for the Nix package
  and for a release build that a person makes from the repo and runs by
  hand.
- **Debug builds** (`debug_assertions` on), every test included, are
  sealed: the guarded behaviour below.

The installed app is always a release build, and agents only ever build
debug ones (D8), so the profile separates them with nothing to configure
and nothing to lose in packaging. Alternatives considered:

- `cfg(test)` does not reach dependency crates.
- A cargo feature is switched on by `--all-features`.
- A marker set by the packaging and claimed by `main` could be lost, which
  would make the real app run on sample data. The profile cannot be lost.

The cost is that a release build made from a checkout is the real app. So
"agents never build, run or test a release build" is a rule backed by
guards (D8), not something the structure guarantees.

`dashboard-core` exposes `identity::is_sealed()`, backed by
`cfg!(debug_assertions)`, as the one place other crates ask. The three
existing test hooks, which key on `debug_assertions` today, call it: the
fixture directory (`github/src/fixture.rs:76`), the pinned clock
(`core/src/freshness.rs:114`) and the usage seed
(`github/src/lib.rs:154`). Resolution and the guards are pure functions
of an `Identity` argument (`Release` or `Sealed`), so the release arm is
testable from a debug build.

### D2 — Sealed roots: a per-process test root, a dev profile for binaries

A sealed process resolves `AppPaths` in this order:

1. `DASHBOARD_STATE_DIR`, if set and non-empty (as today), subject to D3.
2. Otherwise, if its `main` called `AppPaths::use_dev_profile()`: the OS
   folders named `my-dashboard-dev` instead of `my-dashboard`, runtime
   root included (with the same `<state>/runtime` fallback when
   `XDG_RUNTIME_DIR` is unset).
3. Otherwise: a fresh per-process root, mode 0700.

`use_dev_profile()` is the first statement of the `main` of the app,
`dashboard-debug` and `dashboard-agent-mcp`. It only chooses between the
dev profile and a test root; it has no effect in a release build, which
always resolves the OS folders. Tests never call it, so a test in any
crate gets its own root without opting in, and the 69 calls in §3.1
become safe without being edited. A binary that forgets the call gets a
fresh root on every launch, which is noticed at once and never reaches a
real folder. Detecting tests from the binary's location was rejected:
nothing about a path says whether it is a test. A test requires the call
in each `main`, and calling it after the roots have been read panics.

**The per-process root.** A test binary runs from `<target>/…/deps/`, so
the root is `<target>/test-roots/<pid>-<nonce>`. It follows
`CARGO_TARGET_DIR`, needs no `/tmp` and goes with `cargo clean`. A
process that does not run from `deps/` uses the system temp directory
(`TMPDIR`). The root is removed when the process exits, passing or
failing (an `atexit` handler). A killed or aborted process leaves it
behind, so creating a root also removes siblings older than a day.

**The dev profile** is for a person's manual debug runs. Agents use
`dashboard-debug session`, or a `DASHBOARD_STATE_DIR` of their own. That
part is a rule, not a guard: what it protects is dev state, never the real
app's.

The profile outlives branch switches, and branches can differ in database
schema. So a sealed build names the database after its migration chain,
`usage-<hash of the schema statements>.db`: a different schema starts a
fresh database instead of migrating, or misreading, another branch's. Old
files stay until deleted by hand. A release build keeps `usage.db`.

One profile, not one per checkout, so the CLI tools find a running dev
app without configuration.

### D3 — No sealed path may reach a real one

A sealed process computes where the real app's roots are (the release arm
of the same resolution, including both possible runtime roots) and
**panics** on a forbidden path, naming the variable or flag and the path.

- A resolved root, wherever it came from (`DASHBOARD_STATE_DIR`, the dev
  profile, the per-process root and so `TMPDIR`), must not equal a real
  root, lie inside one or contain one.
- Any other path taken from outside must not equal a real root or lie
  inside one:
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

The default directory is a compile-time path (`CARGO_MANIFEST_DIR`),
compiled only into debug builds. Release builds never read the variable
and embed no build path.

### D7 — Nothing opens on the host

URLs are opened through a `UrlOpener` global in `dashboard-core`. A sealed
process installs a recorder, which stores and logs the URL and calls
nothing; a release build installs the real opener, `App::open_url`. With
no global set, the helper behaves as the identity says. Tests assert on
the recorder (the assertions in
`github/src/markdown/selection/body/tests.rs` move to it), and debug
receipts assert on the log line.

Library widgets that open links themselves (gpui-component's `Link` and
link menu items) bypass the opener. Nothing here uses them today; D9 keeps
it that way.

File dialogs stay: they need a person to choose a file. Export writes go
through D3's check.

### D8 — Release builds, the bridge and agents

**No debug bridge in release builds.** `debug-tools` is a default cargo
feature that does not depend on the profile, so the installed app serves
`debug.sock` today. The calls in `crates/app/src/main.rs` (`:113-131`,
`:314`) change from `cfg(feature = "debug-tools")` to
`cfg(all(feature = "debug-tools", debug_assertions))`. Why the code gate
and not only the flake: a flake setting protects the package and leaves a
hand-built release serving the bridge. The flake also builds with
`buildNoDefaultFeatures`, so the package does not compile the bridge at
all, and its install check fails if the packaged binary contains
`debug.sock`. The agent bridge (`agent.sock`) stays: it is a product
feature (docs/0068 D1).

**The package ships the MCP binary.** `cargoBuildHook` runs `cargo build`
at the repository root, where `default-members` selects the app, and the
install hook copies the executables it finds, so the package holds
`my-dashboard` alone. The flake adds `--package dashboard-agent` to
`cargoBuildFlags` so that `dashboard-agent-mcp` is built, in release, and
installed beside it. Debug builds from a checkout can no longer reach the
installed app (D3), so this is how a person's MCP client does. The
install check requires both binaries. If the MCP binary needs the
libraries the app wrapper provides, it is wrapped the same way; that is
checked at implementation.

**Agents never build, run or test a release build.** Only debug builds,
which stay sealed. The rule goes in `AGENTS.md` now. The guards:

- Every debug build embeds the string `my-dashboard-debug-build` in a
  `#[used]` static that exists only when `debug_assertions` is on.
  `dashboard-debug session start --binary` reads the file **before**
  launching it and refuses one that lacks it: a release binary, or the
  Nix wrapper script. The CLI assembles the string at run time so that a
  binary linking the CLI code does not carry it by accident.
- A release `dashboard-debug` exits with a message: it has no bridge to
  talk to.
- `scripts/verify.sh` refuses `--release` and `--profile release` anywhere
  in its arguments. A release build inside the container cannot reach
  host files, but the rule applies there for simplicity.
- `cargo test --release` does not compile: each crate root carries
  `#[cfg(all(test, not(debug_assertions)))] compile_error!(…)`, naming
  this doc. A downstream package that turns `doCheck` on has to check in a
  debug profile; the flake keeps it off.
- CI's `cargo check --workspace --release` stays. It only compiles.

What these do not do: nothing in the app can tell who started a release
build, and a shell can still run `cargo run --release`. That is the rule.

**Performance measurements** by agents use the dev profile with
`CARGO_PROFILE_DEV_OPT_LEVEL=3`, which keeps `debug_assertions` on.

**The bridge finds its own app on the accessibility bus by process id**,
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

A test in `dashboard-core` scans `crates/` for `"HOME"` and `XDG_*_HOME`
outside an explicit allow list, for `use_dev_profile` in each `main`, for
the `compile_error!` in each crate root and for every
`dashboard_debug::start` under the combined cfg of D8.

## 5. Guards and their tests

No test reads or writes a real app folder. Resolution and the D3 check are
tested as pure functions over made-up OS folders; only the symlink and
cleanup tests need to create files. The guards are debug-build behaviour,
and agents never run a release build, so release-only behaviour is checked
by compilation (CI) and by the package's install checks.

Tests in one binary share the per-process root, so assertions that depend
on order, such as "the cache is empty", behave as they do today.

| Guard | Test that proves it |
|---|---|
| D1 identity | A test in a dependency crate sees `is_sealed()`. The three hooks answer when sealed |
| D1 release arm | With `Identity::Release`, resolution matches today's `resolve` on Linux and macOS, with and without the override and the runtime directory |
| D2 test root | In `dashboard-module-github`, `AppPaths::init()` with no variable resolves under `test-roots`. A child test process's root is gone after it exits |
| D2 dev profile | Resolution yields `my-dashboard-dev` for all five roots, and `<state>/runtime` with `XDG_RUNTIME_DIR` unset |
| D2 call order | `use_dev_profile()` after `AppPaths::init()` panics |
| D2 database name | A changed schema statement changes the sealed file name; release stays `usage.db` |
| D3 roots | Each real root, a child, a parent, a symlink to one and a `TMPDIR` inside one panic; `my-dashboard-dev` passes; macOS ignores case |
| D3 external paths | Each input listed in D3 refuses a real path |
| D4 keychain | `KeyringTokenStore::load` panics before any keyring call |
| D5 network | `UreqClient::new` panics; the gpui client refuses a request |
| D6 fixtures | With no variable the module reports the fixture viewer; `signed-out` reports signed out |
| D7 browser | Opening a URL lands in the recorder |
| D8 bridge | The scan test finds every start under the combined cfg; the package install check finds no `debug.sock` and finds both binaries; CI's release check compiles |
| D8 session | `session start --binary` refuses, before spawning, a file without the debug marker |
| D8 release tests | The scan test finds the `compile_error!` in each crate root; `verify.sh` rejects `--release` (a shell test) |
| D9 lints | `#[expect]` at the wrapping sites; the scan test fails on a planted string |

## 6. Open questions

None. The questions of earlier drafts are decided: the profile is the
identity (D1), the MCP binary is packaged (D8) and the installed app loses
the debug bridge on purpose (D8, requirement 4).

## 7. Non-goals

- **A live dev build against real GitHub** needs its own design. A release
  build made from the repo covers a person's need to run against real
  data; agents never use one.
- Sandboxing agent processes at OS level (files, sockets, network). Nothing
  stops a shell from running a release build.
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

1. **Folders, keychain and GitHub for debug builds** (D1–D4, the
   `UreqClient` part of D5, the `signed-out` mode of D6): the identity
   helper and the hooks, dev profile, per-process roots and their cleanup,
   database name, the path check on resolved roots, the keychain and
   `UreqClient` panics, and the `compile_error!` against release tests. A
   sealed process with no fixture directory is signed out; goldens that
   show it are re-captured. This ends the incident. Image fetches and
   `open_url` remain until steps 3 and 4.
2. **Release builds and the bridge** (D8): the bridge gate, the flake
   (no default features, the MCP binary, install checks), the debug
   marker with the session check, the release `dashboard-debug` refusal,
   the `verify.sh` guard.
3. **Network and fixtures** (the rest of D5 and D6): the refusing gpui
   client, fixtures by default, the receipts and docs/0071 recipes.
4. **Outward effects and tooling** (D7, D3's external inputs, the
   process-id match).
5. **Lints and rules** (D9): `clippy.toml`, the scan test, `AGENTS.md`
   (replacing the interim rule), the README development section.

Documents to bring up to date in those PRs, beyond the pointers added with
this one: docs/0004 §4.1 listing, docs/0005 §8–§9, docs/0010 §3 and D1
(discovery, the bridge in release builds), docs/0068 D1, docs/0071 §4
recipes and D10 (the profile for measurements), docs/0081 §12.1, README
("Development", the macOS signing paragraph).
