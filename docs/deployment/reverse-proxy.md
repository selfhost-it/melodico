# Reverse proxy

melodico speaks plain HTTP and lives at the root of its own domain or subdomain, such as
`https://music.example.org`; a path such as `https://example.org/music` does not work. HTTPS belongs to
a reverse proxy in front of it. This page uses
[Caddy](https://caddyserver.com), which gets and renews Let's Encrypt certificates by itself.

## Caddy

With Caddy and melodico on the same machine, melodico on its default address `0.0.0.0:4747` or on
`127.0.0.1:4747`, the `Caddyfile`:

```caddyfile
music.example.org {
	reverse_proxy 127.0.0.1:4747
}
```

On NixOS:

```nix
{
  services.caddy = {
    enable = true;
    virtualHosts."music.example.org".extraConfig = "reverse_proxy 127.0.0.1:4747";
  };
  networking.firewall.allowedTCPPorts = [ 80 443 ];
}
```

- **Certificates.** Point the DNS name at the machine and open ports 80 and 443: Caddy gets the
  certificate at its first start and renews it. Nothing to set in melodico.
- **Streaming and live events.** They work with this configuration: Caddy passes `text/event-stream`
  answers (`/api/events`) and answers without a length (transcoded tracks, radio) to the browser as they
  arrive. Do not add `encode`: melodico already compresses what it can, and never audio.
- **Headers.** Caddy sets `X-Forwarded-For` and replaces any that a client sends.
- **Caching.** melodico sets `Cache-Control` itself: files under `/_app/immutable/` and covers with
  their current version in `v` can stay in the browser cache for a year ([images.md](../images.md)),
  and the page of the app is checked at every visit. Do not override it with a `header` directive: the
  browser could keep an old version of the app.
- **The port of melodico.** Keep port 4747 closed to the outside (the default of the NixOS module,
  `openFirewall = false`), or listen on `127.0.0.1:4747` (setting `listen`): then every client goes
  through the proxy.

## Settings of melodico

| Setting | Value | Why |
| --- | --- | --- |
| `public_url` | `https://music.example.org` | The address users open. Links of password resets, the return from OIDC; with `https://` the cookies are `Secure` and the app installs as a PWA |
| `trusted_proxies` | The address of the proxy; the default, `["127.0.0.1/32", "::1/128"]`, fits a proxy on the same machine | melodico believes `X-Forwarded-For` only from these peers, to know the address of each client |
| `home_networks` | Your LAN, plus `100.64.0.0/10` for a Tailscale tailnet | Clients counted as "home" in the list of devices |

Add these top-level keys to `melodico.toml` alongside `data_dir`, or use `MELODICO_*` variables ([configuration.md](../configuration.md)):

```toml
public_url = "https://music.example.org"
trusted_proxies = ["127.0.0.1/32", "::1/128"]
home_networks = ["192.168.1.0/24", "100.64.0.0/10"]
```

List in `trusted_proxies` only networks where nothing but the proxy reaches melodico: a client inside
them could claim any address. A proxy missing from the list makes every client appear with the address of
the proxy. That address decides where every client counts: with a proxy on the LAN, inside
`home_networks`, every client counts as home; with a proxy on the same machine, `127.0.0.1` or `::1`,
outside the default `home_networks`, every client counts as away.

## With Docker

With melodico in Docker as in [deploy/docker-compose.yml](../../deploy/docker-compose.yml), published on
`127.0.0.1:4747` (`HOST_PORT=127.0.0.1:4747` in `deploy/.env`), the Caddyfile above works with Caddy on
the host. Caddy in the same Compose project instead, in `deploy/docker-compose.override.yml`
([docker.md](docker.md#your-changes)):

```yaml
services:
  caddy:
    image: caddy:2
    restart: unless-stopped
    ports: ["80:80", "443:443", "443:443/udp"]
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy-data:/data
volumes:
  caddy-data: {}
```

Create `deploy/Caddyfile` before starting Compose. Use `reverse_proxy melodico:4747` in the
site block above so Caddy reaches melodico by its service name. Publish melodico on
`127.0.0.1` only, with `HOST_PORT` as above. The named volume keeps certificate data outside
the clone.

melodico sees Caddy at the address Docker gives it, not at `127.0.0.1`. Caddy on the host reaches the
container through the Docker bridge, and Caddy in Compose has an address of the Compose network: check the gateway
or the Caddy container address with `docker network inspect <network>`. Trust only the proxy peer.
For example, if it is `172.18.0.2`, set `MELODICO_TRUSTED_PROXIES=["172.18.0.2/32"]` in
`deploy/melodico.env`. Check the address again if the container or network is recreated.
Set `MELODICO_PUBLIC_URL=https://music.example.org` there too, using your own domain,
and apply the changes with `docker compose up -d` from `deploy/`.

## Another proxy

Any reverse proxy works if it:

- sends the requests of the whole domain to melodico, with the path unchanged;
- does not buffer the answers: the live events (`/api/events`) and the streams must reach the browser as
  they come. With nginx, `proxy_buffering off;` in the `location` of melodico;
- speaks HTTP/1.1 to melodico. Over HTTP/1.0 a transcode cut by a restart of melodico looks whole
  ([streaming.md](../streaming.md#the-end-of-a-transcode)): the player skips the rest of the track, or
  marks the audiobook as finished. nginx before 1.29.7 speaks HTTP/1.0 by default: add
  `proxy_http_version 1.1;` to the same `location`;
- sets `X-Forwarded-For` to the client address at the edge and appends each subsequent trusted hop;
- leaves `Cache-Control` and `ETag` as melodico sends them;
- keeps a quiet connection open for at least 30 seconds: the event stream stays open as long as the page,
  and melodico sends a heartbeat on it every 25 seconds.

## Check

```sh
curl https://music.example.org/healthz              # {"status":"ok",...}
curl https://music.example.org/api/server/info      # "secure_context": true
```

`secure_context` false means `public_url` is missing or not `https://`: melodico still works, logs a
warning at start and the web app shows a banner.