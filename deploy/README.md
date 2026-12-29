# deploy/

Deployment files: example configuration, environment file, systemd unit and Compose file.

- `install.sh` installs or updates the [Linux systemd service](../docs/deployment/linux.md).
- `melodico.toml.example`: all TOML settings, with only the required `data_dir` enabled; see [docs/configuration.md](../docs/configuration.md).
- `melodico.env.example`: the secrets and the Authentik settings as `MELODICO_*` variables, in the
  `KEY=value` format that Docker Compose (`env_file:`), systemd (`EnvironmentFile=`) and the NixOS module
  (`services.melodico.environmentFile`) read. See [docs/configuration.md](../docs/configuration.md#secrets).
- `melodico.service`: an example systemd unit for the binary, with `EnvironmentFile=` and
  `GLIBC_TUNABLES`, which lets glibc give freed memory back to the system
  ([docs/configuration.md](../docs/configuration.md#memory)).
- `docker-compose.yml`: an example Compose file for the published image `slfhst/melodico`, built by the
  [Dockerfile](../Dockerfile); see
  [docs/deployment/docker.md](../docs/deployment/docker.md) and
  [docs/deployment/reverse-proxy.md](../docs/deployment/reverse-proxy.md).
