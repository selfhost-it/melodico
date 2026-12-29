# Versions and changelog

melodico follows [SemVer](https://semver.org): the MVP is `0.1.0`, v1 is `1.0.0`. A development
build can use the `-dev` suffix, for example `0.1.0-dev`. The public `main` tracks published versions.

## Where the version lives

| Place | How it gets the version |
| --- | --- |
| `Cargo.toml` | `workspace.package.version`: the one source. Every crate inherits it (`version.workspace = true`) |
| Path dependencies between crates | `melodico-core = { version = "…", path = … }`, and `synthlib` the same way: set with each release |
| `Cargo.lock` | Refreshed with each release |
| `web/package.json` | `version`: set with each release |
| `deploy/docker-compose.yml` | The image `slfhst/melodico:<version>`: set with each version that the pipeline publishes (`x.y.z`, `x.y.z-rc.N`); a `-dev` version leaves the last one |
| `deploy/install.sh` | `version` selects the same published version as the Compose file |
| Nix package | Reads `workspace.package.version` from `Cargo.toml`: nothing to edit |
| `melodico --version`, `/healthz`, exports | Compiled in from Cargo |

`melodico --version` also prints the commit the binary was built from, for example `melodico 0.1.0 (1a2b3c4d5e6f)`.
`crates/melodico-server/build.rs` takes it from the `BUILD_COMMIT` variable when the build sets it, else
from `git rev-parse`, else prints `unknown`. The Nix package sets `BUILD_COMMIT` from the commit of the
flake, or leaves it out when the tree has uncommitted changes (`nix/README.md`). Other builds without a git
checkout, such as a container image, must set it to the first 12 characters of the commit.

## Changelog

[CHANGELOG.md](../CHANGELOG.md) lists, for each version, what changed for the people who install and use
melodico: features, fixes, performance and security. Changes that only touch tests, builds or the tools of
development stay out. The GitHub Release of a version carries its section as notes.

## Releases

The public repository is [github.com/selfhost-it/melodico](https://github.com/selfhost-it/melodico): `main`
holds one commit per version, tagged `vX.Y.Z` or `vX.Y.Z-rc.N`. A tag that was pushed is never moved or
deleted: a fix ships as a new version. The image goes to two registries, the same manifest with the same tags:
Docker Hub, `docker.io/slfhst/melodico`, the one the guides use; and GHCR, `ghcr.io/selfhost-it/melodico`.
The Linux archives of the Release run on x86_64 and aarch64 with glibc 2.35 or later: Debian 12, Ubuntu 22.04,
Raspberry Pi OS bookworm and newer. With an older glibc, such as RHEL 9, or with musl, such as Alpine, use the image.

### Secrets of the repository

The release pipeline needs two secrets of the GitHub repository, in Settings, Secrets and variables,
Actions: `DOCKER_HUB_USR`, the Docker Hub user, and `DOCKER_HUB_PWD`, an access token of that user that can
write to `slfhst/melodico`. Without them the job "Image tags" fails before it tags anything.

## Withdrawing a release

A version with a serious bug or a vulnerability is withdrawn, not erased: its tag stays where it is, and the
fix ships as a new version (`0.1.1`, or the next `-rc.N`). With an account that can write to the repository
and its package:

1. Edit its GitHub Release: the title starts with "Withdrawn:", the first line of the notes says why and
   which version replaces it, and it becomes a pre-release, so that GitHub no longer shows it as the latest:

   ```sh
   gh release edit v0.1.0 --prerelease --title 'Withdrawn: melodico 0.1.0' --notes-file notes.md
   ```

2. Every version moved `:latest` on both registries, and a stable version `:<major>.<minor>` too. Until the
   fix is out, point `:latest` back at the previous good version, release candidate or stable, and
   `:<major>.<minor>` at the previous stable version of the same `<major>.<minor>`, never at a release
   candidate; without one, leave `:<major>.<minor>` where it is. Logged in to both (`docker login ghcr.io`,
   `docker login docker.io`):

   ```sh
   for image in ghcr.io/selfhost-it/melodico docker.io/slfhst/melodico; do
     docker buildx imagetools create --tag "$image:latest" "$image:<previous good version>"
     # Only with a previous stable version of the same <major>.<minor>:
     docker buildx imagetools create --tag "$image:<major>.<minor>" "$image:<previous stable version>"
   done
   ```

   The tag of the version itself stays, so that installs pinned to it keep working and can be upgraded on
   purpose. An install that follows `:latest` and already started a version that migrated its database
   cannot start the older one: see [upgrade.md](upgrade.md#going-back).
3. Until the fix is published, the [Linux installer](deployment/linux.md) on `main` still
   selects the withdrawn version. For a new installation use `--version` with the previous
   good release. The installer refuses downgrades.
4. A vulnerability also gets a GitHub security advisory ([SECURITY.md](../SECURITY.md)), published with the
   fixed version. Only when the image itself does harm, delete that version from the package settings of
   GHCR and from the tags of `slfhst/melodico` on Docker Hub, and say so in the advisory.

## Release pipeline

On GitHub a tag `vX.Y.Z` or `vX.Y.Z-rc.N` starts [.github/workflows/release.yml](../.github/workflows/release.yml), with no other
action and no secret besides `GITHUB_TOKEN`, `DOCKER_HUB_USR` and `DOCKER_HUB_PWD`
([Secrets of the repository](#secrets-of-the-repository)):

| Job | What it does |
| --- | --- |
| Version and web app | Checks that the tag is the version of `Cargo.toml` and has a section in `CHANGELOG.md`, builds `web/` once |
| Tests | `cargo nextest run --workspace` on `ubuntu-24.04` and on the ARM runner `ubuntu-24.04-arm`; nextest, `ffmpeg`, `wavpack` and `mac` come from the nixpkgs of `flake.lock` |
| Binary | `tools/release-ci build`: `cargo build --release` natively on both runners, in an `ubuntu:22.04` container, so that the binary needs glibc 2.35 at most; the job fails if it needs more. Then `melodico-<version>-<x86_64\|aarch64>-linux.tar.gz` with the binary, `LICENSE`, `README.md` and the examples of `deploy/` (configuration, environment file, systemd unit) |
| Image | The [Dockerfile](../Dockerfile) built natively for `linux/amd64` and `linux/arm64`, each pushed to GHCR by digest, untagged |
| Image tags | After the tests: one multi-arch manifest `ghcr.io/selfhost-it/melodico:<version>`, which also moves `:latest`, release candidates included; a stable version also moves `:<major>.<minor>`. Then the same manifest, copied as it is (no new build), to `docker.io/slfhst/melodico` with the same tags; each tag checked for the digest of GHCR, `linux/amd64` and `linux/arm64` |
| Pull and run | `docker pull` and `melodico --version` of the new tag on amd64 and arm64, from GHCR with login and from Docker Hub without login |
| GitHub Release | The archives, `SHA256SUMS` and, as notes, the section of the version in `CHANGELOG.md` and the `docker pull` of Docker Hub, then of GHCR; a release candidate is a pre-release |

The workflow takes the GHCR image name from the owner of the repository, in lowercase; the Docker Hub image is
`DOCKER_HUB_IMAGE` at its top. The steps that hold logic live in
`tools/release-ci`. A tag whose version is not the one of `Cargo.toml`, or that has no section in
`CHANGELOG.md`, fails before anything is published.
