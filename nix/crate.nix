# The `melodico` binary, built with crane: the dependencies build once, in a derivation of their own
# (`cargoArtifacts`) that the package reuses. `melodico-aarch64` and the checks (nix/checks.nix, dev
# profile) build dependencies of their own. See nix/README.md.
{
  pkgs,
  crane,
  rev ? null,
}:
let
  inherit (pkgs) lib;
  craneLib = (crane.mkLib pkgs).overrideToolchain (
    p: p.rust-bin.fromRustupToolchainFile ../rust-toolchain.toml
  );

  # What cargo and the tests read, and nothing else: an edit elsewhere rebuilds nothing.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      (craneLib.fileset.commonCargoSources ../.)
      ../.sqlx
      ../crates/melodico-core/migrations
      ../tools/synthlib/catalog
      ../crates/melodico-providers/tests/fixtures
      ../crates/melodico-server/tests/fixtures
      # The snapshot of the REST API schema, compared with the code (src/openapi/tests.rs).
      ../web/openapi.json
      ../rustfmt.toml
      ../deny.toml
      # Read by the tests that keep the docs in step with the code.
      ../docs/configuration.md
      ../docs/collection
      ../deploy/melodico.toml.example
      ../deploy/melodico.env.example
    ];
  };

  # The web app (web/), built with pnpm from its lock file; the binary embeds it (MELODICO_WEB_DIST).
  web = pkgs.stdenv.mkDerivation (finalAttrs: {
    pname = "melodico-web";
    version = (lib.importJSON ../web/package.json).version;
    src = ../web;
    nativeBuildInputs = with pkgs; [
      nodejs_24
      pnpm
      pnpmConfigHook
      pnpmBuildHook
    ];
    # The dependencies of pnpm-lock.yaml: update the hash when the lock file changes (nix/README.md).
    pnpmDeps = pkgs.fetchPnpmDeps {
      inherit (finalAttrs) pname version src;
      inherit (pkgs) pnpm;
      fetcherVersion = 5;
      hash = "sha256-gKMHR+MyKlJTlZIgIaV3++kJR2Jrb2lI/bTATFZNj1c=";
    };
    installPhase = "cp -r build $out";
  });
  # Only what builds melodico-server: the dependencies do not rebuild when the web app changes.
  webArgs = {
    MELODICO_WEB_DIST = web;
  };

  commonArgs = {
    inherit src;
    pname = "melodico";
    version = (lib.importTOML ../Cargo.toml).workspace.package.version;
    strictDeps = true;
    # The query cache .sqlx/ stands in for a database at build time.
    SQLX_OFFLINE = "true";
  };

  meta = {
    description = "Lightweight, self-hosted music server";
    license = lib.licenses.agpl3Plus;
    mainProgram = "melodico";
    platforms = [
      "x86_64-linux"
      "aarch64-linux"
    ];
  };

  # The melodico binary alone: the tests run in the checks. BUILD_COMMIT goes to the binary only, not to
  # commonArgs: the dependencies and the checks do not rebuild on every commit.
  binary =
    args:
    craneLib.buildPackage (
      commonArgs
      // webArgs
      // {
        cargoExtraArgs = "--locked --package melodico-server";
        doCheck = false;
        inherit meta;
      }
      # 12 characters, as git rev-parse --short=12 in crates/melodico-server/build.rs.
      // lib.optionalAttrs (rev != null) { BUILD_COMMIT = builtins.substring 0 12 rev; }
      // args
    );

  # aarch64 on an x86_64 host. The cross C toolchain goes by full path, for the aarch64 target only:
  # its setup hook would point CC and AR at the aarch64 tools for the build scripts too.
  crossCc = pkgs.pkgsCross.aarch64-multiplatform.stdenv.cc;
  crossBin = name: "${crossCc}/bin/${crossCc.targetPrefix}${name}";
  aarch64Env = {
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = crossBin "cc";
    # Compilers for crates with C code (cc-rs).
    CC_aarch64_unknown_linux_gnu = crossBin "cc";
    CXX_aarch64_unknown_linux_gnu = crossBin "c++";
    AR_aarch64_unknown_linux_gnu = "${crossCc.bintools}/bin/${crossCc.targetPrefix}ar";
  };
  aarch64Args =
    commonArgs
    // aarch64Env
    // {
      CARGO_BUILD_TARGET = "aarch64-unknown-linux-gnu";
      doCheck = false;
    };
in
rec {
  inherit
    craneLib
    src
    commonArgs
    aarch64Env
    web
    webArgs
    ;
  cargoArtifacts = craneLib.buildDepsOnly commonArgs;
  melodico = binary { inherit cargoArtifacts; };
  melodico-aarch64 = binary (
    aarch64Args
    // {
      cargoArtifacts = craneLib.buildDepsOnly aarch64Args;
      # cargo strips already (profile.release), and the strip of the host cannot read aarch64.
      dontStrip = true;
    }
  );
}
