# Drawing an avatar and putting it together in the editor

The editor in the FluxTuber window builds an avatar from your drawings. You need nothing but a
drawing program. The avatar is saved in FluxTuber, and you can also save it as one `.fluxtuber`
file to send to friends.

## 1. Choose the canvas size

Draw on a square canvas. Every picture of one avatar has the same size.

| Size | When to take it |
| --- | --- |
| 720 × 720 | a slow computer or a small avatar in a corner |
| 1080 × 1080 | the usual choice when you are not sure |
| 1440 × 1440 (2K) | a 2K stream or a large avatar |
| 2160 × 2160 (4K) | a 4K stream; the file is heavy and the OBS browser works harder |
| 4320 × 4320 (8K) | only an 8K stream; very heavy, and an 8K canvas needs a strong computer to draw on |

The "How to draw" page and the control page save an empty drawing of the size you pick, with
the layers already named.

An avatar that came out bigger than you need, for example drawn at 4K by accident, can be made
smaller in one step: page "Avatars", "Shrink to" under the avatar, then pick a size. Every
picture and every distance shrinks together, so the avatar looks the same on stream and OBS and
the graphics card have less to do. "Bring back" at the top of the page undoes it. Avatars with
GIF pictures can not be shrunk yet.

Save every picture as **PNG with a transparent background**. GIF and WebP work too. A green or
white background is fine as well: remove it later in the FluxTuber window, page "Avatars",
button "Remove background" next to the avatar. Pick the background colour, move the sliders and
press "Save"; OBS shows the result straight away. To pick the colour by clicking the picture
itself, use the control page in the browser (<http://127.0.0.1:7878/>).

An avatar you no longer need goes with "Delete" next to it; "Bring back" at the top of the page
takes that back. An avatar somebody on the list wears can not be deleted: give them another one
first.

## 2. Choose how to draw

**A few whole pictures (2–7).** The simplest way. Each picture is the whole
character:

- "Silent" (required);
- "Talking" (required), for example with the mouth open;
- "Silent with eyes closed" (optional; without it the avatar does not blink);
- "Talking with eyes closed" (optional);
- "Microphone off" (optional): shown instead of all others while the microphone is off in the
  Fluxer voice channel;
- "Sound off" (optional): shown while the sound is off. Without it, "Microphone off" is shown
  then.
- "Screaming" (optional): shown instead of "Talking" when you are very loud on the microphone
  page (see the [OBS guide](obs.md)).

Without "Microphone off" and "Sound off", an avatar with the microphone off simply stays silent.

**Layers.** The character is split into parts: body, eyes, mouth, hair. The mouth and eyes then
change on their own, and hair or ears can sway. One rule: **every layer is the size of the whole
canvas**, with its part drawn exactly where it sits on the character and the rest transparent.
The layers then line up by themselves; nothing has to be moved. FluxTuber cuts the empty
see-through edges off the layers when it adds the avatar, so OBS has less to draw; the avatar
looks the same. A layer named "tail" (the empty drawing has one at the bottom, behind the body)
bends along its length instead of swaying, with a soft wag and a little sag: it bends from the middle of its edge nearest the
middle of the canvas, where a tail usually meets the body. If the root is elsewhere, move the
pivot in "Place the parts".

A usual set of layers:

| Layer | Choose in "When to show it" |
| --- | --- |
| body, clothes, face without eyes and mouth | "Always" |
| mouth closed | "Mouth closed: while silent" |
| mouth open | "Mouth open: while talking" |
| eyes open | "Eyes open" |
| eyes closed | "Eyes closed: while blinking" |
| hair, ears, tail | "Always" and tick "Sways" |
| a desk or a microphone in front of the character (optional) | "Always" and tick "Stays put when the avatar jumps" |
| crossed-out microphone, tape over the mouth (optional) | "Microphone off" |
| headphones or covered ears (optional) | "Sound off" |
| a wide open mouth (optional) | "Screaming mouth: when very loud" |
| mouths for "a", "ee", "oo", "e", "o" (optional) | "Mouth open: while talking", then "Mouth for a vowel" in "Place the parts" |

Name the files like "mouth open.png" or "eyes closed.png" and the editor picks the right
"When to show it" by itself. It also knows "mic off", "muted", "headphones" and "scream", and
"mouth a", "mouth ee", "mouth oo", "mouth e" or "mouth o" for the mouths drawn for vowels.

**Straight from Krita, GIMP, MyPaint, Photoshop or Photopea (.kra, .ora, .psd).** Keep each part on its own layer and give
the layers the same names as above ("mouth open", "eyes closed", "hair" and so on). Krita's own
`.kra` file works as it is; from GIMP or MyPaint, save as OpenRaster (`.ora`); a layered `.psd` (8-bit RGB) works too. Then on the
Avatars page press "Open an avatar file" and pick that file: every visible layer becomes a
part in its place, groups stay groups, and the names choose "When to show it". Here layers do
not have to be the size of the whole canvas. Hidden layers are left out. Layer opacity and the
blend modes Multiply, Screen, Add (Linear Dodge) and Overlay come along; other blend modes, the
opacity of groups and masks do not, so merge such effects into the pictures first. Filter, fill and vector layers are left out
too; in Krita, turn a vector layer into a paint layer before saving.

The "Drawing guide" page can save a drawing to start from, with the layers already named: one
with a tail, a body, hair, open and closed eyes and two mouths, or, ticked as simple, only a
body and two mouths for a first avatar.

## 3. Put it together in the editor

1. Open **FluxTuber** from the applications menu. On the Avatars page, in the "Avatar files"
   card, press "Make one from pictures".
2. Type the "Avatar name". "Who drew it" can stay empty.
3. Choose the "Canvas size", the same as your drawings.
4. Under "How the avatar is drawn", choose whole pictures or layers.
5. Add pictures in one of three ways:
   - press "Choose a picture" or "Add layers" (these buttons appear when `zenity` or `kdialog` is
     installed);
   - on X11, drop the files onto the window: whole pictures go to the first empty place, layers
     become new layers on top (dropping onto the window does not work on Wayland yet);
   - type the "Path to a picture" and press "Add the picture" (the field is there in "Manual"
     mode, and whenever there is neither dropping nor a file chooser button).
6. With layers, the top one in the list is drawn over the others. "Up" and "Down" change the
   order. Check "When to show it" next to each layer.
7. In the "Movements" card you can turn off bouncing and dimming and pick how often to blink.
8. Under "Movements" the editor says whether everything is ready. At "All set, ready to save.",
   press "Save to FluxTuber". The avatar appears in the list at once and can be given to someone.
   When the list has just one person wearing an example avatar, the new one takes its place at once.
9. To share it, press "Save a file for friends". A friend adds that file on the Avatars page
   with "Open an avatar file" (or drops it onto the window on X11).

Escape closes the editor. Once pictures are added, press Escape twice, so nothing is lost by
accident.

## 4. Expressions and toggles

An **expression** is a mood of the whole avatar: sleepy, angry, sad. One expression is on at a
time, or none, and then the avatar looks as drawn. A **toggle** is something the avatar wears on
its own: glasses, a cap, a crown. Only avatars made of parts have toggles.

1. Draw what you need in your own program. For an avatar of whole pictures, that is new whole
   pictures ("Silent", and "Talking" if you like). For an avatar of parts, that is separate
   parts such as tears or glasses, or another picture for an existing part.
2. On the Avatars page, in the "Avatar files" card, press "Costumes and expressions" next to the
   avatar.
3. Under "What to add", choose "an expression" or "a toggle".
4. For an expression, type the "Name", add pictures, and for each part choose "as always",
   "hide" or "only in this expression". Press "Add expression".
5. For a toggle, type the "Name", tick the parts it shows and, if needed, "On when the avatar
   appears". Toggles with the same "Group, if needed" take turns: switch the cap on and the crown
   comes off. Press "Add toggle".

Switch expressions and toggles on the Avatars page next to the person: "Expression" and the
boxes under it. OBS shows the change at once. A viewer reward can switch them too, even for a few
seconds ([rewards guide](rewards.md)). A PNGTuber Remix avatar with several states comes with
expressions `state-2`, `state-3`… that show and hide the same parts as the states in Remix,
and put parts where those states put them; a
PNGTuber Plus save comes with `costume-2`, `costume-3`… for its costumes. RahiTuber states
keep their names: a state that only puts on hidden layers (glasses, a hat) becomes a toggle, any
other an expression. Sprite sheets from all three programs (several frames of one part drawn
side by side in one picture) play in OBS at their own speed; the window shows their first frame,
and "Live preview" plays them. Parts that drag or stretch behind in PNGTuber Plus or Remix,
and RahiTuber layers that follow another layer late or on a spring, trail behind in FluxTuber too.
Parts that only tilt or stretch with the avatar's speed in PNGTuber Plus or Remix, with no lag,
do the same in FluxTuber.
RahiTuber's mouths for sounds become mouths for vowels: open is "a", wide "e", teeth "ee",
narrow "oo". Remix sprites that react to thrown things turn away when a thrown effect hits the
avatar here too, and Remix appendages, such as a tail, come in as parts that bend and wag. A
tail, hair or a rope can bend: tick "Bends along its whole length, like a tail or a rope" in
"Place the parts", with the pivot at its root; it swings as the avatar moves, sags or wags in
OBS. This window shows how it curls and sags, and the live preview how it wags; only the swing as the avatar moves is left to OBS. In "Place the parts" you can mark any part with "Knocked back when a thrown
thing hits the avatar" and choose how far it moves and turns. "Looks where you look" moves a part, pupils say, where your
head turns in the camera or where the mouse pointer is ([camera](face.md)); it can also turn
as you look down, and move in a circle rather than out to the corners.

## 5. Place the parts with the mouse

An avatar made of parts (built from layers, or opened from Krita, OpenRaster, PSD, PNGTuber
Remix or RahiTuber) can be adjusted right in the window. On the Avatars page, in the "Avatar
files" card, press "Place the parts" next to the avatar.

1. Click a part on the picture or in the layer list on the right.
2. Choose what the mouse does: "Move", "Turn", "Size" or "Pivot point". Put the pivot point at
   the base of the part, such as the root of the hair or an ear: the part turns and sways
   around it.
3. "What the picture shows" shows the avatar talking, blinking or with the microphone off. Below
   it you can show an expression or a toggle. While an expression is shown, "Move" and "Turn"
   change the part in that expression only, like an arm raised when angry; "Put the part back
   in its usual place in this expression" undoes that for the chosen part. Size and pivot point
   stay the same in every expression, and showing a toggle changes nothing in the file.
4. Under the picture is everything about the chosen part: its name, "Replace picture…" for a
   redrawn picture (the part keeps its place, and "Undo" brings the old one back), when it shows, swaying,
   hopping, turning, rocking about the pivot like a pendulum (put the pivot above the picture
   and the part hangs from it, like an earring), breathing, leaning from side to side like a plant in the wind (the bottom
   stays put and the top swings, in OBS and in "Live preview"), "Opacity", "How it mixes with the parts under it" (normal,
   multiply for shading, screen and add for light and glow, overlay), mirroring, turn and size.
   In «Просто» (Simple) turning, rocking, breathing, leaning, bending, being knocked back, looking and
   sprite sheets show only for a part that already has them; «Вручну» (Manual) shows them all.
   Blending shows in OBS; the window draws the part normally. "Tint" multiplies the picture by a
   colour, in OBS and in the window: draw such a part light (white or grey) and colour it here.
   "Goes round the colours of the rainbow" does that with every colour in turn, as fast as you
   set it; "Live preview" shows it.
   "The picture is a sprite sheet" is for a part drawn as several frames side by side, like a
   blinking light or a flickering flame: say how many frames are in a row and how many rows,
   and how many frames a second OBS plays (0 stands on one frame). The window shows one frame,
   and "Live preview" plays them; the pivot keeps its place in the frame. Draw the frames the same size, touching each other. If the
   window says the picture does not split into equal frames, choose the same file again with
   "Replace picture…": FluxTuber cut its empty edges when it was added.
   A part with "Mouth open" also gets "Mouth for a vowel": draw a mouth for "a", "ee", "oo", "e"
   or "o" and the microphone page shows it while you say that vowel, in place of the plain
   talking mouth. "Live preview" goes round the vowels so you can see each mouth.
   "Trails behind, like hair or a tail" makes the part catch up a moment later when the avatar
   jumps or shakes, or when a part it hangs from sways; set how quickly it catches up and how
   much it stretches and turns while it is behind. "Springs" makes it swing past where it
   belongs and back, like a ponytail or a spring antenna. "Stays in place, only tilts and
   stretches as it moves" keeps the part where it belongs and only tilts and stretches it with
   the avatar's speed, like a fringe that flaps when the avatar jumps. It shows in OBS and in
   "Live preview".
   "Shows only on the part it hangs from" is a clipping mask, as in a drawing program: a
   pattern on a shirt or a blush on a cheek is cut to the parent's picture. OBS and the window
   both cut it. Clipping layers in a PSD come in that way, hanging from the layer
   they are clipped to, and so do Krita layers with "Inherit Alpha", hanging from the picture
   right under them.
   "Stays put when the avatar jumps"
   suits a desk, a microphone or a frame in front of the character: the part and everything
   hanging from it stay where they are while the rest jumps.
5. "The whole avatar" at the bottom says how the whole avatar jumps while talking: no jump, once
   at the start, again and again while talking, or higher when louder. The last one works with
   the microphone page (see the [OBS guide](obs.md)); with Fluxer voice the avatar then jumps
   once at the start. There too is "Scream when very loud": from what loudness the avatar
   screams and how hard it shakes. Give the part with the wide open mouth the "Screaming mouth"
   role; "Screaming" in "What the picture shows" shows it. "Jumps when the expression or a
   toggle changes" adds one small jump each time the mood changes, by hand, by a key or by a
   reward. "Squashes and springs back when blinking" squeezes the whole avatar down a little at
   every blink, as much as you set; "Live preview" shows it too. "Pixel art" keeps the pictures' square pixels sharp when the avatar is shown bigger
   or smaller, in the window and in OBS. "A line round the whole avatar" draws an outline, like
   a sticker's edge, in white, black, yellow or pink and as thick as you set; it stays bright
   while the avatar is dimmed. "A soft shadow under the whole avatar" helps it stand out from a
   busy game: set how far down it falls, how soft its edge is and how dark it is. "A flickering
   glow round the whole avatar" is an aura in white, black, yellow or pink: set how far it
   reaches and how much it flickers. "The avatar on an old screen" draws lines across the avatar and
   moves its colours a little apart; with "A dark screen round the avatar" the whole canvas
   becomes a dark screen with a light band rolling down. "Slanted lines across the avatar"
   hatches it in a colour, as far apart and as strong as you set. The window shows the shadow and
   the aura too (the aura without its flicker); the screen and the hatching only OBS shows.
6. "Live preview" shows how the avatar will talk, blink and hop. While the microphone on the
   "Microphone" page listens, "Talk with my voice from the program's microphone" has the preview
   talk, jump and scream with your own voice instead of its made-up speech, a moment behind
   it. The row under the board shows
   the avatar as people who see colours differently would see it: with no red, no green or no
   blue, or with no colour at all. Use it to check that the mouth, the eyes and a blush still
   stand out. It changes only what the window shows, not the avatar or OBS.
7. "Undo" and "Redo" step through changes, and "Save placing" writes them into the avatar.

## If something is wrong

- **"The picture … is … but the canvas is …".** The picture was drawn on another canvas size. The
  avatar still saves, but a part may sit in the wrong place. Save the picture again at the right
  canvas size.
- **"No "Mouth open" layer".** The avatar will not move its mouth. Add such a layer or pick that
  role for the right layer.
- **The avatar does not blink.** It needs a "Silent with eyes closed" picture or an "Eyes closed" layer.
- **"Skipped, not a PNG, GIF or WebP picture".** Save the file as PNG and add it again.

## What the editor does not do

The editor does not draw or crop pictures and does not open a saved avatar for changes; to move
or turn the parts of a saved avatar there is "Place the parts" (section 5). In the program's window it shows small copies of the pictures and a
"How it will look" card where the avatar can talk, close its eyes or have its microphone or sound
turned off.
Draw in any drawing program (Krita, GIMP, Procreate and so on); the editor only puts finished
pictures together. Avatars from PNGTuber Remix, PNGTuber Plus and RahiTuber need no editor: open them with "Open an avatar file"
on the Avatars page. Remix files saved by older Remix versions open too.
