# NixOS

The flake of melodico has a NixOS module, `nixosModules.default`: `services.melodico` runs melodico as a systemd
service, configured in Nix. Every key of `melodico.toml` is described in [../configuration.md](../configuration.md).

## Example

`flake.nix` of the host:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    melodico.url = "github:selfhost-it/melodico";
  };

  outputs =
    { nixpkgs, melodico, ... }:
    {
      nixosConfigurations.server = nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        modules = [
          melodico.nixosModules.default
          ./configuration.nix
        ];
      };
    };
}
```

To pin a published release, use a tag such as `github:selfhost-it/melodico/v0.1.0-rc.18`.

Add the service to the host’s existing `configuration.nix`:

```nix
{
  services.melodico = {
    enable = true;
    musicDir = "/srv/music";
    audiobooksDir = "/srv/audiobooks";
    # A group that can read the music and the audiobooks.
    extraGroups = [ "music" ];
    # The reverse proxy on this host reaches melodico on the loopback: the plain HTTP port stays
    # closed to the network. Use openFirewall = true only without a reverse proxy on the host.
    settings = {
      listen = "127.0.0.1:4747";
      public_url = "https://musica.example.org";
      trusted_proxies = [
        "127.0.0.1/32"
        "::1/128"
      ];
    };
  };
  users.groups.music = { };
}
```

From the flake directory, run `sudo nixos-rebuild switch --flake .#server` to start melodico on
port 4747. Use `systemctl status melodico` and `sudo journalctl -u melodico` to check the service.
Configure the [local reverse proxy](reverse-proxy.md#caddy) with the same name as `public_url`.
The music folders need to be readable by the group `music` (for example `chgrp -R music /srv/music` and
`chmod -R g+rX /srv/music`). With no admin preset, the log shows the one-time setup code of the first admin.

## Options

| Option | Default | What |
| --- | --- | --- |
| `enable` | `false` | Run melodico |
| `package` | the `melodico` package of the flake | The package |
| `settings` | `{ }` | The content of `melodico.toml`: any key of [configuration.md](../configuration.md). `listen` (default `"0.0.0.0:4747"`) and `public_url` have options of their own; the others are free |
| `dataDir` | `/var/lib/melodico` | `data_dir`: database, caches, backups, secrets |
| `musicDir` | none | `music_dir` |
| `audiobooksDir` | none | `audiobooks_dir` |
| `writableLibraries` | `[ ]` | Configured libraries that may receive companion files (`"music"` or `"audiobooks"`) |
| `masterKeyFile` | none | `master_key_file`. If no key is supplied through this option or the environment, melodico generates `dataDir/secrets/master.key` |
| `oidc.clientSecretFile` | none | `oidc.client_secret_file`; the rest of `[oidc]` goes in `settings.oidc` |
| `initialAdmin.passwordFile` | none | `initial_admin.password_file`; the username goes in `settings.initial_admin.username` |
| `environmentFile` | none | An environment file, `KEY=value` lines read by systemd (`EnvironmentFile=`): the secrets as `MELODICO_*` variables ([deploy/melodico.env.example](../../deploy/melodico.env.example)) |
| `user`, `group` | `melodico` | User and group of the service; the default ones are created |
| `extraGroups` | `[ ]` | Supplementary groups of the service, for example to read the music |
| `openFirewall` | `false` | Open the port of `settings.listen` |

`dataDir`, `musicDir` and `audiobooksDir` go to the TOML as `data_dir`, `music_dir` and
`audiobooks_dir`: set them here, not in `settings`. The service has ffmpeg and ffprobe in its `PATH`.

The TOML is generated into the Nix store, so it is read-only and readable by every user of the host: it
holds no secret, only the paths of the secret files. melodico refuses a secret in it.

## Secrets

Two ways, one per secret ([configuration.md](../configuration.md#secrets)):

- `environmentFile`: the path of one file on the host with `MELODICO_MASTER_KEY`,
  `MELODICO_OIDC__CLIENT_SECRET`, `MELODICO_INITIAL_ADMIN__PASSWORD` and any other `MELODICO_*`
  setting, the same file as Docker's `env_file:`. systemd reads it as root before it starts melodico,
  so it can stay readable by root only.
- `masterKeyFile`, `oidc.clientSecretFile` and `initialAdmin.passwordFile`: one file per secret.

Both take a path outside the Nix store, written as a string, not as a Nix path (`./secret`), which would
be copied to the store. The same secret in both is an error.

`masterKeyFile`, `oidc.clientSecretFile` and `initialAdmin.passwordFile` take the path of a file on the
host, for example a [sops-nix](https://github.com/Mic92/sops-nix) secret. systemd reads each file at start
(`LoadCredential`) and gives melodico a copy in `/run/credentials/melodico.service/` (the
`$CREDENTIALS_DIRECTORY` of the unit), readable by the service only; the TOML points there. The files can
stay readable by root only, and nothing of them reaches the Nix store. Write the path as a string, not as a
Nix path (`./secret`), which would be copied to the store.

With an environment file (`/etc/melodico/melodico.env`, `chmod 600`, from
[deploy/melodico.env.example](../../deploy/melodico.env.example)):

```nix
{
  services.melodico = {
    environmentFile = "/etc/melodico/melodico.env";
    settings.public_url = "https://musica.example.org";
  };
}
```

With sops-nix, keeping the HTTPS address from the example above:

```nix
{ config, ... }:
{
  sops.secrets.melodico-master-key = { };
  sops.secrets.melodico-oidc-secret = { };
  services.melodico = {
    masterKeyFile = config.sops.secrets.melodico-master-key.path;
    oidc.clientSecretFile = config.sops.secrets.melodico-oidc-secret.path;
    settings.public_url = "https://musica.example.org";
    settings.oidc = {
      issuer_url = "https://auth.example.org/application/o/melodico/";
      client_id = "melodico";
    };
  };
}
```

## Write access

By default the service sees both library roots read-only. To use
[folder storage](../settings.md#data-storage) for music, add this option alongside
`services.melodico.musicDir` in `configuration.nix`.

```nix
services.melodico.writableLibraries = [ "music" ];
```

Use `[ "audiobooks" ]` for audiobooks alone or `[ "music" "audiobooks" ]` for both.
Each entry requires the matching `musicDir` or `audiobooksDir`. Use separate absolute
directories with no `.` or `..` components. Keep each library separate from the data
directory and avoid symlinks. The module preserves `ProtectSystem=strict` and leaves
unselected libraries in `ReadOnlyPaths`.

The host mount must also allow writes. Grant the service user read, write and traversal
rights on the selected folder and relevant subfolders. The option never changes ownership
or permissions. Apply the configuration with `sudo nixos-rebuild switch` (with
`--flake .#server` for the example above). In **Settings → Configuration → Data storage**,
choose **Check again**. If only file permissions changed, recheck without rebuilding.

## Hardening

The service runs as `user`, with no capabilities, in a systemd sandbox: `systemd-analyze security melodico`
stays under 3.0 ("OK").

- `ProtectSystem=strict` makes the system read-only. The service can write to its private temporary
  directories and `/var/lib/melodico` (`StateDirectory=melodico`). A custom `dataDir` is also writable
  through `ReadWritePaths`. Only libraries selected in `writableLibraries` join that list.
- `RequiresMountsFor` on the three folders: the service starts after their mounts (a NAS share, an
  automount), so the configured access restrictions cover them. If a mount fails, melodico does not start.
- `ProtectHome=true`, or `read-only` when one of the folders is under `/home`, `/root` or `/run/user`.
- `PrivateTmp`, `PrivateDevices`, `NoNewPrivileges`, `CapabilityBoundingSet=` (empty),
  `RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX`, `SystemCallFilter=@system-service` without
  `@privileged` and `@resources`, `UMask=0077`, and the `Protect*`/`Restrict*` options of the kernel,
  clock, host name, processes, namespaces and realtime.

The service also sets `GLIBC_TUNABLES` with fixed malloc thresholds, so that glibc gives freed memory back to
the system ([configuration.md](../configuration.md#memory)). Override it with
`systemd.services.melodico.environment.GLIBC_TUNABLES`.

A port under 1024 in `settings.listen` needs a capability that the service does not have: use a reverse
proxy in front of the default port.

A [database restore](../backup.md#restore) exits with code 75. The module sets
`Restart = "on-failure"` so systemd starts melodico again to finish the restore. If you disable
automatic restarts, run `systemctl start melodico` yourself.

## Test

`checks.<system>.module-folders` evaluates the module with different library combinations,
checks the generated TOML and access lists and rejects missing or overlapping write targets.

`checks.<system>.nixos` (`nix/nixos-test.nix`) boots a NixOS VM with both library folders,
the default listen address, `openFirewall = true`, a master key in a file and the first admin's
password in `environmentFile`,
adds a minimal synthetic library (one FLAC made by ffmpeg) and checks that:

- `/healthz` answers and the database is in `/var/lib/melodico`;
- melodico reads the music and audiobook folders, and cannot write there, even as root in its mount namespace,
  although the files are writable by its group;
- the first admin is created with the password of the environment file;
- the TOML is in the Nix store, read-only, points to `/run/credentials/melodico.service/master-key` and holds
  no secret, and neither does the unit, which has `EnvironmentFile=`;
- `systemd-analyze security melodico` is under 3.0;
- the melodico process runs with the `GLIBC_TUNABLES` of the module.

```sh
nix build .#checks.x86_64-linux.nixos -L
```

`nix flake check` runs it with the other checks. The test needs KVM: without `/dev/kvm` (a virtual machine without
nested virtualization) Nix refuses to build it, for the missing `kvm` system feature. Where `/dev/kvm` exists but the
Nix build users cannot open it, as on Debian (`root:kvm`, mode 0660, the build users outside the `kvm` group), qemu
falls back to emulation: the test takes about 5 minutes on an idle machine and, on a busy one, can fail with
`Shell did not start in time` (the test driver waits 300 s for the shell of its VM). To give the build users the
access NixOS gives by default, write this rule to `/etc/udev/rules.d/60-kvm.rules`, after the distribution's
`50-udev-default.rules`:

```
KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"
```

Then apply it with `sudo udevadm control --reload && sudo udevadm trigger --name-match=kvm`, or reboot.
