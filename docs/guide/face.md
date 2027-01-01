# Camera: the avatar blinks and leans with you

The avatar can follow your face through a camera: close your eyes and it closes its eyes, tilt
your head and it tilts, and if you like it also opens its mouth with yours, even when you make
no sound. Your face is watched in one of two ways, and you choose which on the «Camera» page in
«Who watches your face»:

- **FluxTuber itself, from a camera.** FluxTuber runs the face models of OpenSeeFace (BSD-2
  licence) itself, with no Python and no other program. On Linux this way is chosen from the
  start. Start here: see «The quick way» below.
- **OpenSeeFace beside FluxTuber.** The free program OpenSeeFace looks at the camera and sends
  FluxTuber numbers only: whether the eyes are shut, whether the mouth is open and how the head
  is turned. Steps 1 to 3 below.

Either way the camera picture itself goes nowhere.

## The quick way: FluxTuber looks at the camera itself

1. On the «Camera» page choose «FluxTuber itself, from a camera».
2. Press «Download the models». FluxTuber downloads three small files (about 6.5 MB) from
   OpenSeeFace's repository on GitHub, from one fixed version, and keeps them only when their
   SHA-256 sums are exactly the known ones. If you already have OpenSeeFace, you can instead copy
   `mnv3_detection_opt.onnx`, `lm_model0_opt.onnx` and `mnv3_gaze32_split_opt.onnx` from its
   `models` folder into the folder
   the page shows.
3. Choose the camera. The list shows every camera Linux sees (V4L2), and the OBS Virtual Camera
   too once it is switched on in OBS; «Find cameras» looks again.
4. Choose whose avatar follows the face and tick «Follow the face». Then press «I sit straight»
   as in step 3 below.

«More exact model» takes OpenSeeFace's larger landmark model (14 MB more): it sees the eyes
better but works the processor about twice as hard. FluxTuber looks at no more than 24 pictures
a second, each scaled down to 224 × 224 pixels.

The camera must give its pictures as YUYV, NV12, I420, RGB24, BGR24 or MJPEG, as USB cameras
and the OBS Virtual Camera do. In a container, pass the camera in with `--device /dev/video0`.

The head angles here are read from where the points of the face sit in the picture, not from a
3D fit as OpenSeeFace does, so they are rougher; «I sit straight» and «How far the avatar leans
with your head» even that out.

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
along with PNGTuber Remix avatars that follow the mouse or the camera. In "Where parts with a
«look» look" you choose what they follow:

- "Where the head turns": while the camera sees the face, they follow the head.
- "Where the eyes look": they follow your eyes. FluxTuber's own tracking sees the eyes with
  OpenSeeFace's gaze model (`mnv3_gaze32_split_opt.onnx`, downloaded with the others), and
  OpenSeeFace beside FluxTuber sends where the pupils are unless it was started with
  `--gaze-tracking 0`. Both are counted the same way: a full look when the pupils are half way
  from the middle of the eye to a corner. That was not yet checked with a real camera.
- "At the mouse pointer (X11 only)": they follow the mouse when no face is seen, and no camera is
  needed for it, only the "Follow the face" box ticked. The mouse works on X11 only: Wayland does
  not tell programs where the pointer is outside their windows.
- "Where W A S D or the arrow keys steer, as in a game (X11 only)": they lean the way the keys
  you hold point, in whichever window, when no face is seen; let go and they come back. Only
  these eight keys are looked at, and nothing is kept. Like the mouse, this works on X11 only:
  Wayland does not tell programs which keys are held for another window.
- "Where a gamepad's left stick points": they follow the left stick of the first gamepad plugged
  in when no face is seen, with no camera needed either. A stick near the middle counts as let
  go, so a worn stick that drifts a little leaves them still. It works on X11 and Wayland alike,
  as FluxTuber reads the gamepad's device file (`/dev/input/js0` and on) itself. If nothing
  moves, check that your user may read that file, as in [Control from other
  programs](control.md). PNGTuber Remix parts and RahiTuber
  layers that follow the left stick come along this way.

## For OpenSeeFace beside FluxTuber

With OpenSeeFace beside FluxTuber the eyes are followed from where it puts the pupils between the
corners of each eye. Whether the look is too weak or too strong for a real face is still to be
seen. The script `tools/face/record_gaze.py` helps: start OpenSeeFace with `--port 11574`, then
`python3 -I tools/face/record_gaze.py`, and do what it asks. It writes `gaze-samples.jsonl` with the face's points (no picture at all) while
you look straight, left, right, up and down.
