# syntax=docker/dockerfile:1
# melodico from source, for linux/amd64 and linux/arm64:
#   docker build -t melodico .
#   docker buildx build --platform linux/arm64 -t melodico:arm64 .
# The Rust stage runs on the build machine and cross-compiles for the target platform, so an arm64 image
# needs no emulated compiler: only the runtime stage (apt-get) runs on the target platform.
# Configuration comes from MELODICO_* variables only: see docs/deployment/docker.md.

# The web app (web/), built once on the build machine: its output is the same for every platform, and the
# binary embeds it (crates/melodico-server/build.rs reads web/build).
FROM --platform=$BUILDPLATFORM node:24-slim AS web
# The pnpm of the dev shell (flake.nix).
ARG PNPM_VERSION=12.9.0
RUN npm install -g "pnpm@$PNPM_VERSION"
WORKDIR /src/web
COPY web/package.json web/pnpm-lock.yaml ./
RUN --mount=type=cache,target=/root/.local/share/pnpm/store pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

FROM --platform=$BUILDPLATFORM rust:1.100.1-slim-trixie AS build
ARG TARGETARCH
ARG BUILDARCH
# The commit that melodico --version and the log show (build.rs): the build context has no .git.
ARG BUILD_COMMIT=
WORKDIR /src
# The target triple, and a C cross compiler (for SQLite) when the target is another architecture.
RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) triple=x86_64-unknown-linux-gnu gcc=x86-64 ;; \
      arm64) triple=aarch64-unknown-linux-gnu gcc=aarch64 ;; \
      *) echo "unsupported architecture: $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    echo "$triple" >/target-triple; \
    if [ "$TARGETARCH" != "$BUILDARCH" ]; then \
      apt-get update; \
      apt-get install -y --no-install-recommends "gcc-$gcc-linux-gnu" "libc6-dev-$TARGETARCH-cross"; \
      rm -rf /var/lib/apt/lists/*; \
    fi
# On Debian, <arch>-linux-gnu-gcc is the native compiler or the cross one installed above.
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    SQLX_OFFLINE=true
# The toolchain of rust-toolchain.toml, with both targets.
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY . .
COPY --from=web /src/web/build web/build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target,id=melodico-target-$TARGETARCH \
    triple=$(cat /target-triple) && \
    cargo build --release --locked -p melodico-server --target "$triple" && \
    cp "target/$triple/release/melodico" /melodico

FROM debian:trixie-slim
# tzdata: the schedules run in the local time of TZ (docs/architecture.md, Jobs).
ARG VERSION=dev
# GHCR links the image to the repository through org.opencontainers.image.source.
ARG SOURCE=https://github.com/selfhost-it/melodico
LABEL org.opencontainers.image.title="melodico" \
      org.opencontainers.image.description="A lightweight, self-hosted music server" \
      org.opencontainers.image.source=$SOURCE \
      org.opencontainers.image.licenses="AGPL-3.0-or-later" \
      org.opencontainers.image.version=$VERSION
RUN apt-get update \
    && apt-get install -y --no-install-recommends ffmpeg ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /data /music \
    && chown 1000:1000 /data
COPY --from=build /melodico /usr/local/bin/melodico
ENV MELODICO_DATA_DIR=/data \
    MELODICO_MUSIC_DIR=/music \
    MELODICO_LISTEN=0.0.0.0:4747
# Fixed malloc thresholds: glibc gives freed memory back to the system instead of keeping it in its arenas
# (docs/configuration.md#memory).
ENV GLIBC_TUNABLES=glibc.malloc.mmap_threshold=1048576:glibc.malloc.trim_threshold=1048576
# Another UID and GID: `user:` in compose or `--user` in docker run; /data must belong to them.
USER 1000:1000
VOLUME /data
EXPOSE 4747
HEALTHCHECK --start-period=1m --start-interval=2s CMD ["melodico", "healthcheck"]
# melodico is PID 1 and stops on SIGTERM by itself: no entrypoint script.
ENTRYPOINT ["melodico"]
CMD ["serve"]
