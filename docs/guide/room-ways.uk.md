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
`fluxtuber-tunnel` для dinit, OpenRC і systemd. Впишіть у них адресу свого VPS і шлях до ключа.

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
   `fluxtuber-cloudflared` з теки `packaging/services` (є для dinit, OpenRC і systemd).
5. Запустіть FluxTuber:

   ```sh
   fluxtuber --public-host tuber.example.org --public-listen 127.0.0.1:7879 --trusted-proxy 127.0.0.1
   ```

## 4. Свій посередник для зв'язку за ключем

Це не двері, а помічник для [колабу за ключем](room.uk.md#без-домену-посилання-за-ключем): коли
дві кімнати не можуть з'єднатися напряму, з'єднання йде через посередника. Він бачить IP-адреси,
але не те, що передається. Свій посередник на VPS замінює публічних посередників n0.

1. На VPS встановіть програму `iroh-relay` версії 1.7.0 (потрібен Rust):

   ```sh
   cargo install --locked --root /usr/local iroh-relay@1.7.0 --features server
   useradd --system iroh-relay
   ```

2. Скопіюйте `packaging/relay/iroh-relay.toml` у `/etc/fluxtuber/iroh-relay.toml`. Впишіть своє
   ім'я в `relay_urls` (як у прикладі) і потім те саме ім'я у FluxTuber: з будь-яким іншим
   посередник нікого не пропустить. В `access.allowlist` впишіть ключі кімнат, яким можна
   користуватися посередником: свій і кожного друга. Ключ кімнати видно у FluxTuber на сторінці
   «Кімната» в частині «Зв'язок за ключем» (кнопка «Копіювати ключ»), коли зв'язок за ключем уже
   працює. Посередник без списку пропускав би будь-кого, хто знає його адресу.
3. У Caddy на VPS додайте:

   ```caddy
   relay.example.org {
       reverse_proxy 127.0.0.1:3340
   }
   ```

4. Запустіть службу `fluxtuber-relay` з теки `packaging/services` (є для dinit, OpenRC і systemd).
5. У FluxTuber виберіть «Через мого посередника» і впишіть `https://relay.example.org`.
   Посилання за ключем, які ви тепер створюєте, ведуть через нього.

Друг, у якого вибрано «Лише напряму», вашим посередником не користується. Щоб він міг через
нього зайти, у нього має бути вибраний будь-який посередник.

Перевірено на одному комп'ютері з тим самим файлом налаштувань, і напряму, і за Caddy (без
HTTPS): дві кімнати зі списку з'єдналися лише через посередника, третю він не пропустив. З
HTTPS і справжнім сертифікатом на VPS ще не перевірено.

Як влаштовано кожен спосіб і чому саме так, описано в
[CONNECTIVITY.md](../instance-voice/CONNECTIVITY.md).

English: [other ways to open the room's door](room-ways.md).
