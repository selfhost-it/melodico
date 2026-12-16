# checks.<system>.nixos: services.melodico in a NixOS VM, configured as the example of
# docs/deployment/nixos.md, with a master key in a file and the first admin's password in the
# environment file. See nix/README.md.
{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "melodico";

  nodes.machine =
    { lib, pkgs, ... }:
    {
      imports = [ module ];
      services.melodico = {
        enable = true;
        musicDir = "/srv/music";
        audiobooksDir = "/srv/audiobooks";
        extraGroups = [ "music" ];
        openFirewall = true;
        masterKeyFile = "/run/secrets/melodico-master-key";
        environmentFile = "/run/secrets/melodico.env";
        settings = {
          public_url = "https://musica.example.org";
          initial_admin.username = "admin";
          trusted_proxies = [
            "127.0.0.1/32"
            "::1/128"
          ];
        };
      };
      users.groups.music = { };
      # The test starts melodico once the library and the secret exist.
      systemd.services.melodico.wantedBy = lib.mkForce [ ];
      environment.systemPackages = [ pkgs.ffmpeg-headless ];
    };

  testScript = ''
    import re

    machine.wait_for_unit("multi-user.target")

    # A minimal synthetic library, writable by the group music: only the sandbox keeps melodico out.
    machine.succeed(
        "mkdir -p /srv/music/Synth/Album /srv/audiobooks",
        "ffmpeg -loglevel error -f lavfi -i sine=frequency=440:duration=1"
        + " -metadata artist=Synth -metadata album=Album -metadata title=La /srv/music/Synth/Album/01.flac",
        "chown -R root:music /srv/music /srv/audiobooks",
        "chmod -R u=rwX,g=rwX,o= /srv/music /srv/audiobooks",
        "install -d -m 0700 /run/secrets",
        "head -c 32 /dev/urandom | base64 > /run/secrets/melodico-master-key",
        "chmod 0400 /run/secrets/melodico-master-key",
        "echo MELODICO_INITIAL_ADMIN__PASSWORD=env-file-password-42 > /run/secrets/melodico.env",
        "chmod 0400 /run/secrets/melodico.env",
    )

    machine.succeed("systemctl start melodico")
    machine.wait_for_unit("melodico.service")
    machine.wait_for_open_port(4747)
    machine.succeed("curl -sf http://127.0.0.1:4747/healthz")
    machine.succeed("test -f /var/lib/melodico/melodico.db")

    with subtest("the environment file gives the first admin's password"):
        machine.wait_until_succeeds("journalctl -u melodico | grep -F 'initial_admin: created the first admin'")
        machine.fail("journalctl -u melodico | grep -F 'env-file-password-42'")

    with subtest("the music is readable and read-only"):
        machine.fail("journalctl -u melodico | grep -E '(music|audiobooks)_dir: '")
        pid = machine.succeed("systemctl show -p MainPID --value melodico").strip()
        # Even root, in the mount namespace of the service.
        for folder in ["/srv/music", "/srv/audiobooks"]:
            machine.fail(f"nsenter -t {pid} -m touch {folder}/x")
        machine.fail(f"nsenter -t {pid} -m touch /srv/music/Synth/Album/01.flac")
        # A music folder on a later mount (a NAS) is mounted before melodico starts.
        mounts = machine.succeed("systemctl show -p RequiresMountsFor --value melodico").split()
        for folder in ["/srv/music", "/srv/audiobooks", "/var/lib/melodico"]:
            assert folder in mounts, mounts

    with subtest("the configuration is in the store, read-only, without secrets"):
        config = machine.succeed("systemctl cat melodico | grep -o -- '--config [^ ]*'").split()[1]
        assert config.startswith("/nix/store/"), config
        machine.fail(f"touch {config}", f"nsenter -t {pid} -m touch {config}")
        machine.succeed(f"grep -F '/run/credentials/melodico.service/master-key' {config}")
        key = machine.succeed("cat /run/secrets/melodico-master-key").strip()
        machine.fail(f"grep -F '{key}' {config} /etc/systemd/system/melodico.service")
        machine.fail(f"grep -F 'env-file-password-42' {config} /etc/systemd/system/melodico.service")
        machine.succeed("grep -F 'EnvironmentFile=/run/secrets/melodico.env' /etc/systemd/system/melodico.service")

    with subtest("systemd-analyze security is under 3.0"):
        report = machine.succeed("systemd-analyze security --no-pager melodico.service")
        print(report)
        level = re.search(r"Overall exposure level for melodico.service: ([0-9.]+)", report)
        assert level is not None, "no exposure level"
        assert float(level.group(1)) < 3.0, f"exposure {level.group(1)}"

    with subtest("glibc returns freed memory"):
        pid = machine.succeed("systemctl show -p MainPID --value melodico").strip()
        machine.succeed(f"grep -qzFx 'GLIBC_TUNABLES=glibc.malloc.mmap_threshold=1048576:glibc.malloc.trim_threshold=1048576' /proc/{pid}/environ")

    machine.succeed("systemctl stop melodico")
  '';
}
