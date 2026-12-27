# Camera: the avatar blinks and leans with you

The avatar can follow your face through a camera: close your eyes and it closes its eyes, tilt
your head and it tilts, and if you like it also opens its mouth with yours, even when you make
no sound. A separate free program, **OpenSeeFace** (BSD-2 licence), watches your face. It looks
at the camera on your computer and sends FluxTuber numbers only: whether the eyes are shut,
whether the mouth is open and how the head is turned. The camera picture itself goes nowhere.

## 1. Install OpenSeeFace

1. You need Python 3 and `uv` (most distributions package it).
2. Download OpenSeeFace from GitHub: `git clone https://github.com/emilianavt/OpenSeeFace`.
3. In its folder run `uv sync --locked`.

## 2. Start it

```sh
uv run facetracker.py -c 0
```

The number after `-c` is the camera: `0` is `/dev/video0`, `1` is `/dev/video1` and so on.
`ls /dev/video*` lists them. OpenSeeFace sends to port 11573 on this computer by itself, where
FluxTuber listens. The "Copy the command" button on the Camera page copies this command.

**A camera you already set up in OBS.** In OBS, press "Start Virtual Camera". One more camera
then shows in `ls /dev/video*` (the system needs `v4l2loopback` for it). Put its number after
`-c`: OpenSeeFace sees what OBS sees, with all your camera settings.

## 3. Switch it on in FluxTuber

On the Camera page of the FluxTuber window:

1. "Whose avatar follows the face": choose yourself.
2. Tick "Follow the face". The line under it says "The face is seen." as soon as OpenSeeFace
   sees you.
3. Sit as you usually sit, look at the camera and press "I sit straight". The avatar leans from
   that position.

You can also choose:

- "The avatar blinks with you": on from the start. While the camera sees the face, the avatar
  does not blink by itself.
- "The avatar opens its mouth with you, even with no sound": the mouth follows the camera as it
  follows the microphone.
- "As in a mirror": the avatar moves as your reflection does.
- "How far the avatar leans with your head": from 0 % (not at all) to 200 %.
- In "Вручну" (manual) there is also the port, for OpenSeeFace started with another `-p`.

When the camera sees no face for a second, the avatar blinks by itself again and stands
straight.

## Parts with a «look»

Some parts of an avatar can look where you look: pupils, the face, the head. Such parts come
along with PNGTuber Remix avatars that follow the mouse or the camera. While the camera sees the
face, they follow the head. In "Where parts with a «look» look" you can choose "At the mouse
pointer": they then follow the mouse, and no camera is needed for it, only the "Follow the face"
box ticked. The mouse works on X11 only: Wayland does not tell programs where the pointer is
outside their windows.

## Still to come

Recognising the face inside FluxTuber itself, without OpenSeeFace, is still ahead.

Following the eyes is ahead too: before the pupils can follow your eyes, it has to be seen how
OpenSeeFace sends the turn of the eyes for a real face. The script `tools/face/record_gaze.py`
helps: start OpenSeeFace with `--port 11574`, then `python3 -I tools/face/record_gaze.py`, and
do what it asks. It writes `gaze-samples.jsonl` with the face's points (no picture at all) while
you look straight, left, right, up and down.
