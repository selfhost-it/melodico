# The NixOS module: services.melodico runs melodico as a hardened systemd service. See docs/deployment/nixos.md.
# The flake passes the package of this flake as the default of services.melodico.package.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  inherit (lib) mkOption types;
  cfg = config.services.melodico;
  settingsFormat = pkgs.formats.toml { };

  # A secret file: an absolute path outside the Nix store. systemd reads it (LoadCredential), so it can stay
  # readable by root only; it is never copied to the store.
  secretFile =
    description:
    mkOption {
      type = types.nullOr (
        types.pathWith {
          inStore = false;
          absolute = true;
        }
      );
      default = null;
      example = "/run/secrets/melodico";
      inherit description;
    };
  # A directory of the host, given as a string so that it is not copied to the store.
  dir =
    default: description:
    mkOption {
      type = if default == null then types.nullOr types.str else types.str;
      inherit default description;
    };

  # Name of the credential, the option with its file, the key of the TOML that points to it.
  secrets = lib.filter (s: s.file != null) [
    {
      name = "master-key";
      file = cfg.masterKeyFile;
      key = [ "master_key_file" ];
    }
    {
      name = "oidc-client-secret";
      file = cfg.oidc.clientSecretFile;
      key = [
        "oidc"
        "client_secret_file"
      ];
    }
    {
      name = "initial-admin-password";
      file = cfg.initialAdmin.passwordFile;
      key = [
        "initial_admin"
        "password_file"
      ];
    }
  ];
  # $CREDENTIALS_DIRECTORY of the unit: systemd copies the secrets there, readable by the service only.
  credentials = "/run/credentials/melodico.service";

  configFile = settingsFormat.generate "melodico.toml" (
    lib.filterAttrsRecursive (_: v: v != null) cfg.settings
  );
  port = lib.toInt (lib.last (lib.splitString ":" cfg.settings.listen));
  roots = {
    music = cfg.musicDir;
    audiobooks = cfg.audiobooksDir;
  };
  library = lib.filter (d: d != null) [
    roots.music
    roots.audiobooks
  ];

  # A write exception must identify exactly one configured library. Never let it
  # encompass the state directory, the other library or the entire filesystem.
  separate =
    a: b:
    let
      prefix = path: (lib.removeSuffix "/" path) + "/";
    in
    !(lib.hasPrefix (prefix a) (prefix b) || lib.hasPrefix (prefix b) (prefix a));
  validDir =
    path:
    lib.hasPrefix "/" path
    && path != "/"
    && builtins.match ".*[[:cntrl:]].*" path == null
    && lib.all (
      part:
      !lib.elem part [
        ""
        "."
        ".."
      ]
    ) (lib.tail (lib.splitString "/" (lib.removeSuffix "/" path)));
  writable = map (
    name:
    let
      path = roots.${name};
      others = lib.filter (d: d != null) (lib.attrValues (removeAttrs roots [ name ])) ++ [
        cfg.dataDir
        "/var/lib/melodico"
      ];
    in
    assert lib.assertMsg (path != null) "services.melodico.writableLibraries requires ${name}Dir.";
    assert lib.assertMsg (
      lib.all validDir ([ path ] ++ others) && lib.all (separate path) others
    ) "services.melodico.${name}Dir must be a separate, absolute, normalized library path.";
    path
  ) (lib.unique cfg.writableLibraries);
  # Each path is one literal systemd argument, including spaces and percent signs.
  unitPath =
    path:
    if builtins.match "-?/[[:alnum:]_./+-]+" path != null then
      path
    else
      builtins.toJSON (lib.replaceStrings [ "%" ] [ "%%" ] path);
  # A missing folder should not prevent the service from starting.
  optionalPath = path: unitPath "-${path}";
  # ProtectHome hides these folders: read-only instead if one of the folders of melodico is there.
  underHome = lib.any (
    d:
    lib.any (home: lib.hasPrefix home d) [
      "/home/"
      "/root/"
      "/run/user/"
    ]
  ) (library ++ [ cfg.dataDir ]);
in
{
  options.services.melodico = {
    enable = lib.mkEnableOption "melodico, a self-hosted music server";

    package = mkOption {
      type = types.package;
      defaultText = lib.literalMD "the `melodico` package of the melodico flake";
      description = "The melodico package.";
    };

    settings = mkOption {
      default = { };
      description = ''
        The content of `melodico.toml`: every key is in docs/configuration.md. The file goes to the Nix
        store, read-only: put secrets in `environmentFile` or in the `*File` options, never here.
      '';
      example = {
        public_url = "https://musica.example.org";
        trusted_proxies = [ "127.0.0.1/32" ];
        log.format = "json";
      };
      type = types.submodule {
        freeformType = settingsFormat.type;
        options = {
          listen = mkOption {
            type = types.str;
            default = "0.0.0.0:4747";
            description = "Address and port of the HTTP server. `openFirewall` opens this port.";
          };
          public_url = mkOption {
            type = types.nullOr types.str;
            default = null;
            example = "https://musica.example.org";
            description = "The address users reach melodico at: `http://` or `https://`, the host and an optional port, no path.";
          };
        };
      };
    };

    dataDir = dir "/var/lib/melodico" ''
      Database, caches, backups and secrets. The default is the StateDirectory of the service; another
      folder is created for `user`.
    '';
    musicDir = dir null "Your music. Read-only by default.";
    audiobooksDir = dir null "Your audiobooks. Read-only by default.";
    writableLibraries = mkOption {
      type = types.listOf (types.enum (lib.attrNames roots));
      default = [ ];
      example = [ "music" ];
      description = ''
        Libraries where the service may write companion files. Set the corresponding
        directory option and give the service user write access to the folder.
      '';
    };

    masterKeyFile = secretFile ''
      File with the master key of the stored secrets (32 bytes, raw, base64 or hex). If no key is supplied
      here or through the environment, melodico creates `secrets/master.key` in `dataDir`.
    '';
    oidc.clientSecretFile = secretFile ''
      File with the OIDC client secret. The rest of the `[oidc]` section goes in `settings.oidc`.
    '';
    initialAdmin.passwordFile = secretFile ''
      File with the password of the first admin. The username goes in `settings.initial_admin.username`.
    '';
    environmentFile = secretFile ''
      Environment file of the service, `KEY=value` lines read by systemd (`EnvironmentFile=`): the
      secrets as `MELODICO_MASTER_KEY`, `MELODICO_OIDC__CLIENT_SECRET` and
      `MELODICO_INITIAL_ADMIN__PASSWORD`, and any other `MELODICO_*` setting. See
      deploy/melodico.env.example. Give a secret here or in its `*File` option, not in both.
    '';

    user = mkOption {
      type = types.str;
      default = "melodico";
      description = "User of the service. The default user is created.";
    };
    group = mkOption {
      type = types.str;
      default = "melodico";
      description = "Group of the service. The default group is created.";
    };
    extraGroups = mkOption {
      type = types.listOf types.str;
      default = [ ];
      example = [ "music" ];
      description = "Supplementary groups of the service, for example to read the music.";
    };

    openFirewall = mkOption {
      type = types.bool;
      default = false;
      description = "Open the port of `settings.listen` in the firewall.";
    };
  };

  config = lib.mkIf cfg.enable {
    services.melodico.settings = lib.mkMerge (
      [
        # Only the folders that are set: the TOML type of settings takes no null.
        (lib.filterAttrs (_: v: v != null) {
          data_dir = cfg.dataDir;
          music_dir = cfg.musicDir;
          audiobooks_dir = cfg.audiobooksDir;
        })
      ]
      ++ map (s: lib.setAttrByPath s.key "${credentials}/${s.name}") secrets
    );

    users.users = lib.mkIf (cfg.user == "melodico") {
      melodico = {
        isSystemUser = true;
        inherit (cfg) group;
      };
    };
    users.groups = lib.mkIf (cfg.group == "melodico") { melodico = { }; };

    # The default dataDir is the StateDirectory of the service.
    systemd.tmpfiles.rules = lib.optional (
      cfg.dataDir != "/var/lib/melodico"
    ) "d ${cfg.dataDir} 0700 ${cfg.user} ${cfg.group} -";

    networking.firewall.allowedTCPPorts = lib.optional cfg.openFirewall port;

    systemd.services.melodico = {
      description = "melodico music server";
      wantedBy = [ "multi-user.target" ];
      wants = [ "network-online.target" ];
      after = [ "network-online.target" ];
      # ReadOnlyPaths does not reach a file system mounted later (NFS, automount): wait for the mounts.
      unitConfig.RequiresMountsFor = map unitPath (library ++ [ cfg.dataDir ]);
      # Transcoding; ffmpeg_path and ffprobe_path default to a bare name, looked up in PATH.
      path = [ pkgs.ffmpeg-headless ];
      # Fixed malloc thresholds: glibc gives freed memory back to the system (docs/configuration.md#memory).
      environment.GLIBC_TUNABLES = lib.mkDefault "glibc.malloc.mmap_threshold=1048576:glibc.malloc.trim_threshold=1048576";
      serviceConfig = {
        ExecStart = "${lib.getExe cfg.package} --config ${configFile} serve";
        User = cfg.user;
        Group = cfg.group;
        SupplementaryGroups = cfg.extraGroups;
        LoadCredential = map (s: "${s.name}:${toString s.file}") secrets;
        EnvironmentFile = lib.optional (cfg.environmentFile != null) (toString cfg.environmentFile);
        Restart = "on-failure";

        # Sandbox: `systemd-analyze security melodico` stays under 3.0, and the NixOS test checks it.
        StateDirectory = "melodico";
        StateDirectoryMode = "0700";
        UMask = "0077";
        ProtectSystem = "strict";
        ReadWritePaths =
          lib.optional (cfg.dataDir != "/var/lib/melodico") (unitPath cfg.dataDir)
          ++ map optionalPath writable;
        ReadOnlyPaths = map optionalPath (lib.subtractLists writable library);
        ProtectHome = if underHome then "read-only" else true;
        PrivateTmp = true;
        PrivateDevices = true;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ];
        SystemCallFilter = [
          "@system-service"
          "~@privileged @resources"
        ];
        SystemCallErrorNumber = "EPERM";
        SystemCallArchitectures = "native";
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectKernelLogs = true;
        ProtectControlGroups = true;
        ProtectClock = true;
        ProtectHostname = true;
        ProtectProc = "invisible";
        ProcSubset = "pid";
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        RemoveIPC = true;
      };
    };
  };
}
