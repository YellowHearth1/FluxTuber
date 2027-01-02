# Control from other programs: hotkeys, Stream Deck, scripts

The expression, toggles (a cap, glasses), effects and "speaking" can be switched not only with
buttons in the **FluxTuber** window, but from any program that can run a command or send an
HTTP request: desktop hotkeys, a Stream Deck or a similar button panel, your own script. OBS
shows the change at once, just as after a button in the window.

## The control deck in the window

The «Пульт» (control deck) page in the FluxTuber window has a tile for each of these: an
expression, a toggle, the next expression or the next toggle in a group, the next avatar,
"Take costume off", the microphone switch, "Hold to talk" and every effect. A lit tile is on
now. Under a tile is "Keys": press it, then the combination on the keyboard (Ctrl+1, say), and
from then on that combination does what the tile does. A combination does one thing: when
another tile had it, the window says which one lost it. Escape stops waiting, "Remove" takes the
combination away. "Digits 1–0 for expressions" under the tiles gives the digits to all the looks
at once: 1 shows the avatar as drawn, 2 to 9 and 0 the expressions in order, like costumes in
PNGTuber Plus.

Combinations are kept by the place of the key, so they work in any keyboard layout, on X11 and
on Wayland alike. In the FluxTuber window they all work. On X11, and on Windows (where Super is the Windows
key; not yet tried on a real Windows), combinations with Ctrl, Alt or
Super, and F1 to F24 and the number pad keys, also work while a game or OBS is in front (the
"Keys work outside the FluxTuber window too" box under the tiles). A plain letter without Ctrl,
Alt or Super stays in the window, so typing elsewhere is never in the way. When another program
already holds a combination, the window says so.

Wayland lets no program hear keys pressed in another window by itself. Desktops with the
GlobalShortcuts portal (KDE Plasma, GNOME 48 and newer, Hyprland) can do it for FluxTuber: tick
"Hand the combinations to the desktop" under the tiles. The desktop shows its own window with
FluxTuber's combinations, asks you to confirm them and may give them other keys; combinations it
did not give work only in the FluxTuber window, and the line over the tiles says which. FluxTuber
asks for the same combinations with the same names every time, so the desktop can remember them.
Where the desktop has no such portal (many smaller compositors), or you prefer it, put the
commands of this guide into your compositor's hotkeys and the keys work everywhere. The command of any tile can be
copied with the "Command" button under it on the "Control deck" page. "Hold to talk" gives two
commands: one for the key going down, one for it coming up (in sway, for example, the second
goes into `bindsym --release`).

A gamepad or a MIDI controller (a pad box or a keyboard with pads and knobs) can work the tiles
too, on X11 and on Wayland alike and whichever window is in front: tick "Gamepad and MIDI
controller buttons work the tiles too" under the tiles, press "Keys" under a tile and press the
button, the pad or the key on the controller. A knob or a fader counts as pressed past half way,
a stick or a d-pad once pushed most of the way. FluxTuber reads them from `/dev/input/js*` and
`/dev/snd/midiC*D*`; if it hears nothing, see whether your user may read them (on most desktops
the person at the computer may; otherwise the `input` group for a gamepad and `audio` for MIDI).
While the box is ticked, another program may not be able to open the same MIDI controller, so
untick it when you want it elsewhere. "Settings" → "Check this computer" says how many it found.

All examples below use `curl` on the same computer as FluxTuber, at `http://127.0.0.1:7878`.
If FluxTuber runs with another `--listen`, use your address.

## What to know first

The easiest start is the "Copy commands for hotkeys" button on the "Avatars" page, on each
person's card. It copies ready commands for every expression and toggle, the next avatar, and
the microphone page's switch and push-to-talk, each with its label above it. The rest of this section explains what the commands are made of.

**The person's Fluxer ID.** It is the number on the card on the "Avatars" page (the "Fluxer ID"
line). The examples use `42`.

**Expression and toggle names.** The window shows labels ("Sleepy", "Cap"), while a command
needs the short name from the avatar file. The list for every avatar:

```sh
curl -s http://127.0.0.1:7878/api/avatars
```

Each avatar has `"expressions"` and `"toggles"`; you need what follows `"name"`. For example,
`{"name":"sleepy","label":"Sleepy"}` means the name `sleepy`.

## Expression

Set the expression `sleepy`:

```sh
curl -s -X PUT -H 'Content-Type: application/json' \
  -d '{"expression":"sleepy"}' http://127.0.0.1:7878/api/people/42/expression
```

Back to "as drawn":

```sh
curl -s -X PUT -H 'Content-Type: application/json' \
  -d '{"expression":null}' http://127.0.0.1:7878/api/people/42/expression
```

## Toggle

Flip the cap (off becomes on, and back):

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{}' http://127.0.0.1:7878/api/people/42/toggles/cap
```

For a button that always turns it on or always off, write `{"on":true}` or `{"on":false}`
instead of `{}`. When toggles share a group (say, all hats), turning one on takes the others
in that group off.

For a toggle that is on only while you hold a key or a Stream Deck button, send `{"on":true}`
when it is pressed and `{"on":false}` when it is let go, if your program can run a command on
both.

## One button for several looks

One button can step round all the expressions: as drawn, then each expression in turn, then
as drawn again.

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{}' http://127.0.0.1:7878/api/people/42/expression/next
```

The same for a group of toggles, say the hats: no hat, then each hat in turn, then no hat again.

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{}' http://127.0.0.1:7878/api/people/42/groups/hats/next
```

The group's name is what follows `"group"` next to the toggles in the list of avatars. The
"Copy commands for hotkeys" button adds these commands too.

## Another avatar

A person can keep several avatars in the library and switch between them with a button. Put on
the avatar `kit-summer`:

```sh
curl -s -X PUT -H 'Content-Type: application/json' \
  -d '{"avatar":"kit-summer"}' http://127.0.0.1:7878/api/people/42/avatar
```

`curl -s http://127.0.0.1:7878/api/avatars` lists the avatar names (after `"id"`). The new
avatar appears as drawn: the expression and toggles of the old one do not carry over.

With one button for all of them: on the Avatars page, tick under the person the avatars to
switch between. Then this command puts on the next one in turn, and a reward rule with "put on
the next avatar" does the same, for good or for a while:

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{}' http://127.0.0.1:7878/api/people/42/avatar/next
```

## Effect

Play "Shake" on person `42`:

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"effect":"shake","fluxer_user_id":"42"}' http://127.0.0.1:7878/api/effects
```

Without `"fluxer_user_id"` the effect plays on everyone on stream now. Effect names (after
`"id"`) are listed by `curl -s http://127.0.0.1:7878/api/effects`. Stop all effects:

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{}' http://127.0.0.1:7878/api/effects/stop
```

## Speaking and quiet

When the voice does not come through Fluxer, you can say yourself when someone speaks:

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"fluxer_user_id":"42","speaking":true}' http://127.0.0.1:7878/api/speaking
```

Send the same with `false` afterwards, or the mouth stays open.

A tool that hears which vowel is spoken can add `"vowel":"a"` (or `i`, `u`, `e`, `o`) while
`speaking` is `true`; an avatar with a mouth drawn for that vowel shows it. The vowel goes away
when the person goes quiet.

## Push-to-talk and the microphone page

With the microphone page open and "Talk only while a button is held" ticked there, the avatar
talks only while you hold a key. Have your hotkey program send this when the key goes down:

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"hold":true}' http://127.0.0.1:7878/api/people/42/mic
```

and the same with `{"hold":false}` when it comes up. With `{"mute":"flip"}` one key switches
the page's microphone off and on again, like M on the page; `"on"` and `"off"` set it. The
program's own microphone (the Microphone page) hears the same commands when it speaks for that
person, with no browser page open. The answer `no_mic_page` means that no microphone page is
open and the program's microphone does not speak for that person.

## When it does not work

- `415` means the command lacks `-H 'Content-Type: application/json'` or `-d`. FluxTuber takes
  only such requests on purpose: this way a web page from another site cannot quietly poke
  your avatar.
- `{"error":"unknown_expression"...}` or `unknown_toggle`: the name is wrong. Check it with
  `curl -s http://127.0.0.1:7878/api/avatars`.
- `unknown_person`: nobody with this Fluxer ID is on the "Avatars" page, or they have no avatar
  chosen.
- An answer like `{"expression":"sleepy","toggles":["cap"]}` means it worked: it is what the
  avatar shows now.

By default FluxTuber listens to this computer only, and it has no password. Do not open port `7878` to your
network or the internet, so strangers cannot change your avatar.
