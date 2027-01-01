# Showing the avatars in OBS

1. Open **FluxTuber** from the applications menu. The window starts FluxTuber if it is not
   running yet.
2. On the "Avatars" page, add yourself and your friends: "Add from voice" takes the people in your
   voice channel (it needs the [Fluxer bot](fluxer.md)), and "Add someone by hand" takes a
   "Fluxer ID" and a "Name on stream". Next to each person, pick an avatar and tick "On stream".
3. On the "OBS" page, press "Copy the OBS link".
4. In OBS under "Sources", press "+", pick "Browser", give it a name and press "OK".
5. Paste the link into "URL", set width 1920 and height 1080, and press "OK".
6. The "OBS" page in the FluxTuber window shows "The overlay hears your voice channel.". Now the
   avatar talks when you talk in Fluxer.

While the Fluxer bot is connected, the stream shows only the people on your list who are in your
voice channel now: a friend appears when they join and goes when they leave. Your own avatar is
always shown. To show everyone on the list, tick "Show everyone on the list, also people who are
not in the voice channel" on the "OBS" page. "Put a mark on the avatar when someone turns their
microphone or sound off" adds a small crossed-out microphone or headphones. Someone who joins
the channel but is not on your list shows up with their round Fluxer profile picture; OBS loads
it from Fluxer's picture server. To stop that, untick "Show the Fluxer profile picture of people
who are not on the list". "Names of people under their avatars" labels everyone. "How pictures change" makes the mouth,
eyes and expression change smoothly instead of at once. "Where the avatars
stand at the bottom of the scene" puts the row of
avatars at the left, in the middle or at the right. After changing these settings, copy the link
again and put it in OBS instead of the old one.

Reward effects can have sound. For it to reach the stream, open the Browser source's properties
in OBS and tick "Control audio via OBS"; the volume is then set in the OBS mixer. The "OBS"
page has "Effect sounds on this overlay" and a volume slider.

The link has a key that lets it hear voice. Do not show it to viewers. The overlay background is
transparent, so the avatars sit right over the game or camera.

## Without Fluxer: microphone in the browser

If you stream on your own, without a Fluxer voice channel, the avatar can listen to your
microphone through the browser. On the "Start" page of the FluxTuber window choose "Alone,
without Fluxer": the steps there are then just for this, with no bot. On the "Avatars" page
"Add myself" puts you on the list with no Fluxer ID, and the microphone in the program speaks
for you from then on; the camera, once you switch it on, follows your avatar. Then:

1. On the "OBS" page of the FluxTuber window press "Open the microphone page" (or open
   <http://127.0.0.1:7878/mic>).
2. In "Who talks into this microphone" choose yourself, in "Microphone" the microphone you use.
3. Press "Listen to the microphone" and let the browser use the microphone.
4. Talk and watch the loudness bar. Move "Loudness that counts as talking" so the bar reaches
   the mark only while you talk, or press "Measure the quiet" and say nothing for 3 seconds:
   the page puts the threshold a little above your room's sound. "How long to wait after
   words" keeps the mouth from closing between words.

Keep this tab open for the whole stream; it keeps working behind other tabs. "Turn the
microphone off" or the M key on this page switches the microphone off: the avatar is quiet and
shown as with its microphone off in Fluxer. When the tab is closed, the avatar goes quiet.

The microphone page also tells how loud you talk. An avatar whose jump in "Place the parts" is
"higher when louder" rises with your voice: a little when you talk quietly, all the way when you
shout. An avatar with a "Screaming" picture or a screaming mouth shows it and shakes when you are
very loud.

It also hears which vowel you make: "a", "ee", "oo", "e" or "o". An avatar with mouths drawn
for vowels shows the one for the vowel you say. Under "Vowels", press each vowel and hold it for
about a second: the page then knows your own voice and hears you far better. "Forget my vowels"
goes back to the usual measures. A high voice in particular needs this, or "oo" and "o" mix up.

## Without Fluxer and without a browser: the microphone in the program

FluxTuber can listen to the microphone by itself, and then no browser is needed. On the
"Microphone" page of the FluxTuber window choose yourself in "Whom the microphone speaks for",
your microphone in "Which microphone", and tick "Listen to the microphone". The sliders are the
same as on the browser page, and the bar shows the loudness. The program listens while it runs,
after a restart too. The sound goes nowhere; only the loudness counts. Hotkeys and push-to-talk
from the person's card work with it too.

If a fan or the street opens the mouth while you say nothing, press "Measure the quiet" and keep
quiet for 3 seconds: the threshold goes a little above the loudest sound the microphone heard.

On Linux the program listens through ALSA. With PipeWire you need the `pipewire-alsa` package,
with PulseAudio `pulseaudio-alsa`, or the list shows few microphones. This microphone hears
vowels too, the same way as the browser page. Under "Your own vowels", press each vowel and hold
it for about a second while the microphone listens: the program keeps how you say it, which a
high voice needs most. "Back to usual" forgets them. In a container (Docker,
Podman) there is no microphone in the program.

## Extra settings in the link

Add settings to the end of the link, each after an `&`. If the link has no `?` yet, put the first
one after a `?`, for example `/overlay?size=360`.

| What to add | What it does |
| --- | --- |
| `&size=360` | height of one avatar in pixels (32 to 2160, 240 by default) |
| `&gap=40` | space between avatars in pixels (24 by default) |
| `&only=123,456` | show only the people with these Fluxer IDs, for example one scene per friend |
| `&hide=123` | never show these people (Fluxer IDs with commas), for example yourself on a scene for guests |
| `&names=0` | do not show the viewer's name while a reward effect plays |
| `&all=1` | show everyone on the list, also people who are not in the voice channel |
| `&marks=1` | put a mark on the avatar when someone turns their microphone or sound off |
| `&pictures=0` | do not show the Fluxer profile picture of people who are not on the list |
| `&sound=0` | no reward effect sounds on this overlay |
| `&volume=0.5` | quieter effect sounds: 0 to 1, 1 by default |
| `&labels=1` | each person's name at the bottom of their avatar |
| `&fade=150` | pictures cross-fade over this many milliseconds (0 to 1000) when someone talks, blinks or changes expression |
| `&gif=restart` | animated GIF, WebP and APNG pictures start from their first frame each time they appear |
| `&gif=once` | the same, but they play once and stay on their last frame |
| `&room=local` | when your room is linked with another for a collab: only your own people (`linked` for only theirs) |
| `&align=left` | the row of avatars at the left (`right` at the right; the middle by default) |
| `&layout=duo` | people stand where the layout `duo` puts them (see below); anyone it does not place stands in the row |

## People in their own places

Instead of one row at the bottom, each person can stand in a place of their own, for example one
friend at each side of a game. On the "OBS" page, under "Arrange on the scene", make a layout
with a name in Latin letters, drag each person into place on the 16:9 picture of the scene and
turn the mouse wheel over them to make them bigger or smaller, then press "Save". Tick "The OBS
link puts people as in …" and copy the link again; it now ends with `&layout=` and the name. A
change to the layout shows in OBS at once, without a new link. Sizes count from the avatar
height in the link (`size`, 240 by default) on a 1920 × 1080 source. People a linked room shows
on your stream are on the picture too, with that room's name after theirs; anyone without a
place stands in the row.

## When FluxTuber runs on another computer

See the [install guide](../INSTALL.md), the server part. In the FluxTuber window, the server
address can be changed on the "Settings" page in "Manual" mode.
