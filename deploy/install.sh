#!/usr/bin/env bash
# Install or update melodico on Linux with systemd. See docs/deployment/linux.md.
if [ -z "${BASH_VERSION:-}" ] || [ "${0##*/}" = sh ]; then
  echo 'Use bash to install melodico. End the command with | sudo bash' >&2
  exit 1
fi

fail() { echo "melodico installer: $*" >&2; exit 1; }

valid_version() {
  local n='(0|[1-9][0-9]*)'
  [[ $1 =~ ^$n\.$n\.$n(-rc\.$n)?$ ]]
}

# Compare numeric parts without converting unbounded version components to shell integers.
older() {
  local LC_ALL=C i
  local -a a b
  IFS=. read -ra a <<<"${1/-rc./.}"
  IFS=. read -ra b <<<"${2/-rc./.}"
  for i in 0 1 2 3; do
    [[ -v a[i] ]] || return 1
    [[ -v b[i] ]] || return 0
    [[ ${a[i]} != "${b[i]}" ]] || continue
    if (( ${#a[i]} == ${#b[i]} )); then [[ ${a[i]} < ${b[i]} ]]
    else (( ${#a[i]} < ${#b[i]} )); fi
    return
  done
  return 1
}

platform() {
  local libc command
  [[ $(uname -s) == Linux ]] || fail 'Linux is required. Try Docker.'
  arch=$(uname -m)
  case $arch in
    x86_64|aarch64) ;;
    arm64) arch=aarch64 ;;
    *) fail "Unsupported architecture $arch. Use x86_64 or aarch64." ;;
  esac
  libc=$(getconf GNU_LIBC_VERSION 2>/dev/null || echo 'musl or unknown')
  if ! [[ $libc =~ ^glibc\ ([0-9]+)\.([0-9]+) ]] ||
    (( BASH_REMATCH[1] < 2 || (BASH_REMATCH[1] == 2 && BASH_REMATCH[2] < 35) )); then
    fail "Found $libc. Use glibc 2.35 or later, or Docker."
  fi
  [[ -d /run/systemd/system ]] || fail 'A running systemd is required. Try Docker.'
  [[ $(id -u) == 0 ]] || fail 'Run as root with sudo bash, or use Docker.'
  for command in curl tar sha256sum systemctl systemd-run journalctl runuser getent; do
    command -v "$command" >/dev/null || fail "Install $command and try again."
  done
}

trusted() {
  local mode
  [[ ! -L $1 && $(stat -c %u "$1") == 0 ]] || fail "Check ownership and links at $1."
  mode=$(stat -c %a "$1")
  (( (8#$mode & 0022) == 0 )) || fail "Remove group and other write permissions from $1."
}

existing() {
  local file info name
  if id melodico >/dev/null 2>&1 && ! getent group melodico >/dev/null; then
    fail 'User melodico exists without group melodico. Run sudo groupadd --system melodico and try again.'
  fi
  for file in "$bindir" "$etc" "${unit%/*}"; do
    if [[ -e $file || -L $file ]]; then trusted "$file"; fi
  done
  if [[ ! -e $envfile && ! -L $envfile ]]; then
    for file in "$binary" "$toml" "$unit" /var/lib/melodico/melodico.db; do
      [[ ! -e $file && ! -L $file ]] || fail "Found $file without $envfile. Check the existing installation first."
    done
    return
  fi
  for file in "$envfile" "$toml" "$binary" "$unit"; do
    [[ -f $file ]] || fail "Missing $file. Repair the existing installation first."
    trusted "$file"
  done
  info=$("$binary" --version)
  read -r name old _ <<<"$info"
  if [[ $name != melodico ]] || ! valid_version "$old"; then fail "Cannot identify $binary."; fi
  if older "$version" "$old"; then
    fail "Refusing downgrade from $old. See https://github.com/selfhost-it/melodico/blob/main/docs/upgrade.md#going-back"
  fi
  if [[ $old == "$version" ]]; then echo "melodico $old is already installed."; exit 0; fi
  interactive=0
}

download() {
  local base=${MELODICO_RELEASE_BASE:-https://github.com/selfhost-it/melodico/releases/download}
  local dir=melodico-$version-$arch-linux file sum
  for file in "$dir.tar.gz" SHA256SUMS; do
    curl -q --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL "${base%/}/v$version/$file" -o "$tmp/$file" ||
      fail "Release $version unavailable. Retry in a few minutes or use --version."
  done
  sum=$(awk -v file="$dir.tar.gz" '$2 == file { print $1 }' "$tmp/SHA256SUMS")
  if ! [[ $sum =~ ^[0-9a-fA-F]{64}$ ]] ||
    ! (cd "$tmp" && printf '%s  %s\n' "$sum" "$dir.tar.gz" | sha256sum -c -); then
    fail "SHA-256 mismatch for $dir.tar.gz. Check the release."
  fi
  for file in melodico melodico.service melodico.toml.example melodico.env.example; do
    tar -xOzf "$tmp/$dir.tar.gz" "$dir/$file" >"$tmp/$file"
    [[ -s $tmp/$file ]] || fail "Missing $file. Check the release."
  done
  if [[ ! -d $bindir ]]; then install -d -m755 "$bindir"; fi
  staged=$(mktemp "$bindir/.melodico.XXXXXXXX")
  install -m755 "$tmp/melodico" "$staged"
  if command -v restorecon >/dev/null; then restorecon "$staged"; fi
  [[ $("$staged" --version) == "melodico $version "* ]] ||
    fail "Cannot run melodico $version. Check the release and your glibc version."
}

ask() {
  local key=$1 label=$2 default=$3 answer again
  [[ ! -v $key ]] || return 0
  answer=
  if ((interactive)); then
    printf '%s (%s) [%s]: ' "$label" "$key" "$default" >&3
    if [[ $key == MELODICO_INITIAL_ADMIN__PASSWORD ]]; then
      IFS= read -rs answer <&3
      printf '\nRepeat password: ' >&3
      IFS= read -rs again <&3
      printf '\n' >&3
      [[ $answer == "$again" ]] || fail 'Passwords differ. Try again.'
    else IFS= read -r answer <&3; fi
  fi
  printf -v "$key" '%s' "${answer:-$default}"
}

# Unquoted EnvironmentFile values preserve interior spaces, # and $. Reject values
# that systemd would change. Protect numeric text from the TOML parser too.
assignment() {
  local key=$1 value=${!1}
  [[ -n $value ]] || return 0
  case $value in
    *$'\n'*|*$'\r'*|*\\*|\"*|\'*|[[:space:]]*|*[[:space:]])
      fail "$key cannot start with a quote or contain line breaks, backslashes or outer whitespace." ;;
  esac
  case $key in
    *__USERNAME|*__CLIENT_ID|*__DISPLAY_NAME|*_DIR|*_FILE|*_PATH)
      if [[ $value =~ ^[0-9]+$ || $value == true || $value == false ]]; then
        printf "%s='\"%s\"'\n" "$key" "$value"
        return
      fi ;;
  esac
  printf '%s=%s\n' "$key" "$value"
}

configure() {
  local key prompt default user pass
  while IFS='|' read -r key prompt default; do
    ask "MELODICO_$key" "$prompt" "$default"
  done <<'QUESTIONS'
MUSIC_DIR|Music folder, optional|
AUDIOBOOKS_DIR|Audiobooks folder, optional|
LISTEN|Listen address (127.0.0.1:4747 with a local reverse proxy)|0.0.0.0:4747
PUBLIC_URL|Public URL, optional|
INITIAL_ADMIN__USERNAME|First admin name, leave blank for a setup code|
QUESTIONS
  user=$MELODICO_INITIAL_ADMIN__USERNAME
  if [[ -n $user && -z ${MELODICO_INITIAL_ADMIN__PASSWORD_FILE:-} ]]; then
    ask MELODICO_INITIAL_ADMIN__PASSWORD 'First admin password' ''
    pass=$MELODICO_INITIAL_ADMIN__PASSWORD
    if (( ${#pass} < 10 || ${#pass} > 128 )) || [[ ${pass,,} == "${user,,}" ]]; then
      fail 'MELODICO_INITIAL_ADMIN__PASSWORD must be 10–128 characters and differ from the username.'
    fi
  fi
  cat "$tmp/melodico.env.example" >"$tmp/env"
  printf '\n' >>"$tmp/env"
  for key in "${!MELODICO_@}"; do
    case $key in MELODICO_RELEASE_BASE|MELODICO_CONFIG) continue ;; esac
    assignment "$key" >>"$tmp/env"
  done
}

check_config() {
  local file=$toml env=$envfile identity=User=melodico
  if [[ -z $old ]]; then
    file=$tmp/melodico.toml.example
    env=$tmp/env
    # systemd allocates a private identity for this transient unit.
    identity=DynamicUser=yes
    chmod 711 "$tmp"
    chmod 644 "$file"
  fi
  systemd-run --quiet --wait --pipe --collect -p "EnvironmentFile=$env" -p "$identity" \
    "$staged" --config "$file" config check >"$tmp/checked" ||
    fail 'Check the settings above and try again.'
  # Only the top level describes the server. Metrics has its own listen address.
  sed '/^\[/,$d' "$tmp/checked" >"$tmp/server"
  if [[ -z $old ]]; then
    data=$(sed -n 's/^data_dir = "\(.*\)"$/\1/p' "$tmp/server")
    [[ $data == /* && $data != *\\* ]] ||
      fail 'Set MELODICO_DATA_DIR to an absolute path without escapes.'
    [[ ! -e $data/melodico.db && ! -L $data/melodico.db ]] ||
      fail "Found $data/melodico.db. Check the existing installation first."
  fi
  listen=$(sed -n 's/^listen = "\(.*\)"$/\1/p' "$tmp/server")
  public=$(sed -n 's/^public_url = "\(.*\)"$/\1/p' "$tmp/server")
  [[ -n $listen && $listen != *:0 ]] || fail 'Set MELODICO_LISTEN to a fixed address and port.'
  if [[ -z $public ]] && grep -q '^\[oidc\]' "$tmp/checked"; then
    fail 'OIDC requires MELODICO_PUBLIC_URL.'
  fi
}

media() {
  local manager answer
  if command -v ffmpeg >/dev/null && command -v ffprobe >/dev/null; then return; fi
  if ((interactive)); then
    for manager in apt-get dnf pacman zypper; do
      command -v "$manager" >/dev/null || continue
      printf 'Install ffmpeg with %s? [y/N] ' "$manager" >&3
      IFS= read -r answer <&3
      if [[ $answer == [yY]* ]]; then
        if [[ $manager == pacman ]]; then pacman -S --needed ffmpeg <&3 || true
        else "$manager" install ffmpeg <&3 || true; fi
      fi
      break
    done
  fi
  if ! command -v ffmpeg >/dev/null || ! command -v ffprobe >/dev/null; then
    echo 'Install ffmpeg and ffprobe for transcoding and audiobooks.' >&2
  fi
}

publish() {
  local file
  if [[ -z $old ]]; then
    if ! id melodico >/dev/null 2>&1; then
      useradd --system --user-group --home-dir /var/lib/melodico --shell /usr/sbin/nologin melodico
    fi
    for file in "$MELODICO_MUSIC_DIR" "$MELODICO_AUDIOBOOKS_DIR"; do
      if [[ -n $file ]] && ! runuser -u melodico -- test -r "$file" -a -x "$file"; then
        printf 'Cannot read %s. Give a group read access, then run sudo usermod -aG GROUP melodico.\n' "$file" >&2
      fi
    done
    if [[ ! -d $etc ]]; then install -d -m755 "$etc"; fi
    install -m644 "$tmp/melodico.toml.example" "$toml"
  elif ! cmp -s "$tmp/melodico.service" "$unit"; then
    cp --backup=numbered -T "$unit" "$unit.bak"
    echo "Saved $unit.bak. Keep customizations in $unit.d/."
  fi
  install -m644 "$tmp/melodico.service" "$unit"
  mv -fT "$staged" "$binary"
  staged=
  if [[ -z $old ]]; then install -m600 -o root -g root "$tmp/env" "$envfile"; fi
  systemctl daemon-reload
  if [[ -z $old ]]; then systemctl enable --now melodico
  else systemctl restart melodico; fi
}

healthy() {
  local dest=$listen response
  case $listen in
    0.0.0.0:*) dest=127.0.0.1:${listen##*:} ;;
    '[::]:'*) dest="[::1]:${listen##*:}" ;;
  esac
  for _ in {1..60}; do
    if systemctl is-active --quiet melodico &&
      response=$(curl -q --noproxy '*' -fs --max-time 1 "http://$dest/healthz") &&
      [[ $response == *"\"version\":\"$version\""* ]]; then return; fi
    sleep 1
  done
  journalctl -u melodico -n 15 --no-pager
  fail "No healthy melodico $version on $dest. Check the journal and configuration."
}

summary() {
  local address=$listen ip invocation code=''
  if [[ -n $old ]]; then echo "Updated melodico $old → $version."; return; fi
  if [[ -n ${MELODICO_INITIAL_ADMIN__PASSWORD:-} ]]; then
    cleaned=$(mktemp "$etc/.env.XXXXXXXX")
    sed '/^MELODICO_INITIAL_ADMIN__\(USERNAME\|PASSWORD\)=/d' "$envfile" >"$cleaned"
    mv -fT "$cleaned" "$envfile"
    cleaned=
  fi
  case $listen in
    0.0.0.0:*|'[::]:'*)
      ip=$(hostname -I 2>/dev/null || true)
      ip=${ip%% *}
      if [[ $ip == *:* ]]; then ip="[$ip]"; fi
      address=${ip:-localhost}:${listen##*:} ;;
  esac
  echo "Open ${public:-http://$address}"
  if [[ -z $MELODICO_INITIAL_ADMIN__USERNAME ]]; then
    invocation=$(systemctl show -p InvocationID --value melodico || true)
    if [[ $invocation =~ ^[0-9a-f]{32}$ ]]; then
      code=$(journalctl "_SYSTEMD_INVOCATION_ID=$invocation" --no-pager -o cat |
        grep -Eo 'Setup code: [A-Z2-9]{4}-[A-Z2-9]{4}' | tail -1 || true)
    fi
    if [[ -n $code ]]; then
      echo "$code"
    else
      echo "No setup code in this start's log. Set MELODICO_LOG=warn in $envfile and run sudo systemctl restart melodico."
    fi
    echo "Find the current code: journalctl -u melodico _SYSTEMD_INVOCATION_ID=\$(systemctl show -p InvocationID --value melodico) | grep 'Setup code'"
  fi
  echo "Installed $binary, $unit, $toml and $envfile."
  echo "Edit $envfile, then run sudo systemctl restart melodico."
  if [[ -n ${MELODICO_MASTER_KEY:-} ]]; then
    echo 'Back up the key in MELODICO_MASTER_KEY.'
  elif [[ -n ${MELODICO_MASTER_KEY_FILE:-} ]]; then
    echo 'Back up the file named by MELODICO_MASTER_KEY_FILE.'
  else
    echo "Back up $data/secrets/master.key."
  fi
  echo "If needed, open TCP port ${listen##*:} in your firewall. For HTTPS see https://github.com/selfhost-it/melodico/blob/main/docs/deployment/reverse-proxy.md"
}

cleanup() {
  if [[ -n $cleaned ]]; then rm -- "$cleaned"; fi
  if [[ -n $staged ]]; then rm -- "$staged"; fi
  rm -r -- "$tmp"
}

main() {
  set -euo pipefail
  umask 077
version=0.1.0-rc.24
  bindir=/usr/local/bin etc=/etc/melodico unit=/etc/systemd/system/melodico.service
  binary=$bindir/melodico envfile=$etc/melodico.env toml=$etc/melodico.toml
  old='' interactive=1 staged='' cleaned=''
  while (($#)); do
    case $1 in
      --version) [[ $# -ge 2 ]] || fail "Missing version."; version=$2; shift ;;
      --yes) interactive=0 ;;
      *) fail 'Usage: sudo bash install.sh [--version x.y.z[-rc.N]] [--yes]' ;;
    esac
    shift
  done
  valid_version "$version" || fail 'Use --version x.y.z or x.y.z-rc.N.'
  platform
  existing
  if ! { exec 3<>/dev/tty; } 2>/dev/null; then interactive=0; fi
  tmp=$(mktemp -d /run/melodico-install.XXXXXXXX)
  trap cleanup EXIT
  download
  if [[ -z $old ]]; then configure; fi
  check_config
  media
  publish
  healthy
  summary
}

main "$@"
