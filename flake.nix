{
  description = "melodico: a lightweight, self-hosted music server";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      crane,
      ...
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );
      crate =
        pkgs:
        import ./nix/crate.nix {
          inherit pkgs crane;
          # The commit for melodico --version; a tree with uncommitted changes has none.
          rev = self.rev or null;
        };
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          inherit (crate pkgs) melodico melodico-aarch64;
        in
        {
          inherit melodico;
          default = melodico;
        }
        # Built on x86_64 for aarch64: see nix/README.md.
        // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isx86_64 { inherit melodico-aarch64; }
      );

      # services.melodico, with the package of this flake: see docs/deployment/nixos.md.
      nixosModules.default =
        { lib, pkgs, ... }:
        {
          imports = [ ./nix/module.nix ];
          services.melodico.package = lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.melodico;
        };

      checks = forAllSystems (
        pkgs:
        import ./nix/checks.nix {
          inherit pkgs;
          crate = crate pkgs;
          module = self.nixosModules.default;
        }
      );

      devShells = forAllSystems (
        pkgs:
        let
          inherit (pkgs.stdenv.hostPlatform) isx86_64;
        in
        {
          default = pkgs.mkShell (
            {
              packages =
                with pkgs;
                [
                  (rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
                  cargo-nextest
                  cargo-deny
                  sqlx-cli
                  nodejs_24
                  pnpm
                  ffmpeg
                  pulseaudio # Virtual output for Firefox Web Audio tests.
                  sqlite
                  jq
                  curl
                  rsync
                  git
                  git-cliff
                  actionlint
                  shellcheck
                  python3 # Pseudo-terminal tests for the installer.
                  wavpack
                  monkeysAudio
                ]
                ++ pkgs.lib.optionals isx86_64 [ qemu-user ];

              # Browsers for Playwright come from nixpkgs: keep @playwright/test at playwright-driver.version.
              PLAYWRIGHT_BROWSERS_PATH = pkgs.playwright-driver.browsers;
              PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = "1";
              PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "true";
              PLAYWRIGHT_PULSE_LIB = pkgs.lib.makeLibraryPath [ pkgs.libpulseaudio ];
              # Hosts without fontconfig or a GPU driver (build machines, CI): Chromium needs fonts
              # to lay out text, WebKit (WPE) needs an EGL driver, here Mesa's software one.
              FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; };
              __EGL_VENDOR_LIBRARY_FILENAMES = "${pkgs.mesa}/share/glvnd/egl_vendor.d/50_mesa.json";
              # WebKit plays media with GStreamer (web/tests/player.spec.ts): its core elements, demuxers
              # and decoders, and the fakeaudiosink of gst-plugins-bad as the audio sink, since CI machines often
              # have no audio device.
              GST_PLUGIN_SYSTEM_PATH_1_0 = pkgs.lib.makeSearchPathOutput "lib" "lib/gstreamer-1.0" (
                with pkgs.gst_all_1;
                [
                  gstreamer
                  gst-plugins-base
                  gst-plugins-good
                  gst-plugins-bad
                ]
              );
              GST_PLUGIN_FEATURE_RANK = "fakeaudiosink:MAX";
            }
            # aarch64 builds and runs on x86_64 hosts: the cross toolchain of the package, and qemu.
            // pkgs.lib.optionalAttrs isx86_64 (
              (crate pkgs).aarch64Env // { CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER = "qemu-aarch64"; }
            )
          );
        }
      );
    };
}
