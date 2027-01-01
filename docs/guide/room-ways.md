# Other ways to open the room's door

[The main guide](room.md) is for a home with a public IP address. If your provider gives you
none (common with mobile internet and many home providers), here are three ways. In each, Caddy
or Cloudflare gets the HTTPS certificate, and FluxTuber stays at home.

| Way | What you need | Who sees your traffic |
|---|---|---|
| 1. Your own VPS with WireGuard | a VPS, a domain name | only you |
| 2. Your own VPS with an SSH tunnel | a VPS, a domain name | only you |
| 3. Cloudflare Tunnel | a free Cloudflare account, a domain on Cloudflare | Cloudflare |

In all three, step 4 onwards of the main guide (sign-in with Fluxer, invites, avatars) stays the
same.

## 1. Your own VPS with WireGuard

Your home computer calls the VPS over WireGuard by itself, so no port at home needs opening.

1. Install `wireguard-tools` on the VPS and at home. Make keys on both:
   `wg genkey | tee private.key | wg pubkey > public.key`.
2. On the VPS, in `/etc/wireguard/wg0.conf`:

   ```ini
   [Interface]
   Address = 10.77.0.1/24
   ListenPort = 51820
   PrivateKey = VPS_PRIVATE_KEY

   [Peer]
   PublicKey = HOME_PUBLIC_KEY
   AllowedIPs = 10.77.0.2/32
   ```

3. At home, in `/etc/wireguard/wg0.conf`:

   ```ini
   [Interface]
   Address = 10.77.0.2/24
   PrivateKey = HOME_PRIVATE_KEY

   [Peer]
   PublicKey = VPS_PUBLIC_KEY
   Endpoint = vps.example.org:51820
   AllowedIPs = 10.77.0.1/32
   PersistentKeepalive = 25
   ```

   `PersistentKeepalive` keeps the connection open, so the VPS can always reach home.
4. Run `wg-quick up wg0` on both and open UDP port 51820 on the VPS.
5. On the VPS, install Caddy and add to the `Caddyfile`:

   ```caddyfile
   tuber.example.org {
   	reverse_proxy 10.77.0.2:7879
   }
   ```

6. At home, start FluxTuber with the door listening only on the WireGuard address and believing
   only the VPS:

   ```sh
   fluxtuber --public-host tuber.example.org --public-listen 10.77.0.2:7879 --trusted-proxy 10.77.0.1
   ```

Never show the private keys to anyone or paste them into a chat.

## 2. Your own VPS with an SSH tunnel

Nothing but OpenSSH is needed. Your home computer opens a tunnel to the VPS, and the address
`127.0.0.1:7879` on the VPS leads to FluxTuber's door at home.

1. On the VPS, make a user just for the tunnel, for example `tunnel`.
2. At home, make a key for the tunnel alone: `ssh-keygen -t ed25519 -f tunnel_key -N ""`.
3. On the VPS, add the public key to `~tunnel/.ssh/authorized_keys` with limits, so that the key
   can only open this tunnel:

   ```text
   restrict,port-forwarding,permitlisten="127.0.0.1:7879" ssh-ed25519 AAAA... tunnel
   ```

4. On the VPS, in the `Caddyfile`:

   ```caddyfile
   tuber.example.org {
   	reverse_proxy 127.0.0.1:7879
   }
   ```

5. At home, start FluxTuber with the door on `127.0.0.1:7879`, as in the main guide, and the
   tunnel:

   ```sh
   fluxtuber --public-host tuber.example.org --public-listen 127.0.0.1:7879 --trusted-proxy 127.0.0.1
   ssh -N -i tunnel_key -o ExitOnForwardFailure=yes -o ServerAliveInterval=15 -R 127.0.0.1:7879:127.0.0.1:7879 tunnel@vps.example.org
   ```

For the tunnel to start by itself and come back after a drop, `packaging/services` has
`fluxtuber-tunnel` services for dinit, OpenRC and systemd. Write your VPS address and the key's path in.

## 3. Cloudflare Tunnel

No VPS and no open port are needed, but all traffic to the room goes through Cloudflare: they
see who comes in and when, and can see the content. If that does not suit you, pick way 1 or 2.

1. In the Cloudflare dashboard, open "Networking", then "Tunnels", and press "Create Tunnel".
2. Copy the tunnel's token from the command Cloudflare shows and save it in
   `/etc/fluxtuber/cloudflared-token` with mode 600. **The token is the tunnel's password**:
   never paste it into a chat or into FluxTuber.
3. In the tunnel, under "Routes", press "Add route", choose "Published application", write your
   name, for example `tuber.example.org`, and `http://127.0.0.1:7879` as the "Service URL".
4. Install `cloudflared` 2025.4.0 or newer and start the `fluxtuber-cloudflared` service from
   `packaging/services` (there is one for dinit, OpenRC and systemd each).
5. Start FluxTuber:

   ```sh
   fluxtuber --public-host tuber.example.org --public-listen 127.0.0.1:7879 --trusted-proxy 127.0.0.1
   ```

## 4. Your own relay for collabs by key

This is not a door but a helper for a [collab by key](room.md#with-no-domain-a-link-by-key):
when two rooms can not connect directly, the connection goes through the relay. It sees IP
addresses, not what is sent. Your own relay on a VPS takes the place of n0's public relays.

1. On the VPS, install the `iroh-relay` program, version 1.7.0 (it needs Rust):

   ```sh
   cargo install --locked --root /usr/local iroh-relay@1.7.0 --features server
   useradd --system iroh-relay
   ```

2. Copy `packaging/relay/iroh-relay.toml` to `/etc/fluxtuber/iroh-relay.toml`. Write your name
   into `relay_urls` (as in the example), and later the same name in FluxTuber: with any other
   one the relay lets nobody through. Write into `access.allowlist` the keys of the rooms that may use the relay:
   yours and each friend's. A room's key shows in FluxTuber on the Room page, under "Connection
   by key" ("Copy the key"), once the connection by key works. A relay with no list would let
   anyone through who knows its address.
3. In Caddy on the VPS add:

   ```caddy
   relay.example.org {
       reverse_proxy 127.0.0.1:3340
   }
   ```

4. Start the `fluxtuber-relay` service from `packaging/services` (there for dinit, OpenRC and systemd).
5. In FluxTuber choose "Through my relay" and write `https://relay.example.org`. The links by
   key you make from then on go through it.

A friend who chose "Direct only" does not use your relay. To come in through it, they need any
relay chosen.

Checked on one computer with the same settings file, both straight and behind Caddy (without
HTTPS): two rooms on the list connected through the relay alone, and it did not let a third
through. Not yet checked with HTTPS and a real certificate on a VPS.

How each way works and why is in [CONNECTIVITY.md](../instance-voice/CONNECTIVITY.md).

Українською: [інші способи відкрити двері кімнати](room-ways.uk.md).
