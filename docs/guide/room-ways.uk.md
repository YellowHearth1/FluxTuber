# Інші способи відкрити двері кімнати

[Основна інструкція](room.uk.md) для дому з публічною IP-адресою. Якщо провайдер її не дає
(часто так буває з мобільним інтернетом і багатьма домашніми провайдерами), ось три способи.
У кожному Caddy або Cloudflare бере сертифікат HTTPS, а FluxTuber лишається вдома.

| Спосіб | Що треба | Хто бачить ваш трафік |
|---|---|---|
| 1. Свій VPS і WireGuard | VPS, доменне ім'я | лише ви |
| 2. Свій VPS і тунель SSH | VPS, доменне ім'я | лише ви |
| 3. Cloudflare Tunnel | безкоштовний акаунт Cloudflare, домен у Cloudflare | Cloudflare |

У всіх трьох способах крок 4 і далі з основної інструкції (вхід через Fluxer, запрошення,
аватари) такий самий.

## 1. Свій VPS і WireGuard

Домашній комп'ютер сам дзвонить на VPS через WireGuard, тому порти вдома відкривати не треба.

1. Встановіть `wireguard-tools` на VPS і вдома. Зробіть ключі на обох:
   `wg genkey | tee private.key | wg pubkey > public.key`.
2. На VPS, у файлі `/etc/wireguard/wg0.conf`:

   ```ini
   [Interface]
   Address = 10.77.0.1/24
   ListenPort = 51820
   PrivateKey = ПРИВАТНИЙ_КЛЮЧ_VPS

   [Peer]
   PublicKey = ПУБЛІЧНИЙ_КЛЮЧ_ДОМУ
   AllowedIPs = 10.77.0.2/32
   ```

3. Вдома, у файлі `/etc/wireguard/wg0.conf`:

   ```ini
   [Interface]
   Address = 10.77.0.2/24
   PrivateKey = ПРИВАТНИЙ_КЛЮЧ_ДОМУ

   [Peer]
   PublicKey = ПУБЛІЧНИЙ_КЛЮЧ_VPS
   Endpoint = vps.example.org:51820
   AllowedIPs = 10.77.0.1/32
   PersistentKeepalive = 25
   ```

   `PersistentKeepalive` тримає з'єднання відкритим, щоб VPS завжди міг дістатися додому.
4. Запустіть `wg-quick up wg0` на обох і відкрийте на VPS порт UDP 51820.
5. На VPS встановіть Caddy і додайте в `Caddyfile`:

   ```caddyfile
   tuber.example.org {
   	reverse_proxy 10.77.0.2:7879
   }
   ```

6. Вдома запустіть FluxTuber так, щоб двері слухали лише адресу WireGuard і вірили лише VPS:

   ```sh
   fluxtuber --public-host tuber.example.org --public-listen 10.77.0.2:7879 --trusted-proxy 10.77.0.1
   ```

Приватні ключі нікому не показуйте і не вставляйте в чат.

## 2. Свій VPS і тунель SSH

Тут нічого, крім OpenSSH, не треба. Домашній комп'ютер відкриває тунель на VPS, і адреса
`127.0.0.1:7879` на VPS веде до дверей FluxTuber удома.

1. На VPS створіть користувача лише для тунелю, наприклад `tunnel`.
2. Вдома зробіть для тунелю окремий ключ: `ssh-keygen -t ed25519 -f tunnel_key -N ""`.
3. На VPS допишіть публічний ключ у `~tunnel/.ssh/authorized_keys` з обмеженнями, щоб цим
   ключем можна було лише відкрити цей тунель:

   ```text
   restrict,port-forwarding,permitlisten="127.0.0.1:7879" ssh-ed25519 AAAA... tunnel
   ```

4. На VPS у `Caddyfile`:

   ```caddyfile
   tuber.example.org {
   	reverse_proxy 127.0.0.1:7879
   }
   ```

5. Вдома запустіть FluxTuber з дверима на `127.0.0.1:7879`, як в основній інструкції, і тунель:

   ```sh
   fluxtuber --public-host tuber.example.org --public-listen 127.0.0.1:7879 --trusted-proxy 127.0.0.1
   ssh -N -i tunnel_key -o ExitOnForwardFailure=yes -o ServerAliveInterval=15 -R 127.0.0.1:7879:127.0.0.1:7879 tunnel@vps.example.org
   ```

Щоб тунель запускався сам і піднімався після обриву, у теці `packaging/services` є служби
`fluxtuber-tunnel` для dinit і OpenRC. Впишіть у них адресу свого VPS і шлях до ключа.

## 3. Cloudflare Tunnel

Ні VPS, ні відкритих портів не треба, але весь трафік до кімнати йде через Cloudflare: вони
бачать, хто і коли заходить, і можуть бачити вміст. Якщо це не підходить, виберіть спосіб 1 або 2.

1. У панелі Cloudflare відкрийте «Networking», потім «Tunnels» і натисніть «Create Tunnel».
2. Скопіюйте токен тунелю з команди, яку покаже Cloudflare, і збережіть його у файл
   `/etc/fluxtuber/cloudflared-token` з правами 600. **Токен це пароль тунелю**: не вставляйте
   його в чат і у FluxTuber.
3. У тунелі під «Routes» натисніть «Add route», виберіть «Published application», впишіть своє
   ім'я, наприклад `tuber.example.org`, а в «Service URL» `http://127.0.0.1:7879`.
4. Встановіть `cloudflared` версії 2025.4.0 або новішої і запустіть службу
   `fluxtuber-cloudflared` з теки `packaging/services` (є для dinit і OpenRC).
5. Запустіть FluxTuber:

   ```sh
   fluxtuber --public-host tuber.example.org --public-listen 127.0.0.1:7879 --trusted-proxy 127.0.0.1
   ```

Як влаштовано кожен спосіб і чому саме так, описано в
[CONNECTIVITY.md](../instance-voice/CONNECTIVITY.md).

English: [other ways to open the room's door](room-ways.md).
