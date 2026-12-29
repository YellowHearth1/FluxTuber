# Effects: what happens to the avatar

An effect is what plays on an avatar when a viewer redeems a reward: a tomato flies in, the avatar
shakes, hearts appear, or the avatar wears a frog costume for a minute. Effects live on the
"Effects" page of the **FluxTuber** window. The rules on the "Rewards" page decide which reward
starts which effect ([rewards guide](rewards.md)).

## Built-in effects

FluxTuber has eight built-in effects: "Shake", "Spin", "Jump", "Grow", "Hearts", "Tomato", "Bonk"
and "Pet". They can't be changed or deleted, but "Make a copy" gives you one you can edit.

To see an effect without a reward:

1. Open OBS or the overlay in a browser, as in the [OBS guide](obs.md).
2. On the "Effects" page, pick whose avatar it plays on in "Show it on".
3. Press "Try it" next to the effect.

"How throws land" only applies to these tries: "always hit" and "always miss" show both cases
without waiting for luck.

Under each effect's name you see how heavy it is for OBS: "light", "medium" or "heavy". A heavy
effect shows many pictures at once or a big animated picture with many frames. A red line under
it then says what is heaviest and what to make smaller.

## A new effect in a few steps

"New effect" opens a short wizard. It asks "What should happen?":

- "Something flies at the avatar": a picture flies in and hits or misses. You choose "Where it
  flies from", "Where it aims", "How often it hits", "What the avatar does when hit" and whether
  to "Leave a splat where it hit". A miss flies past the avatar and never lands on someone
  standing next to it; at 100 % in "How often it hits" (as the built-in tomato starts) it never
  misses, and a reward rule can set its own value.
- "Something appears": hearts, stars or your own picture appear on the avatar. You choose "Where
  it appears", how many and "How it moves".
- "The avatar moves": it shakes, spins, jumps or grows, as strongly as you like.
- "Only a sound and a text": the avatar stays as it is, a sound plays and a text appears.
- "Costume": the avatar wears its own costume for a while (see below).

The picture can be a built-in one or your own PNG, GIF or WebP up to 8 MB. Animated GIFs move in
OBS. The "Sound and text" step adds a sound and a text above the avatar. The sound is one of
FluxTuber's own six (splat, bonk, boing, pop, twinkle, whoosh) or your own Ogg, MP3 or WAV up to
2 MB. The built-in effects make their sounds too: the tomato whooshes and splats, the bonk
bonks, a jump goes boing. `&sound=0` on the overlay link keeps every effect quiet. FluxTuber's
own sounds are made by `tools/sounds/make_sounds.py` from numbers alone, so they are FluxTuber's
and fall under its licence (Apache-2.0), fine for streams. "+ viewer", "+ target" and "+ what the viewer typed" put the viewer's name, the name of
the person it plays on, and the viewer's message into the text.

Give the effect a name and press "Save". You can try it straight away and pick it in a reward
rule.

## The effect editor

Press "Edit" next to an effect of your own. An effect is made of layers: "Avatar motion",
"Picture", "Throw", "Text", "Sound" and "Costume". Each layer has its own start and length in
milliseconds, so a tomato can fly first and a text can follow half a second later. A throw has
separate "on hit" and "on miss" layers.

"Undo" and "Redo" step through your changes. Nothing reaches the server until you press "Save".
If you close the editor with unsaved changes, it asks again.

## Where to hit

A tomato should hit the face and a hat should land on the head. On the "Avatars" page, "Where to
hit" next to an avatar shows the "Head", "Face", "Body" and "Feet" points. Grey points are
guesses. If they are off, click the picture or drag a point, then press "Save points". "Drawn
area" is a box around what is drawn: throws outside it miss. Without a box the overlay measures where
the picture is drawn by itself.

## Costumes

A costume is another look the avatar wears for a while: a frog, a crown, a raincoat. Each friend
draws their own costume, and the effect asks for it by name.

1. Draw the costume in your drawing program on the same canvas as the avatar. It can be whole
   "Silent" and "Talking" pictures, or just a few parts, such as a crown in place of a hat.
2. On the "Avatars" page, press "Costumes" next to the avatar, then "New costume".
3. Fill in "Costume name", for example "frog", choose the pictures and press "Add costume".
4. In the "New effect" wizard pick "Costume" and type the same name into "Costume name in the
   avatars". Choose "How long" and "How it comes and goes".

Avatars without that costume show the picture you chose on the wizard's last step, or stay as
they are. A costume set to "until I take it off" stays on until you press "Stop all effects" on
the "Rewards" page, or until a rule that does "take off the costume worn now" plays. You decide
who may take it off: make such a rule for a reward, a chat command, bits on Twitch ("At least this
many bits at once" sets how many) or a SyrnykCast donation, or make none and only you can. For a hotkey, the same takes it off one person:
`curl -X POST http://127.0.0.1:7878/api/people/<Fluxer ID>/costume/off`.

### A choice for each person

Sometimes a friend should wear a different costume, or none. Switch the window to "Manual" (in
"Settings"), and the "Avatars" page shows "Costumes in effects" next to each person. For each
costume effect pick "As in the effect", "No costume" or one of that person's own costumes. Once a
choice is made, the block shows in the simple mode too.

## Sharing an effect

"Save the file" writes the effect into one `.fluxtuber-effect` file together with its pictures and
sounds. A friend adds it on the "Effects" page with "Open an effect file" under "Add an effect",
or drops the file onto the window. FluxTuber checks pictures and sounds in a file it receives:
only PNG, GIF, WebP, Ogg, MP3 and WAV are accepted.

## Effect sound in OBS

For effect sounds to reach the stream, tick "Control audio via OBS" in the OBS "Browser" source
properties. On the "OBS" page of the FluxTuber window you can turn off "Effect sounds on this
overlay" or make them quieter with the slider. Copy the link again afterwards.

> Effects are covered by automated tests and were tried by hand in the FluxTuber window on X11.
> They have not yet been tried in a real OBS during a stream.
