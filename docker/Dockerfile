# Reproducible local verification environment (docs/0071).
#
# Env-only image: the repo is mounted at /work by scripts/verify — never
# COPY'd in — so every run verifies the working tree as it stands, and the
# image itself almost never changes.
#
# The base pin is deliberate (docs/0071 D2): bump the tag + digest
# together with the other toolchain pins — the flake.nix release,
# RUST_TOOLCHAIN in .github/workflows/ci-jobs.yml and Cargo.toml
# `rust-version` (scripts/check-toolchain-pins.sh, docs/0027 D4) — and
# recreate the cargo cache volume (docs/0071 D6) in the same change.
FROM docker.io/library/rust:1.100.1@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f AS verify

# GUI dev stack — keep in lockstep with the apt list in
# .github/workflows/ci-jobs.yml (docs/0027 D1: only what the base image does
# not ship). Deliberately minus fonts-ibm-plex: that is an Ubuntu
# package name and the rust base is Debian trixie, which ships no
# equivalent — IBM Plex is vendored from the upstream release instead
# (next RUN). The additions beyond CI's list are the headless
# verification stack: sway + dbus + at-spi2-core for dashboard-debug
# sessions, grim for docs/0065 critique screenshots, xvfb + cmake for
# hosted-runner build-baseline parity (docs/0027 §2), dejavu as glyph
# fallback coverage under the pixman renderer, fontconfig + unzip for
# the Plex vendoring below, mesa-vulkan-drivers for lavapipe: the app
# renders through Vulkan on the CPU, and without a Vulkan driver it
# cannot open a window here (docs/0071 D3).
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      pkg-config \
      libwayland-dev libvulkan-dev libxcb1-dev libxkbcommon-dev \
      libxkbcommon-x11-dev libatk1.0-dev libfontconfig1-dev libglib2.0-dev \
      libgtk-3-dev \
      fonts-dejavu-core \
      fontconfig unzip \
      sway dbus at-spi2-core grim \
      mesa-vulkan-drivers \
      xvfb cmake \
      jq \
 && rm -rf /var/lib/apt/lists/*

# IBM Plex (docs/0071 D3): vendored from the upstream v6.4.0 release —
# the version Ubuntu noble packages for CI — because trixie has no
# equivalent package. Both zips pinned by sha256; only the TTF cuts the
# app references (Sans for UI, Mono for code) ship. A hash mismatch or
# a moved release fails the build here, loudly.
RUN mkdir -p /tmp/plex /usr/local/share/fonts/ibm-plex \
 && curl -fsSL -o /tmp/plex/sans.zip \
      https://github.com/IBM/plex/releases/download/v6.4.0/IBM-Plex-Sans.zip \
 && curl -fsSL -o /tmp/plex/mono.zip \
      https://github.com/IBM/plex/releases/download/v6.4.0/IBM-Plex-Mono.zip \
 && printf '%s  /tmp/plex/sans.zip\n%s  /tmp/plex/mono.zip\n' \
      e9cac220220f66e8c3b903320a1ebd0e0bcfbfd216772879d33cc71de94570ab \
      b3b47ba5795ea36abe1afc9fdddab228ba8e2b49feb5fc8aa6de65d3170fa8f2 \
      | sha256sum -c - \
 && unzip -q -j /tmp/plex/sans.zip '*.ttf' -d /usr/local/share/fonts/ibm-plex/ \
 && unzip -q -j /tmp/plex/mono.zip '*.ttf' -d /usr/local/share/fonts/ibm-plex/ \
 && fc-cache -f >/dev/null \
 && rm -rf /tmp/plex
# at-spi-bus-launcher lives in /usr/libexec on bookworm but is exec'd by
# bare name — the shim the #523 receipt runs discovered by failure. The
# test fails the build if the path ever moves (fail-safe, like CI's
# sudo guard), instead of producing an image whose a11y silently breaks.
RUN test -x /usr/libexec/at-spi-bus-launcher \
 && ln -sf /usr/libexec/at-spi-bus-launcher /usr/local/bin/at-spi-bus-launcher

# wild (docs/0071 D11): the linker for this image's builds; relinks after
# an edit are faster than with rust-lld on x86_64 (not measured on aarch64).
# Upstream release, pinned by version and per-architecture sha256. It is
# installed as `ld` in a directory of its own because this gcc has no
# `-fuse-ld=wild`: `-B` makes gcc take `ld` from there.
ARG WILD_VERSION=0.11.0
RUN case "$(uname -m)" in \
      x86_64) sha=25012a78de164686f552b7703b5d0223adab4829c79cd1fb351108221d61c7d8 ;; \
      aarch64) sha=d8c77589f3024230bab58a7792abd4a3871cf097b2342004e1204850f1406071 ;; \
      *) echo "no pinned wild release for $(uname -m)" >&2; exit 1 ;; \
    esac \
 && name="wild-linker-$WILD_VERSION-$(uname -m)-unknown-linux-gnu" \
 && mkdir -p /tmp/wild /usr/local/lib/wild \
 && curl -fsSL -o /tmp/wild/wild.tar.gz \
      "https://github.com/wild-linker/wild/releases/download/$WILD_VERSION/$name.tar.gz" \
 && echo "$sha  /tmp/wild/wild.tar.gz" | sha256sum -c - \
 && tar -xzf /tmp/wild/wild.tar.gz -C /tmp/wild \
 && install -m 0755 "/tmp/wild/$name/wild" /usr/local/lib/wild/ld \
 && rm -rf /tmp/wild
# On x86_64 rustc links with its bundled lld unless told not to; on aarch64
# it already uses gcc's `ld`. Turn wild off with `env -u <variable> <cmd>`.
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C linker-features=-lld -C link-arg=-B/usr/local/lib/wild" \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C link-arg=-B/usr/local/lib/wild"

# CARGO_TARGET_DIR keeps build output off the macOS bind mount (the
# #523 runs paid a visible tax writing target/ through osxfs before the
# named volume); /tmp/target is backed by the gpui-diff-target volume
# mounted by scripts/verify. XDG_RUNTIME_DIR is created 0700 by the
# entrypoint.
ENV CARGO_TARGET_DIR=/tmp/target \
    XDG_RUNTIME_DIR=/tmp/xdg

COPY entrypoint.sh /usr/local/bin/verify-entrypoint
RUN chmod +x /usr/local/bin/verify-entrypoint

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/verify-entrypoint"]
CMD ["bash"]

# Opt-in GPU stage (docs/0071 D10): the default stage above is what
# scripts/verify.sh builds and runs; `verify.sh --gpu` builds this one
# on top. The default stage's Mesa Vulkan drivers (radv, intel, lvp
# ICDs) let a passed-in render node serve GPUI's Vulkan; vulkan-tools
# gives `vulkaninfo` as the proof of which device is in use.
FROM verify AS verify-gpu
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      vulkan-tools \
 && rm -rf /var/lib/apt/lists/*
