# Install melodico on Linux with systemd

The [installer](../../deploy/install.sh) downloads the Linux archive from the
[GitHub Release](https://github.com/selfhost-it/melodico/releases) over HTTPS, verifies its
SHA-256 checksum against the release's `SHA256SUMS`, then installs a system service.

## Requirements

- Linux on x86_64 or ARM64 (aarch64), glibc 2.35 or later. Debian 12 and 13, Ubuntu 22.04 and
  newer and Raspberry Pi OS Bookworm (64-bit) meet the requirement. Check with
  `getconf GNU_LIBC_VERSION`. Archives before 0.1.0-rc.16 may require glibc 2.39.
- A running systemd, root access, Bash, curl, tar, sha256sum and the standard system administration
  commands including useradd and runuser. For musl, an older glibc or a host without systemd, see
  [Docker](docker.md).

## Install

On the server, run

```sh
curl -fsSL https://raw.githubusercontent.com/selfhost-it/melodico/main/deploy/install.sh | sudo bash
```

To inspect the script before running it, download it into a private directory first.

```sh
curl -fsSL https://raw.githubusercontent.com/selfhost-it/melodico/main/deploy/install.sh -o install.sh
less install.sh
sudo bash install.sh
```

The version in the script follows releases, including release candidates. If the archive is
still being built, wait a few minutes or choose a published version with
`sudo bash install.sh --version 0.1.0-rc.16`. To use a trusted HTTPS mirror, set
`MELODICO_RELEASE_BASE` in the installer's environment to the directory containing the
`v<version>/` directories. The mirror supplies both the binary and the checksum.

### Questions

Press Enter to accept a default. A variable already in the installer's environment answers
its question. With `--yes` or no terminal, all unanswered questions take their defaults.
Use absolute paths to the library folders and a fixed port other than zero.

| Question | Variable | Default |
| --- | --- | --- |
| Music folder | `MELODICO_MUSIC_DIR` | None |
| Audiobooks folder | `MELODICO_AUDIOBOOKS_DIR` | None |
| Listen address and TCP port | `MELODICO_LISTEN` | `0.0.0.0:4747` on all IPv4 interfaces. Use `127.0.0.1:4747` for a reverse proxy on the same host |
| Public address | `MELODICO_PUBLIC_URL` | None. For HTTPS use the origin, for example `https://music.example.org` |
| First admin | `MELODICO_INITIAL_ADMIN__USERNAME` | Blank for a one-time setup code |
| Password, entered twice with typing hidden | `MELODICO_INITIAL_ADMIN__PASSWORD` | Required for a preset admin unless `MELODICO_INITIAL_ADMIN__PASSWORD_FILE` is set. Use 10 to 128 characters, different from the username even ignoring case |

For an unattended install with a setup code, export the settings in a root shell and run

```sh
export MELODICO_MUSIC_DIR=/srv/music
bash install.sh --yes
```

Keep passwords and keys out of command lines and shell history. On first install, the
installer copies nonempty `MELODICO_*` settings from its environment, including OIDC and AI settings. It manages its own
configuration path and omits `MELODICO_CONFIG` and `MELODICO_RELEASE_BASE`. To add services later,
use the **Linux (systemd)** tab of the [configuration guide](../settings.md#configuration-guide).

The installer preserves interior spaces, `#`, `$` and interior quotes. It refuses line breaks,
backslashes, a leading quote or leading or trailing whitespace. It quotes numeric usernames
and OIDC client IDs so they remain text. See [configuration](../configuration.md#environment-variables)
for other types and values.

## First start

1. The installer checks the downloaded program and its configuration with systemd before enabling
   the service. If ffmpeg or ffprobe is missing, it offers to install the ffmpeg package with
   apt-get, dnf, pacman or zypper. For an unattended install, install the package yourself for
   transcoding, track waveforms and audiobook scanning.
2. Open the address printed at the end. On a trusted network, allow the chosen TCP port through
   the firewall for your devices. Use [HTTPS with a reverse proxy](reverse-proxy.md) before
   making the service available over the internet.
3. Enter the setup code to create the first admin. To find the current code again, run
   `sudo journalctl -u melodico _SYSTEMD_INVOCATION_ID=$(systemctl show -p InvocationID --value melodico) | grep 'Setup code'`.
   If logging suppresses warnings, set `MELODICO_LOG=warn` in the environment file, restart
   the service and check the new log. With a preset admin, sign in
   directly. After a successful first start the script removes the inline password and username
   from the environment file. If you supplied a password file, the username and file setting stay.
   If startup failed, check the environment file, fix the problem and run `sudo systemctl restart melodico`.
   Remove inline credentials once the account exists. Running the installer again for the same
   version does not restart the service.
4. Back up the master key and configuration with your [data](../backup.md). If you supplied
   `MELODICO_MASTER_KEY` or `MELODICO_MASTER_KEY_FILE`, save that key or file securely.
   Otherwise the generated key lives in `secrets/master.key` under the data directory.

### Installed files

| Path | Contents |
| --- | --- |
| `/usr/local/bin/melodico` | Program, mode 0755 |
| `/etc/melodico/melodico.toml` | Release example with the data directory set, mode 0644 |
| `/etc/melodico/melodico.env` | Settings and secrets, root only, mode 0600 |
| `/etc/systemd/system/melodico.service` | [Service unit](../../deploy/melodico.service) |
| `/var/lib/melodico` | Database, artwork, backups and `secrets/master.key`, private to the service |

A custom `MELODICO_DATA_DIR` must be an absolute path. The installer refuses a first install
over an existing database. The service can write to `/var/lib/melodico` by default. For another
path, grant the service user write access and allow it in a systemd drop-in with
`ReadWritePaths=` before the first start.

The system user and group are both `melodico`. If you already created the user without the
group, run `sudo groupadd --system melodico` before installing.
Give the user read and traversal access to the
library directories and traversal access to their parents. For example, if the `music` group
already has that access, run `sudo usermod -aG music melodico`, restart with
`sudo systemctl restart melodico` and choose **Scan now** in **Settings → Library management**.
The installer leaves library permissions unchanged.

### Write access

The unit uses `ProtectSystem=strict`. For [folder storage](../settings.md#data-storage), make
sure the host mount allows writes and the service user has read, write and traversal rights
on the selected root and relevant subfolders. In `sudo systemctl edit melodico`, allow just
the desired directory. For example, for music at `/srv/music` add the following drop-in.

```ini
[Service]
ReadWritePaths=-/srv/music
```

Use the actual library path. To enable writes for audiobooks, add a separate line with their
path. Preserve any custom data directory exception. The leading `-` lets the service start
if the library path is missing. In that case, mount the library and restart the service
so systemd applies the write exception. Run `sudo systemctl restart melodico` after changing
the unit or group membership. Choose **Check again** under
**Settings → Configuration → Data storage**. A change to file permissions alone takes
effect without restarting the service.

## Configure and update

Edit `/etc/melodico/melodico.env` with `sudoedit`, then run

```sh
sudo systemctl restart melodico
sudo systemctl status melodico
sudo journalctl -u melodico -b
```

To [upgrade](../upgrade.md#linux-with-systemd), run the install command again. Existing
configuration stays in place. Keep unit changes in a drop-in with `sudo systemctl edit melodico`.

## Remove the service

If you installed with this script, stop the service and remove the installed program and unit.

```sh
sudo systemctl disable --now melodico
sudo rm /etc/systemd/system/melodico.service /usr/local/bin/melodico
sudo systemctl daemon-reload
```

These steps leave your library, configuration, data, unit backups and drop-ins in place.
Review and back up those files before removing any of them. If you also retire the service account,
first check that no other service needs it and keep the data private. Use `sudo userdel melodico`
without the option that deletes its home directory.
