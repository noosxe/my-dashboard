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
| `crates/app/src/main.rs:109` | A `cargo run` uses the installed settings, shell state, logs (`:119`) and `usage.db` (`:164`). It runs this branch's schema migrations on that database |
| `crates/modules/github/src/lib.rs:182`, `:186` | Installed GitHub cache and drafts |
| Tests in `crates/modules/github` | 68 `GithubCache::new(AppPaths::init())` calls in 18 test files (the largest: `pr_page.rs` 27, `page.rs` 17, `issue_page.rs` 5). Other tests use `GithubCache::at_tmp`. Drafts are safe: rigs use `DraftStore::at_tmp` |
| `crates/core/src/shell.rs` tests (7 calls) | Pass the roots to a fake module that ignores them. Harmless today |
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
| File dialogs (`favicon/src/page.rs:570`, `:597`, `:685`) and export (`favicon/src/export.rs:190`) | Any folder, including the installed ones, if a path is chosen or typed |
| D-Bus (`debug/src/a11y.rs:138-157`) | The host session bus: `ScreenReaderEnabled` |
| `curl` in `debug/src/panel.rs:83` | A local `llama-server` on `127.0.0.1` only |

The favicon module has no network client. Tests use scripted
transports, and gpui's test context has a fake HTTP client and records
`open_url` instead of opening anything.

### 3.5 What existing isolation covers

| Mechanism | Covers | Does not cover |
|---|---|---|
| `DASHBOARD_STATE_DIR` | All five roots | Anything when unset; keychain; network |
| Fixture mode (docs/0081 §12.1) | The GitHub module's transport and token store | It is opt-in. Images, `open_url`, storage roots |
| `dashboard-debug session start` (`session.rs:231`) | Sets `DASHBOARD_STATE_DIR`, own headless compositor | Without the fixture variable the app uses the **real keychain and real GitHub** (docs/0055 D3 shares the session bus on purpose). Network, `open_url`. `--binary` accepts the installed app |
| Verification container (docs/0071) | Host files and keyring: only the repo is mounted, with its own D-Bus session | The network is open. Fixtures are still opt-in |

## 4. Decisions

### D1 — Every build is sealed unless packaging says otherwise

One build identity, decided in `dashboard-core`:

- **Installed:** built with `MY_DASHBOARD_BUILD=installed` in the build
  environment. Behaves exactly as today.
- **Sealed:** everything else. This includes every debug build, every
  test, and release builds made by hand or in CI.

A `build.rs` in `dashboard-core` turns the variable into a cfg
(`rerun-if-env-changed`, `rustc-check-cfg`), and
`compile_error!` rejects it together with `debug_assertions`. Other
crates ask `dashboard_core::identity`; they never test a cfg of their
own. `flake.nix` sets the variable in the package derivation, which also
covers the modules, the overlay and `nix profile`.

Why not the obvious alternatives:

- `cfg(debug_assertions)` leaves `cargo test --release` and
  `cargo run --release` pointed at the installed folders.
- `cfg(test)` does not reach dependency crates.
- A cargo feature is switched on by `--all-features`.

The default is the safe one: forgetting the marker yields a build that
shows sample data, never one that touches real data. The derivation
checks its own output so that it cannot lose the marker silently: each
binary embeds `my-dashboard-identity:<installed|sealed>`, and an install
check requires `installed`.

### D2 — Sealed roots: temporary by default, a dev profile for binaries

A sealed process resolves `AppPaths` in this order:

1. `DASHBOARD_STATE_DIR`, if set and non-empty (as today), subject to D3.
2. Otherwise, if its `main` asked for the dev profile
   (`AppPaths::init_dev_profile()`): the OS folders named
   `my-dashboard-dev` instead of `my-dashboard`, runtime root included.
3. Otherwise: a fresh per-process root,
   `<temp>/my-dashboard-test-<pid>-<nonce>`, mode 0700.

Only the app, `dashboard-debug` and `dashboard-agent-mcp` call
`init_dev_profile`, first thing in `main`. Tests never do, so a test in
any crate gets a temporary root without opting in, and the 68 calls in
§3.1 become safe without being edited. Dev runs keep their state between
launches, in a profile that starts empty.

One persistent profile, not one per checkout, so the CLI tools find a
running dev app without configuration. Parallel work uses
`dashboard-debug session`, which already has its own roots.

### D3 — No sealed path may overlap an installed one

A sealed process computes where the installed app's roots would be (the
same function the installed build uses, including both possible runtime
roots) and **panics** if any resolved root equals one, lies inside one or
contains one. Paths are compared by components after resolving symlinks
in the part that exists, so `my-dashboard-dev` does not match
`my-dashboard`. The message names the variable and the path.

The same check is one public function, used wherever a path arrives from
outside `AppPaths`:

- `dashboard-agent-mcp --runtime-dir`;
- the socket and token `dashboard-debug` is about to connect to;
- the favicon export directory.

### D4 — No keychain

A sealed build never creates a keyring entry. The GitHub module always
gets an in-memory token store, and `auth::entry()` panics in a sealed
build before it touches the OS service. A separate keychain service for
dev builds was rejected: requirement 2 excludes the keychain, not one
entry in it.

### D5 — No real network

- The GitHub module never builds `UreqClient` in a sealed build, and
  `UreqClient::new` panics there.
- The app installs a refusing HTTP client for gpui instead of
  `ReqwestClient`. Every request fails and logs its host: at debug level
  for the reserved `.invalid` names the fixtures use, as an error for
  anything else. Receipts assert that no such error was logged.
- Loopback is not restricted. Today only the judge panel uses it.

### D6 — Fixtures by default

In a sealed build the GitHub module always runs in fixture mode:

| `DASHBOARD_GITHUB_FIXTURE` | Result |
|---|---|
| unset or empty | The committed fixtures of the checkout the binary was built from (`crates/debug/verify/fixtures/github`, located at compile time). A missing directory answers every request 404 |
| a directory | That directory, as today |
| `signed-out` | An empty in-memory token store and a transport that refuses everything, for the signed-out and connect surfaces |

The installed build never reads the variable, as today. Receipts that
capture signed-out surfaces (the `audit.txt` walk) set `signed-out`;
where their goldens differ, they are re-captured.

### D7 — Nothing opens on the host

All `open_url` calls go through one helper in `dashboard-core`. In a
sealed build it records and logs the URL and passes it to gpui only
under the test platform, so existing assertions on the opened URL keep
working. The implementation verifies how to tell the two apart in the
pinned gpui; if it cannot, the helper records the URL and tests assert on
the record. Debug receipts assert on the log line.

File dialogs stay: they need a person to choose a file. Export writes go
through D3's check.

### D8 — Tooling

- `dashboard-debug session start` reads the binary for the identity
  marker **before** launching it and refuses anything not marked
  `sealed`. The installed app, whose Nix wrapper script has no marker, is
  refused.
- `dashboard-debug` and `dashboard-agent-mcp` built from a checkout find
  the dev app. They can no longer reach the installed app, by default or
  by flag (D3).

### D9 — Lints keep new code inside the guards

`clippy.toml` `disallowed_methods`, allowed only at the one wrapping
site each: `dirs::{config_dir,data_local_dir,state_dir,cache_dir,home_dir}`,
`std::env::home_dir`, `keyring::Entry::new`, the `ureq` and
`ReqwestClient` constructors, `gpui::App::open_url`. A test in
`dashboard-core` scans `crates/` for `"HOME"`, `XDG_*_HOME` and
`init_dev_profile` outside an explicit allow list.

## 5. Guards and their tests

No test below reads or writes a real folder: path logic is tested as
pure functions over a made-up environment.

| Guard | Test that proves it |
|---|---|
| D1 identity | A test in a dependency crate sees `sealed`. CI adds a `cargo check --release` with the marker, so installed-only code compiles. The Nix install check requires `installed` |
| D2 test roots | In `dashboard-module-github`, `AppPaths::init()` with no variable resolves under the temp directory |
| D2 dev profile | Pure resolution yields `my-dashboard-dev` for all five roots |
| D3 overlap | Each installed root, a child, a parent and a symlink to one panic; `my-dashboard-dev` passes |
| D3 external paths | The MCP binary and the CLI refuse an installed runtime directory |
| D4 keychain | `KeyringTokenStore::load` panics before any keyring call |
| D5 network | `UreqClient::new` panics; the gpui client refuses a request |
| D6 fixtures | With no variable the module reports the fixture viewer; `signed-out` reports signed out |
| D7 browser | The helper records the URL and nothing is opened |
| D8 session | `session start --binary` on a file without the marker fails before spawning |
| D9 lints | The scan test fails on a planted string; clippy already runs with zero warnings |

## 6. Open questions

**Q1. May a person still run a dev build against real GitHub?** Some
changes are human-tested against real data, and D4–D6 end that for
sealed builds.
*Recommendation:* yes, as a third identity chosen at build time,
`MY_DASHBOARD_BUILD=live`. It uses the dev profile (D2), real GitHub and
no keychain: the token is held in memory only, so every launch needs a
device sign-in that a person approves in a browser. That keeps it out of
agent reach, because no stored login exists for another process to
reuse. A live build starts neither the debug bridge nor the agent bridge,
so nothing can drive it, tests in it stay sealed, and `session start`
refuses it. Before building this, check GitHub's limit on tokens per
user and application, so that repeated sign-ins cannot revoke the
installed app's token.

**Q2. Mark the installed build, or treat every non-debug build as
installed?** *Recommendation:* mark it (D1). Requirement 4 holds either
way for the Nix package; only the marker also protects release-profile
runs.

**Q3. Which builds outside Nix count as installed?**
`scripts/macos-app.sh` and `scripts/macos-package.sh` produce release
apps that people install. *Recommendation:* both set the marker, except
`macos-app.sh --dev`, which stays sealed. A plain
`cargo build --release` is sealed, and the README's non-Nix instructions
say how to set the marker.

**Q4. How does an MCP client reach the installed app?** The package
ships only `my-dashboard`, so today the MCP binary comes from a checkout,
and D3 stops that binary from reaching the installed app.
*Recommendation:* the Nix package also installs `dashboard-agent-mcp`,
built with the marker.

**Q5. Should the installed app keep the debug bridge?** It lets any
process of the same user drive a signed-in app. *Recommendation:* build
the package without `debug-tools`. This changes the installed app, which
requirement 4 rules out for this design, so it is a separate decision.

## 7. Non-goals

- Sandboxing agent processes at OS level (files, sockets, network).
- Cutting the network of the verification container or CI as a second
  line of defence. Builds still download dependencies.
- Isolating the host session bus for dev runs: `ScreenReaderEnabled`,
  the desktop portal, file dialogs and the clipboard.
- A distinct app id, title or icon for dev windows.
- Two dev runs without a session sharing the dev profile and its sockets.
- Giving each test rig its own cache root. Rigs in one test binary still
  share the per-process root, as they share one folder today.
- Removing temporary test roots.
- Repairing an installed cache that already holds fixture data. The cache
  is re-derivable, so deleting it by hand is safe.

## 8. Implementation plan

One issue and one PR each, in this order. Each carries its tests (§5)
and doc updates.

1. **Identity and storage roots** (D1–D3): `build.rs`, `identity`,
   dev profile, test roots, overlap check; the marker in `flake.nix` and
   the macOS scripts; the install check and the CI release check. This
   alone ends the incident.
2. **Keychain, network, fixtures** (D4–D6): including the receipts and
   goldens that need `signed-out`, and the docs/0071 recipes.
3. **Outward effects and tooling** (D7, D8, the D3 call sites): the
   `open_url` helper, export check, session marker check, CLI and MCP
   checks.
4. **Lints and rules** (D9): `clippy.toml`, scan test, `AGENTS.md`
   (replacing the interim rule), README development section.
5. **Live builds** (Q1), only if accepted.

Documents to bring up to date in those PRs, beyond the pointers added
with this one: docs/0004 §4.1 listing, docs/0005 §8–§9, docs/0010 §3
(discovery), docs/0071 §4 recipes, docs/0081 §12.1, README
("Development", the macOS signing paragraph).
