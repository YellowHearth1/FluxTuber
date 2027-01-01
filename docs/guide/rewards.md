# Viewer rewards: Twitch, SyrnykCast and rules

A viewer buys a reward with channel points on Twitch or in SyrnykCast, and an effect plays on a
friend's avatar: a tomato, a hammer bonk, hearts and so on. Everything is set up in the
**FluxTuber** window on the "Viewer rewards" page.

> Rewards were tested against stand-ins for Twitch and SyrnykCast. They have not been tried on a
> live channel yet.

## Twitch

Twitch channel points exist only for Affiliates and Partners. You connect once.

1. Open <https://dev.twitch.tv/console/apps> and sign in with your Twitch account. Twitch may ask
   you to turn on two-factor sign-in first; without it you cannot create an application.
2. Press "Register Your Application".
3. "Name": any name not taken on Twitch yet, for example "FluxTuber" and your nickname.
4. "OAuth Redirect URLs": `http://localhost`.
5. "Category": "Broadcaster Suite".
6. "Client Type": "Public". This matters: FluxTuber then needs no secret key.
7. Press "Create", then "Manage" next to the new application, and copy the "Client ID".
8. In the FluxTuber window, on the "Viewer rewards" page, paste it into "Twitch app Client ID" and
   press "Connect".
9. A code and "Open the approval page" appear. Open the page on any device, a phone is fine, sign
   in to Twitch and confirm the same code.
10. When "Twitch is connected:" and your nickname appear, you are done.

FluxTuber asks Twitch only for permission to read who redeemed a reward. It does not write in chat,
does not change rewards and never sees your password. The Client ID is not a secret, but there is
no need to post it anywhere. "Disconnect" undoes the connection.

## SyrnykCast

1. In SyrnykCast, open the creator panel, section Rewards, and allow programs to connect.
2. In the FluxTuber window, on the "Viewer rewards" page, type the "SyrnykCast site address", for
   example `https://syrnyk.example`, and press "Connect".
3. FluxTuber shows a code. In the same SyrnykCast panel, approve FluxTuber with that code.
4. When "SyrnykCast is connected:" appears, you are done.

## Rules

A rule says which reward, which effect and on whom.

While there are no rules yet, "Add three to start from" keeps three: "Tomato" throws a tomato at
one person on stream picked at random, "Hearts" sends hearts over everyone, and "Bonk" bonks one
person at random, at most once every 10 seconds. Make rewards with the same names on Twitch or
SyrnykCast, or change the names with "Change".

1. Press "Add a rule".
2. "What sets the rule off": a channel points reward, or, from Twitch only, a follow, a new
   subscription, gifted subscriptions, bits or a raid. For gifts, bits and raids, "at least"
   says how many; when several rules fit, the one with the biggest number plays, so 500 bits can
   play a bigger effect than 10. Bits with a name in the message work with "whoever the viewer
   names" below. FluxTuber asks Twitch only for what your rules need, so after adding the first
   rule for follows, subscriptions or bits, the page asks you to sign in to Twitch once more.
   For a reward, "Reward name": exactly as on Twitch or in SyrnykCast. Upper and lower case do
   not matter.
   "A command in Twitch chat" plays when a viewer's message starts with the command, like
   `!hat`; what follows it works like the text of a reward, so `!bonk Olya` with "whoever the
   viewer names" bonks Olya. Commands are one word of letters, digits or `_`, any letter case.
   Give such a rule a wait per viewer, or chat can set it off again and again. FluxTuber then
   reads the chat (the Twitch permission "read chat"), and only acts on messages that start
   with `!`.
   "A timer, by itself" plays without viewers while FluxTuber runs: "Every how many seconds"
   (10 or more) and "Up to how many seconds earlier or later" at random, so it does not tick like
   a clock. A sparkle every 30 ± 10 seconds, or an ear that twitches now and then. With "whoever
   is speaking" in "On whom", the timer plays only while someone talks. In "Recent rewards" a timer takes one
   line, with the last time it played.
3. "From": Twitch, SyrnykCast or both.
4. "Effect": one of the eight built-in ones ("Shake", "Tomato", "Bonk" and so on) or your own.
   The [effects guide](effects.md) shows how to make your own. "no effect" suits a rule that
   only changes an expression or a toggle.
5. "Expression, toggle or avatar" (optional): the reward switches the avatar to an expression
   ("Sleepy"), or switches a toggle (a crown, glasses) on or off. "How long" chooses when it goes
   back, or "until switched again". The avatar file sets which expressions and toggles there
   are; avatars without that name stay as they are. The "Avatars" page switches them by hand.
   "put on the next avatar" puts on the next of the person's avatars to switch between, which
   you tick under them on the "Avatars" page; someone with one avatar stays as they are.
6. "On whom":
   - "everyone on stream";
   - "one person", then pick them in "Who";
   - "whoever the viewer names". The viewer types a name or Fluxer ID in the reward's text. On
     Twitch, the reward must ask the viewer to enter text. "If the name is not found" chooses who
     gets the effect then;
   - "whoever is speaking": everyone who speaks at the moment the reward comes in. When
     everybody is quiet, nothing plays;
   - "whoever is quiet": the other way round, everyone who is quiet. So a timer does not get
     in the way of whoever talks;
   - "one person at random": a different person on stream each time, like a roll of a die.
7. "Pause between effects, seconds": how long the rule rests after it fires. "Pause for one
   viewer, seconds": how long the same viewer waits before they can set the rule off again,
   while everyone else still can. Viewers are told apart by their name.
8. "Mark the SyrnykCast reward as done": the reward is marked done by itself once the effect has
   played.
9. To watch it in OBS without a purchase, press "Try it". For "whoever the viewer names", first
   type a name into "What the viewer types".
10. Press "Save". Escape closes the rule without saving.

"Rule is on" switches a rule off without deleting it. "Change" next to a rule opens it again.

When viewers redeem too much at once, FluxTuber shows at most 8 effects in 10 seconds and skips the
rest. Skipped SyrnykCast rewards stay unfulfilled; on Twitch they stay in the channel's reward
queue. "Stop all effects" stops everything that is playing and resets the pauses. Below it,
"Recent rewards" shows who redeemed what and what came of it, for example "no rule for this
reward" when the name did not match.
