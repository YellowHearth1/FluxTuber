# The Fluxer bot: so the overlay hears who talks

Fluxer has no way for other programs to see your voice channel, so FluxTuber uses a small bot. The
bot joins the same voice channel as you, and the overlay knows who is talking. The bot writes
nothing in chat and records nothing.

You can make the bot from your phone or a computer. Its token goes only into the FluxTuber window
on the computer where FluxTuber runs.

## 1. Make the bot

1. In Fluxer, open "User settings".
2. Open "Applications & bots" and press "Create application". Any name works, for example
   "FluxTuber".
3. Under "Bot token", press "Copy". If no token shows, press "Regenerate": Fluxer shows a token
   only once.

**The token is the bot's password.** Never send it to anyone, not even in chat, and never show it
on stream. If someone got it, press "Regenerate" and paste the new one into FluxTuber.

## 2. Paste the token into FluxTuber

1. Open **FluxTuber** from the applications menu and go to the "Fluxer voice" page.
2. Paste the token into "Bot token". The token stays on this computer.
3. Wait for "The bot is online as …".

If you use your own Fluxer server, switch to "Manual" at the bottom left and fill in "Fluxer
address". For the main Fluxer, leave it empty.

## 3. Add the bot to your community

1. On the "Fluxer voice" page, press "Add the bot". Fluxer opens.
2. Pick the community where you sit in voice and confirm. The bot only asks to see channels and to
   join voice channels.

## 4. Tell the bot who you are

1. In Fluxer, join a voice channel of that community.
2. In the FluxTuber window, on the "Fluxer voice" page, press "This is me" next to your name.
3. Now the bot follows you into whatever channel you sit in. Friends in the same channel show up
   under "Friends in voice"; "Put on stream" adds them to the overlay.
4. Someone who is not in voice can be found under "Someone from a community": pick a community
   the bot is in and press "Show members". The search looks for part of a name or the start of a
   Fluxer ID. The bot reads the list only when you press the button, and no more than 5000
   people of a community.
5. Jumps and screams by loudness, and mouths drawn for vowels, work for people in voice too:
   the overlay hears how loud each speaker is and which vowel they make in their sound, the
   same way the microphone page hears you. Nothing is played or kept. In a channel whose sound
   is end-to-end encrypted the overlay cannot read the sound, so avatars there only talk and
   stop.

## If something is wrong

- **"This does not look like a bot token".** Not all of the token was copied. Copy "Bot token"
  again.
- **"Fluxer did not let the bot join voice".** In the channel's settings, check that the bot may
  see and join that channel.
- **"This call goes straight between people".** Some Fluxer servers allow small calls where
  people connect to each other directly, without the voice servers. The bot cannot join such a
  call. Someone in the call can move it to the voice servers; until then the microphone inside
  the program (the "Microphone" page) can listen to your voice.
- **"The voice channel is full".** There is no room for the bot in the channel. It tries again
  in a minute.
- **You do not show up in the list.** The bot has to be in the same community as your voice
  channel.
- **A call in direct messages.** For now the bot only sees community voice channels.

Next: [showing the avatars in OBS](obs.md).
