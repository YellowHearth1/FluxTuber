# Room for friends: letting friends in from the internet

Friends can come into your FluxTuber room by themselves: they open an invite link, sign in with
Fluxer, and you decide who comes in. FluxTuber sees only their Fluxer name and profile picture.
It never sees their password or messages.

You need three things:

- an address on the internet that friends open, for example `tuber.example.org`;
- [Caddy](https://caddyserver.com/): it gets the HTTPS certificate by itself and passes requests
  to FluxTuber;
- the Fluxer bot from [this guide](fluxer.md): signing in goes through that bot's application.

The control page, the overlay and every setting stay on your computer only. The public door
shows only the invite page and sign-in with Fluxer.

## 1. The address and the port

This way is for a home with a public IP address.

1. Take a domain name, or a free name from a DDNS service, and point it at your IP address.
2. On your router, forward TCP ports 80 and 443 to the computer FluxTuber runs on.

If your provider gives you no public address, there are [other ways](room-ways.md): your own
VPS with WireGuard, an SSH tunnel or Cloudflare Tunnel.

## 2. Caddy

Install Caddy from your distribution's repository and add this block to your `Caddyfile`, with
your own address:

```caddyfile
tuber.example.org {
	reverse_proxy 127.0.0.1:7879
}
```

Restart Caddy. It gets the certificate by itself and tells FluxTuber where each request came
from.

## 3. Start FluxTuber with the public door

```sh
fluxtuber --public-host tuber.example.org --public-listen 127.0.0.1:7879 --trusted-proxy 127.0.0.1
```

- `--public-listen` opens the public door only on the address Caddy sees.
- `--trusted-proxy` says that only Caddy is believed. FluxTuber does not start without it.

If FluxTuber starts by itself when you log in, switch "Start FluxTuber when I log in" off and on
again on the "Settings" page afterwards, so autostart keeps the new options.

## 4. Sign-in with Fluxer

1. In the FluxTuber window, open the "Room" page. It shows the redirect address: press "Copy".
2. On Fluxer, open "User settings", then "Applications & bots" and your bot's application.
3. Under "Redirect URIs", press "Add redirect", paste the address and save.
4. Copy the application's "Client secret", paste it on the "Room" page in FluxTuber and press
   "Save the secret".

**The client secret is the application's password.** Never send it to anyone or show it on
stream. It stays on your computer only.

## 5. Invite a friend

1. On the "Room" page, write who the invite is for: only you see this.
2. Choose how long it works and whether it is for one person only.
3. Press "Make and copy the link" and send the link to your friend. FluxTuber shows the link only
   once. Under it there is also a QR code: a friend sitting with you can point a phone camera
   at it.
4. Your friend opens the link and presses "Sign in with Fluxer".
5. You see them under "Waiting for you" and press "Let in".

With "Let people in without asking me", a friend with that link comes in at once.

### A page for everyone: open and moderated rooms

For a group, a community or a shared server, the room can have one lasting page instead of
links for each person. On the "Room" page choose it in "A join page for everyone (/join)":

- "Yes, and I let each one in": anyone who opens `https://tuber.example.org/join` can sign in
  with Fluxer, and then waits under "Waiting for you" until you let them in.
- "Yes, and everyone comes straight in": anyone who signs in there comes in at once.

On a server without the window, start FluxTuber with `--access moderated` or `--access open`
instead; while it runs, that wins over the choice on the "Room" page.

The page leads to an invite named "The join page for everyone (/join)" on the "Room" page, with
the address under it and "Copy".
"Take back" closes the page until FluxTuber starts again, and "None" closes it for good. Each
start makes it anew, so an old copy of its long address stops working. "Most people in the room" still holds, and in an open
room keep "New guest avatars wait for my check" on, since anyone can send one.

## 6. Your friend's avatar

1. Your friend puts an avatar together in FluxTuber ([guide](avatar.md)) and saves it as a
   `.fluxtuber` file.
2. On their page in the room, they choose that file and press "Send the avatar".
3. "Look at it" appears next to them on the "Room" page. It shows every picture in the avatar.
4. Press "Show the avatar", and your friend shows up on stream with it whenever they are in the
   voice channel. "Do not take it" turns it down, and they can send another one.

For friends' avatars to show without a check, untick "New guest avatars wait for my check" under
"Room rules". When a friend leaves the room or you send them out, their avatar goes from the
stream and from the library.

## 7. Your friend's microphone

If there is no Fluxer bot, or your friend is not in the voice channel, your friend can talk
through their own microphone in the browser:

1. On their page in the room, they press "Listen to the microphone" and let the browser use it.
2. The "Loudness that counts as talking" slider sets from which loudness the avatar talks. The
   bar shows how loud it is now.
3. While the page is open, they are on stream, and their avatar talks with them.

If guests' voices should come from Fluxer only, untick "Guests can talk through their own
microphone, in the browser or in their own FluxTuber program" on the Room page: open microphones are switched off, and the guest
page says why.

Their browser measures the loudness, on their own device. All that reaches you is whether they
talk and a loudness from 0 to 15; the sound goes nowhere. A friend can listen from three devices
at once. On a phone the microphone usually stops when the tab goes to the background, so a
computer works better.

If your friend is also in the Fluxer voice channel, the avatar follows their browser microphone
while it is connected. When they mute themselves in Fluxer, the avatar stays quiet. To choose
otherwise, open their card on the Avatars page in "Manual": "Where the voice comes from", only
their own microphone, only Fluxer, or either.

A friend's microphone reaches FluxTuber sooner than their voice reaches viewers through Fluxer,
so the mouth may open a little before the sound. Then, on the same card in "Manual", move "Mouth
delay" to the right (up to 500 ms) until mouth and voice line up on a recording of the stream.
The delay applies only while the avatar follows their own microphone.

## 8. A friend who has FluxTuber too

A friend with FluxTuber on their computer can talk with the microphone in their program, with
no browser page open:

1. In their FluxTuber, on the Room page, under "A friend's room", they paste your invite link
   and press "Join".
2. Their browser opens your room's page. They sign in with Fluxer, and the page shows a short
   code and the name of their computer. They press "Yes, same code" only if their program shows
   the same code.
3. Their program now says "You are in the room". It sends you whether they talk and how loud,
   from the microphone they set up on its Microphone page. It connects again by itself after a
   restart.

On your Room page, under your friend, you see "FluxTuber program on «…»". "Disconnect" takes
that program back; sending your friend out or blocking them does the same. A friend can have up
to five programs connected; their own "Leave your friend's room" ends it on their side.

Joining this way needs your public door. Without one, a friend who has FluxTuber can come onto
your stream through a collab by key instead ([section 9](#with-no-domain-a-link-by-key)): they
link their own room with yours and tick "Show in linked rooms" on their card, and their avatar
and their talking reach your stream the same way.

## 9. A collab with another streamer's room

Two streamers who both use FluxTuber can link their rooms, so each stream shows people from both.
Only one of you needs the public door, and with a link by key
nobody does.

1. The one with the door: on the Room page, under "Collab with another room", write your room's
   name and press "Make a collab link". Send the link to the other streamer; it works once and
   for a day.
2. The other streamer pastes it under "A collab link from another streamer" and presses "Look".
   FluxTuber shows the room's name, address and fingerprint (like `69DB-78E0-9C37-FB36`). Compare
   the fingerprint by message: your own is written under your room's name. If it is the same,
   they press "Link".
3. The one with the door sees "Asks to link with you" and presses "Accept". Both now read
   "Linked".
4. On the Avatars page, each of you ticks "Show in linked rooms" on your own card. Your avatar
   then appears on the other stream too and talks there with you. Friends who came into your room
   are shown there as well, unless they untick "Show me in other streamers' rooms" on their page.

People from the other room appear under "From linked rooms" on the Avatars page and are not
added to your own list. Untick "On stream" there to keep one of them off your stream only; their
room still shows them. In "Avatar on this stream" you can pick one of your own avatars for
someone: only your stream shows it, and it talks just as theirs does. Only people of the room itself cross the link, never people that room
got from yet another link. "Break the link" ends it on both sides at once, and their people leave
your stream.

While FluxTuber's bot sits in a Fluxer voice channel, the stream shows only who is there. People
of a linked room count as there while the link is up, and someone who is not in the other
streamer's voice channel is not shown on yours either.

Effects that the other stream's viewers set off on people both streams show (hearts, a tomato
and the rest) stay on that stream unless you tick "Let in effects and expression changes from
this room's viewers" under the link. Then they play on yours too, with the same random throw, at
most one every 2 seconds. The tick is off at first, and it stays your choice for each link.

Expressions and toggles belong to the stream the avatar comes from: when you switch your hat
with a hotkey, the other stream shows it too. A reward on the other stream that changes your
expression or a toggle only asks your FluxTuber, and it happens only with the same tick.

### With no domain: a link by key

If neither of you has a public door, press "Link by key, no domain". Such a link starts with
`ftj1.` and leads not to a site but straight to your computer: it holds the room's key and the
IP addresses the other room looks for you at. The rest is as in steps 2, 3 and 4: the other streamer
pastes the link, compares the fingerprint and links, and you accept.

How to get through is chosen in the same card, under "Connection by key":

- **Through n0's public relays** (the default). When a direct connection does not work, it goes
  through a relay server run by the company n0. The relay sees both rooms' IP addresses, but not
  what is sent: everything is encrypted from one computer to the other.
- **Through my relay.** The same, through your own `iroh-relay` server on a VPS
  ([how to set it up](room-ways.md#4-your-own-relay-for-collabs-by-key)).
- **Direct only.** No relays, neither yours nor anyone else's. Works on one home network, or when
  UDP port 7880 (shown in the hint) is forwarded on the router. Then write your address with the
  port under "Addresses the other room tries first", like `tuber.duckdns.org:7880`.
- **Off.** No links by key are made, and pasted ones do not work.

Until you make or paste a link by key, FluxTuber opens no port for it and contacts no relay.
Send a link by key only to someone you trust: it holds your computer's IP addresses.

## If something goes wrong

- **"Keep out"** keeps a person out whatever invite they bring. "Let try again" lets them come
  in with a new invite.
- **"Take back"** next to an invite switches the link off at once.
- Who came in and when is written to `room-log.jsonl` in FluxTuber's data folder. It holds no
  tokens.

How it works inside is in [DESIGN.md](../instance-voice/DESIGN.md) and
[CONNECTIVITY.md](../instance-voice/CONNECTIVITY.md).

Українською: [кімната для друзів](room.uk.md).
