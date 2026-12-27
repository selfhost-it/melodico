# The checks of `nix flake check`: format, clippy, tests, cargo-deny, the package itself, the NixOS
# module in a VM and its TOML with one library folder.
# They build in the dev profile, with dependencies of their own. See nix/README.md.
{
  pkgs,
  crate,
  module,
}:
let
  inherit (crate)
    craneLib
    src
    commonArgs
    ;
  # The dev profile: in the release profile of the package (thin LTO, one codegen unit)
  # every test binary takes minutes to link, and the links in parallel run a small build machine out of memory.
  devArgs = commonArgs // {
    CARGO_PROFILE = "dev";
  };
  # The tests of melodico-server serve the web app. Nothing reuses the target directory of a check.
  withDeps =
    devArgs
    // crate.webArgs
    // {
      cargoArtifacts = craneLib.buildDepsOnly devArgs;
      doInstallCargoArtifacts = false;
    };
in
{
  inherit (crate) melodico;
  fmt = craneLib.cargoFmt { inherit (commonArgs) src pname version; };
  clippy = craneLib.cargoClippy (
    withDeps // { cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings"; }
  );
  # The media tests and synthlib call these tools. The Deezer client loads the CA certificates of
  # the system when it starts, even for the fake servers of its tests: cacert provides them.
  nextest = craneLib.cargoNextest (
    withDeps
    // {
      # One retry: a test that depends on time can fail on a busy machine.
      cargoNextestExtraArgs = "--workspace --retries 1";
      # The test binaries with debug info fill about 25 GB, more than a small build machine has free after the
      # other checks, and the linker fails; without it, about 10 GB.
      CARGO_PROFILE_DEV_DEBUG = "0";
      CARGO_INCREMENTAL = "0";
      nativeBuildInputs = with pkgs; [
        ffmpeg
        wavpack
        monkeysAudio
        cacert
      ];
    }
  );
  # Licenses, bans and sources only: the advisory database needs the network: run cargo deny check for it.
  deny = craneLib.cargoDeny {
    inherit src;
    inherit (commonArgs) pname version;
    cargoDenyChecks = "bans licenses sources";
  };
  nixos = import ./nixos-test.nix { inherit pkgs module; };
  # The module with one library folder, the other, or both: it evaluates, and the TOML has only the folders
  # that are set. Evaluation and a grep, no VM.
  module-folders =
    let
      toml =
        folders:
        let
          inherit
            (pkgs.nixos {
              imports = [ module ];
              services.melodico = folders // {
                enable = true;
                # Only the TOML matters here: a stub, so that melodico is not built.
                package = pkgs.writeShellScriptBin "melodico" "";
              };
            })
            config
            ;
        in
        # ExecStart is "<melodico> --config <melodico.toml> serve".
        pkgs.lib.elemAt (pkgs.lib.splitString " " config.systemd.services.melodico.serviceConfig.ExecStart) 2;
      music = "/srv/music";
      audiobooks = "/srv/audiobooks";
    in
    pkgs.runCommand "module-folders" { } ''
      check() {
        keys=$(grep -o '^[a-z_]*_dir' "$1" | sort | tr '\n' ' ')
        [ "$keys" = "$2" ] || { echo "$1: folders '$keys', expected '$2'"; cat "$1"; exit 1; }
      }
      check ${toml { musicDir = music; }} "data_dir music_dir "
      check ${toml { audiobooksDir = audiobooks; }} "audiobooks_dir data_dir "
      check ${
        toml {
          musicDir = music;
          audiobooksDir = audiobooks;
        }
      } "audiobooks_dir data_dir music_dir "
      touch $out
    '';
}
