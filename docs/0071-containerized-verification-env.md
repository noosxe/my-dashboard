# 0071 — Containerized verification environment

*Formalizes the ad-hoc Docker recipe used for the docs/0065 receipts in PR
#523 into a committed, reproducible environment: `docker/Dockerfile`,
`docker/entrypoint.sh` and `scripts/verify.sh`.*

> **Amended 2026-12-31** (D2, D6, D7, D10): `scripts/verify.sh` runs on
> Docker or Podman. "Container" below means either.

> **Amended 2026-10-23** (D9): UI receipts are captured only here, never
> on the macOS host; signed-in surfaces use the docs/0081 §12.1 fixtures.

> **Amended by 0086:** the receipt recipes were re-verified on the gpui-fast
> stack; behaviour is unchanged.

> **Amended at the gpui-kit v1.1.0 bump** (D3, D10): the default image
> ships Mesa's Vulkan drivers, and the app renders through lavapipe
> instead of llvmpipe's OpenGL (docs/0086 §5.1). Receipt recipes are
> unchanged.

## 1. Context

docs/0065 receipts (audit, tab-stops, critique) require a Linux session:
headless sway + the debug bridge + the a11y bus. There is no
Linux box; the sanctioned substitute is a Docker container (decision
recorded on #523). Until now that container existed only as an
unversioned `docker run` invocation pasted into the #523 PR body — every
receipt run re-assembled it from memory, and each lesson (the at-spi
shim, the `--binary` flag, the osxfs tax) lived in a session transcript.
This doc commits the environment so the recipe is reviewable, pinned and
reusable by anyone.

## 2. Decisions

### D1 — Env-only image; the repo is mounted, never COPY'd

The image carries tooling and system libraries only. `scripts/verify.sh`
bind-mounts the working tree at `/work`, so every run verifies the tree
exactly as it stands — no stale baked-in sources, no rebuild of the image
per change. Consequence: the image changes rarely (D2/D3 only), and
the image build in the wrapper is a near-instant cached no-op.

### D2 — Base pinned by digest, bumped in lockstep

`FROM docker.io/library/rust:1.100.1@sha256:d8efef41…` — registry written out
(Podman doesn't assume Docker Hub for a short name), tag *and* digest, matching
the dev-shell flake's explicit release, `RUST_TOOLCHAIN` in
`.github/workflows/ci-jobs.yml` and `rust-version` in `Cargo.toml` (docs/0027
D4's four-way lockstep, enforced by `scripts/check-toolchain-pins.sh`). The
digest is the image analogue of CI's SHA-pinned actions: re-pulling the
same tag months later must not silently change the verification env.

### D3 — apt set: CI's list plus the verification stack

The GUI dev libs mirror CI's apt list (docs/0027 D1), with a lockstep
comment in both files — deliberately minus `fonts-ibm-plex`: that is an
Ubuntu package name, and the rust base is Debian trixie, which ships no
equivalent. IBM Plex is vendored from upstream instead (below).
The additions are exactly what the #523 runs proved necessary:

- `sway` + `dbus` + `at-spi2-core` — headless compositor, session bus,
  a11y bus for dashboard-debug sessions;
- `grim` — Wayland screenshots for the docs/0065 critique ritual
  (screenshot + tree snapshot, never pixels alone);
- `xvfb` + `cmake` — hosted-runner build-baseline parity (docs/0027 §2;
  the hosted image ships them by construction, the rust base does not);
- `fonts-dejavu-core` — glyph fallback coverage under the pixman
  renderer;
- `mesa-vulkan-drivers` — lavapipe, Vulkan on the CPU, which the app
  renders through here. Without any Vulkan driver it cannot open a
  window on the headless compositor (docs/0086 §5.1);
- IBM Plex Sans + Mono — vendored from upstream `v6.4.0` (the version
  Ubuntu noble packages for CI) since trixie ships no equivalent
  package; both zips sha256-pinned in the Dockerfile, TTFs only,
  `fc-cache`d into `/usr/local/share/fonts/ibm-plex`;
- `jq` — post-processing of `--json` tree/audit dumps.

### D4 — The at-spi shim is baked, and fails loudly

On bookworm, `at-spi-bus-launcher` lives in `/usr/libexec` but is exec'd
by bare name — discovered by failure during #523. The Dockerfile symlinks
it into `/usr/local/bin` behind a `test -x` guard: if the path ever
moves, the *image build* fails, instead of shipping an env whose a11y
silently breaks. Same fail-safe shape as CI's sudo guard.

### D5 — The entrypoint is the session bootstrap

`docker/entrypoint.sh` creates `XDG_RUNTIME_DIR` (0700), sets
`WLR_BACKENDS=headless`, `WLR_LIBINPUT_NO_DEVICES=1`,
`WLR_RENDERER=pixman`, and `exec`s `dbus-run-session -- "$@"`. Every
container run therefore lands receipt-ready — builds, tests and session
verbs need zero per-run setup — and the wrapped command's exit code
becomes the container's.

Consequence: the debug session record and the a11y bus live in the
container's `XDG_RUNTIME_DIR`, so **a receipt chain is one wrapper
invocation**, `session start` through `session stop` (§4). Session
state deliberately does not survive across container runs — the same
isolated-and-disposable contract AGENTS prescribes for sessions.

### D6 — Warm caches ride named volumes; the volume shadows CARGO_HOME

`scripts/verify.sh` mounts `gpui-diff-cargo-cache` at `/usr/local/cargo`
and `gpui-diff-target` at `/tmp/target` (names retained from #523 so the
populated caches carry over: ~3 min warm builds vs ~25 min cold).
`CARGO_TARGET_DIR=/tmp/target` also keeps build output off the macOS
bind mount, whose write tax the #523 runs paid. Two consequences are
part of the deal:

- on first use, a named volume initialized over a non-empty image
  directory *copies* that directory — so the volume shadows
  `CARGO_HOME`, including the `cargo`/rustup shims;
- therefore a base bump (D2) must recreate both volumes
  (`docker volume rm gpui-diff-cargo-cache gpui-diff-target`, or the same
  with `podman`), or the stale shims shadow the new toolchain. §5 bakes
  this into the bump ritual.

Docker and Podman each keep their own images and volumes, so the first run
after changing engines is a cold one.

**One target volume, many checkouts.** Every checkout (clone or
worktree) is mounted at `/work` and shares `gpui-diff-target`. Cargo
decides freshness by path and modification time, so after a build from
one checkout, another's older sources would count as already built and
its commands would run the first one's binary (#985). The wrapper
therefore passes a short hash of the checkout's host path as
`VERIFY_CHECKOUT`, and `scripts/lib/verify-checkout.sh` runs in the
container ahead of the command: when the hash differs from the one in
`/tmp/target/.verify-checkout`, or that file is missing, it touches
`crates/`, `Cargo.toml` and `Cargo.lock`, then records the hash. Cargo
rebuilds the workspace crates and keeps the dependencies; a repeat run
from the same checkout touches nothing. Anything the build reads from
outside those paths has to be added to the touch.

A target volume per checkout would avoid the rebuild, but the volume is
too large (about 70 GB) to copy per checkout. Limits of sharing it:

- **one verification container at a time.** Two running at once from
  different checkouts still share one set of build outputs, and either
  can run the other's binary;
- a checkout that predates the marker neither checks nor updates it.
  After running one, remove the marker so the next run touches:
  `scripts/verify.sh rm /tmp/target/.verify-checkout`;
- the touch changes modification times in the mounted tree, so a build
  outside the container sees those files as changed too.

Related lesson: `session start` must get
`--binary /tmp/target/debug/my-dashboard` — the default discovery would
find `./target/debug/my-dashboard` on the bind mount, a *macOS* binary.

### D7 — `scripts/verify.sh` is the only sanctioned invocation

One file owns the engine, image name, build, mounts, volume names and env. No
bare `docker run` or `podman run` invocations in PR bodies or session transcripts
anymore; the wrapper is small enough to read, and changes to it are
reviewed like any code.

**The engine** is Docker or Podman (`scripts/lib/verify-engine.sh`, tested by
`scripts/test-verify-engine.sh` with stub engines; CI runs it). The wrapper
takes the first of `docker` and `podman` that is installed and answers `ps`
for the current user, so a machine with a running Docker behaves as it did
before and one without Docker access uses Podman. `VERIFY_ENGINE=docker` or
`VERIFY_ENGINE=podman` forces one; if it doesn't work, the wrapper stops with
an error and does not try the other.

**Release-semantics commands are refused** (docs/0088 D8): before starting
anything, the wrapper scans its arguments, `bash -c '…'` strings included,
and refuses `--release`, `-r` (also inside combined short flags such as
`-vr`) after `cargo`, `cargo bench` and `cargo install` (both build with a
release profile), any `--profile` other than `dev` and `test` (every
occurrence), and `debug-assertions` anywhere. Words after cargo's bare `--`
belong to the program it runs and are not scanned for `-r` and
`--release`. The argument scan is the real defence: the wrapper forwards no
host environment into the container. It also refuses
`CARGO_PROFILE_*_DEBUG_ASSERTIONS` in its own environment, a cheap tripwire
that matters only if forwarding is ever added. The scan cannot see a
variable expanded later (`sh -c 'cargo build $FLAG'`). The logic is
`scripts/lib/verify-guard.sh`, tested by `scripts/test-verify-guard.sh` (no
container; CI runs it).

### D8 — Trust boundary

Root inside the container is fine; the isolation boundary is the
container itself. Only the repo is mounted — never `$HOME`, never
credential stores, never the engine's socket. Files the container writes into
the repo belong to root under rootful Docker on Linux; under rootless Podman
the container's root is the user who ran the wrapper, so they belong to them.

### D9 — UI receipts are container-only *(amendment, 2026-10-23)*

Policy: **no UI captures on the host.** Every UI receipt is
captured in this environment and nowhere else: `audit`, `tree
--tab-stops`, `assert-baseline` and structural goldens, `critique`
screenshots, and pixel goldens. The macOS host may build, run unit
tests and attach the bridge for logs, but it never produces a receipt or
a screenshot. Surfaces that need signed-in or external data render here
through the GitHub fixture mode (docs/0081 §12.1:
`DASHBOARD_GITHUB_FIXTURE` + `DASHBOARD_FIXED_NOW`, debug builds only),
not through a real account. A surface that can't be reached that way
gets a fixture extension, not a host capture.

### D10 — Opt-in GPU mode, for performance measurements only *(amendment)*

The default container has no GPU: headless sway renders with pixman and
GPUI's Vulkan has only lavapipe, the software device, so any CPU figure
measured there is dominated by software rasterization. To compare builds on hardware, run
`scripts/verify.sh --gpu <render-node|auto> <cmd…>`:

- `<render-node>` is a `/dev/dri/renderD*` path; `auto` picks the first
  node whose `device/vendor` is `0x1002` (a Mesa-driven AMD node, since the
  numbering of render nodes varies per boot). The wrapper passes it with
  `--device`, adds the node's group with `--group-add` so a non-root
  container user can open it (under Podman, `--group-add keep-groups`, which
  keeps the caller's own groups, because rootless Podman can't add a host
  group by number; it needs the `crun` runtime. Remote Podman, a client talking
  to a service, refuses `keep-groups`: there the wrapper passes no group, and
  only a node open to all users works), and sets `WLR_RENDERER=gles2` plus
  `WLR_RENDER_DRM_DEVICE=<node>`. The compositor must leave pixman: a
  hardware Vulkan client presents through dmabuf, which pixman cannot
  import. The entrypoint honors a preset `WLR_RENDERER` and defaults to
  pixman otherwise.
- The image comes from a second Dockerfile stage, `verify-gpu`, built on
  top of the default one with `vulkan-tools`
  (tagged `my-dashboard-verify-gpu`); the Mesa Vulkan drivers already come
  with the default stage (D3). The default invocation is unchanged.

**Which build.** Measurements use the dev profile with
`CARGO_PROFILE_DEV_OPT_LEVEL=3` (`scripts/verify.sh sh -c 'export
CARGO_PROFILE_DEV_OPT_LEVEL=3; cargo build -p dashboard-app …'`), never
`--release`: a release build is the real app, and `verify.sh` refuses it
(docs/0088 D8). The optimization level leaves `debug_assertions` on, so the
build keeps the debug marker, the fixtures (the committed tree is the
default) and the refusing HTTP client. Compare builds made the same way
only.

**When to use it:** performance measurements only (CPU per frame, frame
counts, main-thread against total CPU). **Never** for goldens, `audit`
or any receipt that must be reproducible: pixels and timing depend on
the host's driver.

**Proof that the app is on the hardware.** Inside the same container:

```sh
scripts/verify.sh --gpu auto sh -c '
  vulkaninfo --summary | grep -E "deviceName|driverName"
  pid=$(pgrep -f target/.*/my-dashboard | head -1)
  grep -c libvulkan_radeon /proc/$pid/maps    # the hardware ICD is loaded
  ls -l /proc/$pid/fd | grep renderD          # the app holds the render node
'
```

`vulkaninfo` lists the hardware device next to `llvmpipe`; the app's
`maps` show the Mesa hardware ICD and its `fd` table the render node. In
the default mode the process has no render-node fd.

**Caveats.** A headless output has no real vsync and no scanout, so
absolute frame times are not desktop numbers; relative comparisons
between two builds in the same mode hold. Results depend on the driver
version in the image and on whatever else uses the GPU. Don't mix
numbers from the two modes.

### D11 — wild links the image's builds

The image links with [wild](https://github.com/wild-linker/wild) 0.11.0, so
relinks after an edit are shorter (docs/0027 D14 lists where wild is used
and where it isn't). The base is Debian, not Nix, so wild is the upstream
release, pinned by version and by a sha256 for each architecture the image
supports (x86_64 and aarch64, the latter for Apple Silicon hosts).

The image's gcc (14) has no `-fuse-ld=wild`. The binary is installed as `ld`
in `/usr/local/lib/wild`, and the image sets cargo's per-target variables:

| Architecture | `CARGO_TARGET_<triple>_RUSTFLAGS` |
|---|---|
| x86_64 | `-C linker-features=-lld -C link-arg=-B/usr/local/lib/wild` |
| aarch64 | `-C link-arg=-B/usr/local/lib/wild` |

`linker-features=-lld` turns off rustc's bundled lld, its default on x86_64
Linux only. `-B` makes gcc take `ld` from that directory. Doctests keep the
default linker, because rustdoc reads `RUSTDOCFLAGS`, not these flags.

A later wild version bump keeps the same flags and path, so cargo does not
see it and may leave binaries in the target volume linked by the old one. To
relink them, remove the target volume with `docker volume rm gpui-diff-target`
or `podman volume rm gpui-diff-target` (the next build starts from nothing).

To link without wild: `scripts/verify.sh env -u
CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS cargo build`, or
`CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS` in an arm64 image. The
flags are
part of cargo's fingerprint, so switching, like the first build after this
change, rebuilds the dependencies in the target volume. To see which linker
made a binary: `readelf -p .comment <binary>`.

Measured on x86_64, 16 threads, dev profile, medians of 5 interleaved runs
(seconds):

| After an edit | rust-lld | wild |
|---|---|---|
| in the app, `cargo build -p dashboard-app` | 1.40 | 0.83 |
| in core, `cargo build -p dashboard-app` | 3.30 | 2.78 |
| in core, `cargo test --workspace --no-run` | 5.14 | 4.41 |

The two sets of runs do not overlap in any row. On aarch64 the gain is not
measured; only that a small crate links with wild and runs, under emulation.

## 3. The pieces

| File | Role |
|---|---|
| `docker/Dockerfile` | The environment: digest-pinned base, apt set (D3), shim (D4), env (D6); `verify-gpu` stage (D10); wild (D11) |
| `docker/entrypoint.sh` | Session bootstrap (D5); `WLR_RENDERER` overridable (D10) |
| `scripts/verify.sh` | Host-side canonical entry (D7): build-if-stale, run with mounts; `--gpu` (D10) |
| `scripts/lib/verify-engine.sh` | Host-side: picks Docker or Podman (D7) |
| `scripts/lib/verify-checkout.sh` | In-container, ahead of the command: rebuild trigger after a checkout switch (D6) |

## 4. Canonical recipes

The AGENTS gates, warm (~3 min each after the first):

```sh
scripts/verify.sh cargo fmt --all --check
scripts/verify.sh cargo clippy --workspace --all-targets -- -D warnings
scripts/verify.sh cargo test --workspace
```

Run one verification container at a time: all checkouts share the build
outputs (D6).

A debug build never reaches the network (docs/0088 D5): gpui's HTTP client
refuses every request and logs its host, at debug level for the reserved
`.invalid` names the fixtures use and as an error line starting
`http: refused request to` for any other host. The image-bearing receipts
end with `assert-no-log error "http: refused"`, which fails, naming the
line, when a fixture or a code path asked for a real host. Add the same line
to a new receipt that shows avatars. (Debug lines are in the ring only under
`RUST_LOG=warn,dashboard_app=debug`; the default spec keeps info and above
for the app, core and GitHub crates, and warnings from the rest.)

A debug build also never opens the host browser (docs/0088 D7): links are
recorded and logged as `url_opener: recorded, not opened: <url>`. A receipt
that clicks a link reads the line back from `logs`; the default log spec
already admits it.

A docs/0065 receipt session (docs/0010 §3 is the full protocol) — one
chain, one container, `set -e` so any failing verb aborts honestly:

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  cargo run -p dashboard-debug -- session start --name receipts --size 1440x900 \
    --binary /tmp/target/debug/my-dashboard
  DASHBOARD_DEBUG_SESSION=receipts cargo run -p dashboard-debug -- doctor
  DASHBOARD_DEBUG_SESSION=receipts cargo run -p dashboard-debug -- audit <surface>
  DASHBOARD_DEBUG_SESSION=receipts cargo run -p dashboard-debug -- tree --tab-stops
  cargo run -p dashboard-debug -- session stop receipts
'
```

The committed receipts run the same way — `cargo run -p
dashboard-debug -- run crates/debug/verify/audit.txt` (the 0065 D3
audit with the D5 structural-golden asserts after every stop; session
`audit` at 1280x800, started with `DASHBOARD_GITHUB_FIXTURE=signed-out`: the
goldens show the signed-out boot, and an unset variable now serves the
signed-in fixtures). Golden refresh is this same container with a
one-shot capture receipt that walks audit.txt's exact step order,
running `baseline <surface> --update` at each stop — the committed
receipts only ever assert, never write (0065 D5).

Signed-in GitHub surfaces run over the committed fixtures (docs/0081
§12.1) — debug builds only, no network, no keyring. A debug build uses
them when `DASHBOARD_GITHUB_FIXTURE` is unset, so the `export` lines below
that name the committed directory are explicit but optional; a receipt over
another directory (the notification overlay) still sets it:

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  cargo run -p dashboard-debug -- session start --name commits --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/repo-commits.txt
  cargo run -p dashboard-debug -- session stop commits
'
```

Write flows run the same way: the fixture transport answers writes from
response files and records them (docs/0081 §12.1), and a receipt asserts
what a click sent with `assert-write` (docs/0010 D11). `pr-writes.txt`
(session `prwrites`) walks comment, Merge, Close, a gated-run approve, the four
metadata pickers' Save (#857), Ready for review, Convert to draft (through the
`⋯` menu and its confirm), Reopen and Delete branch (a confirm, on a closed
and a merged PR; no button where the branch is gone or lives in a fork the
viewer can't write), then Enable auto-merge (the caret's method, after a confirm Escape
backs out of), Disable auto-merge, Merge when ready, Enable auto-merge on a queued
base and Remove from queue (#774, #775):

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  cargo run -p dashboard-debug -- session start --name prwrites --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/pr-writes.txt
  cargo run -p dashboard-debug -- session stop prwrites
'
```

`escape.txt` (session `escape`, 1280x800, same clock, over the notification
overlay described below) walks Escape on the PR, issue, notification,
new-issue and new-PR pages (docs/0043 D7): it closes an open menu and then
the rebase confirm, leaves the line composer open, and with nothing to
dismiss leaves every page up. Going back takes the repo crumb or Cancel;
over a queued review draft the crumb asks "Discard 1 review draft?" first,
and Escape there is Keep editing. It runs `audit` on the discard confirm and
on the notification, issue and new-issue pages:

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  crates/debug/verify/pr-notification-open-fixtures.sh /tmp/fixtures-notif
  export DASHBOARD_GITHUB_FIXTURE=/tmp/fixtures-notif
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  cargo run -p dashboard-debug -- session start --name escape --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/escape.txt
  cargo run -p dashboard-debug -- session stop escape
'
```

`pr-notification-open.txt` (session `prnotif`, 1280x800, same clock) opens
beacon's PR 101 from a notification and goes back: the Open PRs lane must
still list it with its state and CI glyph (#874). The committed fixtures
carry no notifications (adding one would move every goldens' counts), so
the receipt runs over an overlay: `pr-notification-open-fixtures.sh <dir>`
copies the tree and adds one, and `DASHBOARD_GITHUB_FIXTURE` points at the
copy. `pr-paused-note.txt` (session `prpaused`, the committed fixtures with
`DASHBOARD_GITHUB_FIXTURE_RATE=graphql-exhausted`) opens PR 101 under the
GraphQL pause: the detail read is held and the page names the pause beside
Refresh (#721, #751), with `audit` and `tab-stops`.

`repo-crumb.txt` (session `repocrumb`, 1280x800, same clock) opens
beacon's PR 101 from the module home view and checks the breadcrumb
names beacon (docs/0014 D8): the repo crumb is a link to beacon's repo
view, Back returns to the PR with its crumb, and Back again is the home
view. The committed fixtures' home search is empty (a row there would move
the goldens that show the home view), so it runs over an overlay:
`repo-crumb-fixtures.sh <dir>` copies the tree and makes the search return
PR 101. Like the notification overlay, it is built inside the container
(`/tmp/fixtures-crumb` is a container path, rebuilt per run), never on the
host.

`issue-paused.txt` (session `issuepaused`, the committed fixtures, pinned clock) opens
beacon's issue 201 under a GraphQL pause: the detail read is held (no
`IssueDetail` request in `requests`) and the page says so instead of a
fetch error (#887), with `audit`, `tab-stops` and `critique`.

`pr-shell-leave.txt` (session `shellleave`, the committed fixtures, pinned
clock) queues a review draft on PR 107's Files tab, then jumps to Settings
from the sidebar and presses Back: each shows the discard confirm with the
page still up (`audit`, `critique`); Keep editing cancels, and Discard
resumes the held jump (#841, docs/0043 D7). Settings' Disconnect confirm
and the auth-loss toast have no receipt: the former is reachable only
past the sidebar veto, the latter needs a revoked token the fixture
transport cannot simulate; both are unit-tested.

`fixture-generations.txt` (session `fixgen`, 1280x800, same fixtures and
clock; no UI is driven) walks the fixture transport's change simulation
(docs/0084 §8, docs/0081 §12.1): a REST read of PR 101 answers 200, then
304 to its own ETag with the pinned 400 remaining unchanged, then 200
with the new head after `fixture bump`, read back through `assert-request`.

`pr-freshness-events.txt` (session `prfresh`, 1280x800, same fixtures and
clock; about 70 s, two `sleep` steps wait out the floors) opens PR 101,
runs `fixture bump`, switches tabs inside and then past the 30 s floor
(the new comment counts only after the second), and leaves by the repo crumb past
the 60 s list floor (the row carries generation 1's title), reading
the refetches back through `assert-request` (docs/0084 D2).

`pr-freshness-probe.txt` (session `prprobe`, 1280x800, the committed
fixtures and **no** `DASHBOARD_FIXED_NOW`: the Usage page's ledger view
leaves out flights stamped after a pinned clock, and this receipt reads its
live rows; about 100 s) opens PR 101 and sits idle for a minute: one 200 per
probed URL, the seed, and 304s after it (`assert-request … count=1`, docs/0010
D12), with the detail read once. After `fixture bump` the new comment, the
check state and the label swap appear with no click, and the Usage page
lists the probes as `watch` rows and the refetch they caused as a `changed`
row (docs/0084 D3/D4).

`pr-freshness-budget.txt` (session `prbudget`, 1280x800, the committed
fixtures, no pinned clock; about 160 s of `sleep`) pins the REST budget
with `fixture budget`: at 1250 remaining (Low) PR 101's probe stretches
from 10 s to 40 s, and at 500 (Critical) it stops, read back through
`assert-request … count=N` (docs/0084 D5/D7).

`pr-files-notices.txt` (session `prnotices`, same fixtures and clock, at
**1280x900** — the lane's twelfth row is below the fold at 800 high)
walks the Files tab of fixture PR #112 (#753, #760): a malformed, an
oversized and a binary file each name why they aren't drawn, the file
that draws has no notice, the sidebar shows "2 unresolved", and threads
with no diff row wait in a collapsed bucket. `assert-baseline
github-files-notices` pins the first notice's stop.

`timeline-xref.txt` (session `prxref`, 1280x800, same fixtures and clock)
walks the cross-reference rows in fixture PR #101's timeline (docs/0085,
#922): each row is a Button with its full accessible name, a source in a
listed repository opens in the app on focus + Enter and Back returns, a
source elsewhere leaves the page where it is (the bridge records no browser
opens), and PR #102's cap row counts the 30 references the query cut.
The same receipt then walks the issue page (#923): issue 201's rows and
golden (`github-issue-populated`), an unsent comment draft that survives
opening the closing PR and Back to the *issue* (sent from the restored box
and read back with `assert-write`), `tab-stops` on issue 201 (its comment box releases Tab, #931), the closed and
locked issue 198 with `tab-stops` and `audit`, and issue 202's cap row. The issue page's node ids
vary between runs, so that half finds everything by label.

The usage surfaces (docs/0081 §12.1) run over the same fixtures, with
two opt-in extras. `DASHBOARD_GITHUB_USAGE_SEED=<days>` seeds a
deterministic ledger, so the usage page opens populated.
`DASHBOARD_GITHUB_FIXTURE_RATE=healthy|low|critical|exhausted|graphql-exhausted`
gives the footer chip a budget, one variant per docs/0082 D5 state. Both are anchored to the pinned clock, so their numbers
and countdowns are stable. One session per rate variant (the variant is
read at boot):

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  export DASHBOARD_GITHUB_USAGE_SEED=7
  export DASHBOARD_GITHUB_FIXTURE_RATE=low
  cargo run -p dashboard-debug -- session start --name usage --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  export DASHBOARD_DEBUG_SESSION=usage
  # The chip shows on every page (docs/0082 Q9), Home included.
  sleep 4
  cargo run -p dashboard-debug -- tree | grep "GitHub API"
  cargo run -p dashboard-debug -- session stop usage
'
```

Expected chip labels: `healthy` reads "GitHub API: REST: 4,812 of
5,000 requests remaining, resets in 41 minutes; GraphQL: 4,655 of
5,000 points …" (Normal, no state word); `low` reads 1,040 / 960,
each marked "Low"; `critical` reads 312 / 188, each marked "Critical";
`exhausted` reads "REST: paused, resumes at HH:MM in 37 minutes;
GraphQL: paused, …"; `graphql-exhausted` pauses GraphQL only and
leaves REST at 4,812 (docs/0082 Q10). The chip is the button that
opens the usage page on its Budget view, as of the pinned 12:00.

The usage page's committed receipts (docs/0082 §10) run over a 90-day
seed, one fresh session per script, because each walks the fresh-boot
ids; each session is named after its script (`seeded`, `freeze`,
`paused`). The 90-day seed (about 96k flights) is written by the store's
writer thread after `session start`, and the usage page reads the ledger
once when it opens, so a read that lands first stays at `0 requests · no
history yet`. Each script's first data label is therefore `wait-label
"1,071 requests · as of" --timeout 120 --poke <Refresh id>`: it clicks the
page's Refresh button each second until the count shows, so the recipe
needs no sleep and starts whenever the session does. `usage-seeded.txt` audits both views, walks their Tab cycles and
asserts the populated goldens. `usage-freeze.txt` is the range-flip
freeze receipt. `usage-chip-paused.txt` adds the `graphql-exhausted`
variant for the per-budget pause (Q10):

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  export DASHBOARD_GITHUB_USAGE_SEED=90
  for s in usage-seeded usage-freeze; do
    cargo run -p dashboard-debug -- session start --name ${s#usage-} --size 1280x800 \
      --binary /tmp/target/debug/my-dashboard
    cargo run -p dashboard-debug -- run crates/debug/verify/$s.txt
    cargo run -p dashboard-debug -- session stop ${s#usage-}
  done
  export DASHBOARD_GITHUB_FIXTURE_RATE=graphql-exhausted
  cargo run -p dashboard-debug -- session start --name paused --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/usage-chip-paused.txt
  cargo run -p dashboard-debug -- session stop paused
'
```

`body-selection.txt` (session `bodyselect`, the committed fixtures, pinned
clock, at **1280x1400** so PR #122's whole description is on screen) drags,
multi-clicks and Shift-clicks rendered Markdown bodies and asserts the
window's selected text (docs/0087): a drag into the next comment keeps only
the first body, Escape clears the selection and leaves the page up, Ctrl+A
takes one body, and on the Files tab a drag from a thread card stays in the
card while a drag from a diff line keeps the diff's selection over a card.

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  cargo run -p dashboard-debug -- session start --name bodyselect --size 1280x1400 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/body-selection.txt
  cargo run -p dashboard-debug -- session stop bodyselect
'
```

The PR detail page (docs/0081 §12.1, #769) runs over the same fixtures.
`pr-page.txt` opens its scenarios from `fixture-user/beacon` in one
session, walks their tabs and asserts the Conversation goldens for the
populated, draft, merged, ready, closed, auto-merge (`github-pr-automerge`,
`github-pr-automerge-on`) and merge-queue (`github-pr-queue`,
`github-pr-queued`) states:

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  cargo run -p dashboard-debug -- session start --name prpage --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/pr-page.txt
  cargo run -p dashboard-debug -- session stop prpage
'
```

`pr-rail.txt` (session `prrail`, same fixtures and clock, 1280x800) walks
the Conversation rail's metadata sections (docs/0083 D7–D12): the rail
scrolls on 102, the Labels picker of 101 opens in place with its filter
focused and its Save and Cancel reachable, Save stays disabled while
nothing changed, Escape closes the card first and returns focus to Edit,
Edit is hidden on 104 and 105, the reason lines show on 101 and 102, and the reviewer rows carry their review state in their names (101, 102, 104).
It pins the open picker as the `github-pr-picker` golden. No step writes,
so `dashboard-debug writes` must print nothing afterwards:

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  cargo run -p dashboard-debug -- session start --name prrail --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/pr-rail.txt
  test -z "$(cargo run -p dashboard-debug -- --session prrail writes)"
  cargo run -p dashboard-debug -- session stop prrail
'
```

`pr-page.txt` runs `tab-stops` and `audit` at each Conversation stop, so a
trapped field or an unnamed control turns the receipt red. `pr-keyboard.txt`
(session `prkeys`, same fixtures and clock) drives the PR page by keyboard
(#733, #734, #768): the tab strip is one Tab stop whose Left/Right/Home/End
move focus (Enter selects), commit and check rows carry their own nodes, and `tab-stops`
walks a full cycle from a focused composer (the description editor, the
comment box, a thread reply), which is the receipt that Tab leaves it. It
also audits all four tabs of #101 and #102. A `tab-stops` walk moves focus
off the strip, so the script re-takes it with a click on a tab (a pointer
press focuses that tab) or five Tabs from a freshly opened page (two branch copy buttons, then the header buttons):

```sh
scripts/verify.sh sh -c '
  set -e
  cargo build -p dashboard-app
  export DASHBOARD_GITHUB_FIXTURE=/work/crates/debug/verify/fixtures/github
  export DASHBOARD_FIXED_NOW=2026-10-23T12:00:00Z
  cargo run -p dashboard-debug -- session start --name prkeys --size 1280x800 \
    --binary /tmp/target/debug/my-dashboard
  cargo run -p dashboard-debug -- run crates/debug/verify/pr-keyboard.txt
  cargo run -p dashboard-debug -- session stop prkeys
'
```

`pr-tab-focus.txt` (session `tabfocus`, same fixtures and clock) is the
receipt for #818: on #109 it Tabs to the rail's Checks row, presses Enter, and
the `tab-stops` walk on the Checks tab closes its cycle instead of reporting a
focus with no a11y node. It then opens #101's Files changed tab and walks it (#735): every stop is named and the cycle closes in 19 stops.

`repo-tabs-keyboard.txt` (session `repotabs`, same fixtures and clock) does the
same for the repo view's tab strip (#868): Tab from the rows filter lands on
the selected tab, Right moves focus without selecting, Enter switches the
lane, Left wraps, and the `tab-stops` cycle closes through the strip.

The walk lists at most 100 stops. A page with more (#102's 252-row
Conversation, its 137 checks) can't close its cycle inside that, so those
stops run `audit` only.

Interactive inspection: `scripts/verify.sh bash`.

Freshness caution: cargo tracks host edits by mtime, and macOS bind
mounts (osxfs) have coarse, sometimes stale mtimes — an in-container
build right after host edits can silently reuse a stale binary from the
volume. When receipts must reflect exactly what the working tree holds,
start the chain with `cargo clean -q -p <touched crates>` (deps stay
cached; the rebuild is short).

## 5. Base-image bump ritual

One PR changes all four toolchain pins together (docs/0027 D4): the
tag + digest in `docker/Dockerfile`, the release in `flake.nix`,
`RUST_TOOLCHAIN` in `.github/workflows/ci-jobs.yml` and `rust-version` in
`Cargo.toml`; `scripts/check-toolchain-pins.sh` must pass. After
merging, recreate the caches and pay the one cold build:

```sh
docker volume rm gpui-diff-cargo-cache gpui-diff-target   # or: podman volume rm …
```

## 6. Non-goals

- **Not a dev shell.** macOS remains the daily driver; no GUI/audio
  passthrough, no macOS-targeting builds in the container.
- **Not CI.** GitHub-hosted runners stay (docs/0027). The apt-list
  lockstep is enforced by comment contract and review, not automation.
- **No registry.** The image is built locally on demand; the digest pin
  is the reproducibility contract.
- **No cross-compilation.** The container verifies on aarch64 Linux
  (Apple-Silicon Docker resolves the digest pin's arm64 variant); other
  targets stay out of scope.
- **No tooling beyond the lessons.** Every package above traces to a
  concrete #523 finding or a docs/0027 parity requirement; additions
  need the same evidence.
