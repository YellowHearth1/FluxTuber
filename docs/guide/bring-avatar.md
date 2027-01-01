# Bringing an avatar from PNGTuber Plus, PNGTuber Remix or RahiTuber

FluxTuber opens the avatar files of these three programs and turns them into its own
`.fluxtuber` file. The original file is not changed.

## How

1. Open the FluxTuber window and go to "Avatars".
2. Press "Open an avatar file" and pick the file:
   - **PNGTuber Plus:** the `.save` file. Its pictures are inside it.
   - **PNGTuber Remix:** the `.pngRemix` file, also from older versions of Remix.
   - **RahiTuber:** a zip with the layers file (`.xml`) and its pictures. Make it by packing the `.xml` and the
     pictures it names into one zip.
3. FluxTuber shows what it found and anything it changed. The avatar is in the list at once.
   When the list has just one person and they still wear an example avatar, the new avatar takes
   its place at once. The same file brought in a second time gets a number in its name, such as
   "Cat (2)".

## What comes along from PNGTuber Plus

- Every sprite where Plus draws it: the tree of sprites, their places, the draw order.
- Talking and blinking: sprites shown only while talking, only while silent, or with the eyes
  closed.
- Costumes 2 to 10 as expressions `costume-2`, `costume-3`… that show and hide the same sprites.
- Swaying (`xAmp`, `yAmp` and their speeds), trailing, stretching and turning with speed, sprites
  that stay still while the avatar jumps, sprite sheets with their speed, and sprites clipped to
  their parent.
- Sprites that a key shows and hides become toggles named after the key (`key-f` for F). They
  start on, as in Plus. The key itself is a setting of the program, not of the avatar, so set it
  again on the "Control deck" page.
- Pictures that are mostly empty are cut down to what is drawn, so OBS has less to hold. Every
  pixel stays where it was. A save whose pictures all cover the whole canvas usually needs a
  few dozen times fewer pixels after this, and the file gets smaller too.

- The limits on how far a sprite may turn either way (`rLimitMin`, `rLimitMax`), within
  FluxTuber's own 90 degrees each way.

Plus keeps its blink, its jump, "bounce on costume change" and anti-aliasing (off means sharp
square pixels, which FluxTuber calls pixel art) in a separate settings file,
`settings.pngtp` in Plus's own data folder. When you open a `.save` in the FluxTuber window,
it looks for that file beside the save and then in Plus's folder
(`~/.local/share/godot/app_userdata/PNGTuberPlus` on Linux) and brings those settings along by
itself. On another computer, pack the `.save` and `settings.pngtp` into one zip and open the
zip. The costume keys in that file are not brought
over: keys belong to FluxTuber's settings. On the "Control deck" page, "Digits 1–0 for
expressions" gives the number keys to the looks as Plus gives them by default: 1 is the avatar
as drawn, 2 to 9 and 0 the costumes in order.

## What comes along from PNGTuber Remix

The tree and places of the sprites, states as expressions `state-2`, `state-3`…, talking and
blinking, swaying, trailing and stretching, spinning, rainbow colours, sprite sheets, tints and
blend modes, clipping, sprites that follow the mouse, the camera, a gamepad's left stick or
W A S D and the arrows (also the other way round, and with the same delay), sprites that react to thrown things, and appendages such as a tail as
parts that bend and wag (an appendage whose end is fixed to another sprite stays tied to it, like a rope), with the limits on how far a sprite may turn and
whether the avatar's bounce moves its trailing. The mouths of the
advanced lip sync come in as mouths for vowels.

FluxTuber tells you when it changes something: quarter turns of a picture, mirroring together
with children, following the right stick or shoulder buttons, different stretching across and
down, and appendages with a closed loop or a repeated picture are drawn more simply. An outline round the
whole model (Remix's model effect "outline") comes along, and so does its aura, as a flickering
glow in the effect's colour (Remix's moving flames of colour become one colour), and its CRT
screen, as lines and colours a little apart on the model's own shape (without the screen's
noise, grille and curve), its hatches, as slanted lines across the model, and its "hyper"
effect, as a wider aura that flickers fully. The light and the sprites'
normal maps come along too: parts near the light brighten (or darken, or take its colour) and
parts with a normal map only where they face it, in OBS and in the window. Sprites with the wiggle shader lean from side to side as in Remix, in OBS and in the
window's live preview (which shows the light instead when the avatar has one).

## What comes along from RahiTuber

Layers with their pictures and places, states (a state that only puts on hidden layers becomes a
toggle, any other an expression), talking and blinking, the three kinds of bounce (with
the sideways move, turn and growth of the first bouncing layer), layers that
follow another layer late or on a spring, stretching as they lag if the layer says so (and hide with it, unless the layer says not to, and
take its colour when the layer asks for that), layers clipped to another layer (also inside out), layers that follow the mouse or a gamepad's left
stick, with how they move, turn and grow as they follow, the scale modes from the corner and
by distance included (pick which in [the face guide](face.md); following the right stick or the
cross buttons is left out, and FluxTuber says so), breathing, looking, animations, steady turning, the blend modes Add and Multiply (other blend
modes are drawn normally, and FluxTuber says so), and mouths for sounds
as mouths for vowels (open "a", wide "e", teeth "i", narrow "u").

## Afterwards

The avatar can be changed like any other: "Place the parts" moves and turns parts and sets how
they move ([avatar guide](avatar.md)). Keys, rewards and OBS settings are FluxTuber's own; see
the [control guide](control.md) and the [OBS guide](obs.md).
