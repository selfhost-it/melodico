# nix/

The Nix package of melodico and its NixOS module.

| File | Content |
| --- | --- |
| `crate.nix` | The `melodico` binary, built with [crane](https://github.com/ipetkov/crane) |
| `checks.nix` | The checks of `nix flake check` |
| `module.nix` | The NixOS module `services.melodico` (`nixosModules.default`): [docs/deployment/nixos.md](../docs/deployment/nixos.md) |
| `nixos-test.nix` | The NixOS test of the module (`checks.<system>.nixos`) |

## Package

```sh
nix build .#melodico            # or: nix build
./result/bin/melodico --version
```

- crane builds the dependencies once, in a derivation of their own (`cargoArtifacts`): a change to melodico's
  code rebuilds melodico only.
- The toolchain comes from `rust-toolchain.toml`, like the dev shell.
- `SQLX_OFFLINE=true`: the query cache `.sqlx/` stands in for a database at build time. Keep it up to date
  with `tools/sqlx-prepare` ([database guide](../docs/database.md)).
- The source is a file set of what cargo and the tests read (`src` in `crate.nix`): the tests
  also read `docs/configuration.md` and the TOML and environment examples in `deploy/`. A new file
  that the build or a test reads goes in that list.
- Version from `Cargo.toml` (`workspace.package.version`), `meta.license = agpl3Plus`,
  `meta.mainProgram = "melodico"`.
- `melodico --version` shows the commit of the flake (`BUILD_COMMIT`, first 12 characters of `self.rev`).
  A tree with uncommitted changes has no commit: the binary shows `unknown`. Only the binary gets the
  commit, so a new commit rebuilds the binary but not the dependencies or the checks.
- The web app (`web/`) is a derivation of its own, `web` in `crate.nix`: `pnpm build` with the
  dependencies of `web/pnpm-lock.yaml`, fetched by `fetchPnpmDeps`. The binary embeds it through
  `MELODICO_WEB_DIST`; the checks `clippy` and `nextest` get it too, the dependencies of the crate do not.
- When `web/pnpm-lock.yaml` changes, the hash of `pnpmDeps` changes: put any hash in its place, run
  `nix build .#melodico`, and copy the hash that the error shows (`got: sha256-…`).

## Checks

```sh
nix flake check -L
nix build .#checks.x86_64-linux.clippy -L   # one check
```

| Check | What it runs |
| --- | --- |
| `fmt` | `cargo fmt --check` |
| `clippy` | `cargo clippy --workspace --all-targets -- -D warnings`: a warning fails the check |
| `nextest` | `cargo nextest run --workspace --retries 1`, with `ffmpeg`, `wavpack` and `mac` (Monkey's Audio) for the media tests and synthlib |
| `deny` | `cargo deny check bans licenses sources` |
| `melodico` | The package |
| `nixos` | The NixOS module in a VM: [docs/deployment/nixos.md](../docs/deployment/nixos.md#test) |
| `module-folders` | The NixOS module with `musicDir` only, `audiobooksDir` only and both: it evaluates, and the TOML has only the folders that are set |

`clippy` and `nextest` build in the dev profile, with dependencies of their own (`buildDepsOnly`, built
once): in the release profile of the package (thin LTO, one codegen unit) every test binary takes minutes to
link, and on a small build machine the links run it out of memory. The Nix build has no network: the `deny`
check leaves out the RustSec advisories, which need their database; `cargo deny check` in the dev shell
checks them. A file that a test reads and the file set of `crate.nix` leaves out fails `nix flake check`.
`nix flake check` checks the system it runs on.

## aarch64

On an x86_64 host, `melodico-aarch64` cross-compiles the binary for aarch64-linux:

```sh
nix build .#melodico-aarch64 -o result-aarch64
qemu-aarch64 ./result-aarch64/bin/melodico --version   # qemu-user, in the dev shell
```

The cross C toolchain (`pkgsCross.aarch64-multiplatform`) goes to cargo by full path, for the aarch64 target
only: build scripts keep the native compiler. The dev shell reuses the same variables (`aarch64Env`). The
binary is not stripped again: cargo strips it already (`profile.release`), and the host's `strip` cannot read
aarch64 files.

On an aarch64-linux host, `nix build .#melodico` builds natively. Release binaries are built by the release
pipeline.
