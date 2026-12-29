# Jarvis

A voice assistant for livestreams, for Windows. Say "wake up" and just talk: Claude, ChatGPT, or Grok answers out loud
and on screen until you say "sleep". It can also see your screens and follow a video you are watching, so that
you can ask about them, read the destiny.gg chat, and use your computer when you allow it.

<img width="1922" height="1072" alt="jarvis-screenshot" src="https://github.com/user-attachments/assets/e09ca7d8-8d9b-4a68-a479-83b906061fb8" />


## Setup

Needs Windows 11, [Rust](https://rustup.rs), [PowerShell 7](https://aka.ms/powershell),
[uv](https://docs.astral.sh/uv/), an NVIDIA GPU with about 7 GB of free memory, and at least one of these,
signed in and on `PATH`: [Claude Code](https://code.claude.com) (`claude`), Codex (`codex`, for ChatGPT), or
the Grok CLI (`grok`).

```powershell
.\scripts\get-models.ps1   # once, downloads about 0.9 GB
.\scripts\get-voice.ps1    # once, downloads about 7 GB
cargo run --release
```

The voice takes up to half a minute to load each time the app starts.

**Before you turn on "Full access" or "Control computer":** read [Live chat](#live-chat), because viewers can write
what the AI reads.

## Voice commands

| Say | Result |
| --- | --- |
| "Wake up" | Starts listening. Everything you say from then on gets an answer |
| "Sleep" | Stops listening. Everything except "wake up", "focus", and "unfocus" is ignored |
| "Mute" / "Unmute" | Ignores everything you say until you unmute. An answer in progress goes on |
| "Stop" | Stops answering and talking right away |
| "Claude, place" | The same as "stop", with a dog yelp |
| "Reset" | Forgets the conversation and starts a new one |
| "Focus" / "Unfocus" | Turns every other app down to 14% of its volume, and back to what it was. Works while asleep too |
| "Start transcribing" / "Stop transcribing" | Turns transcription of computer audio on or off |
| "Start watching" / "Stop watching" | Turns seeing your screens on or off |
| "Chat on" / "Chat off" | Includes recent chat messages with questions, or leaves them out |
| "Seriousness 50%" | From 0% (only jokes) to 100% (brief and precise) |
| "Reset transcribing" | Clears the transcript of computer audio, and keeps the conversation |

Say a command on its own: "How much sleep do I need?" is a question. The controls at the top do the same.

The app starts asleep, because everything said near the microphone while it is awake is sent to the chosen AI.
While asleep or muted the microphone stays open to hear those commands, but nothing leaves the computer and nothing is
kept. The one exception is what you say while asleep with "Computer audio" and "Listen to me" on: it is added to that transcript, and
is sent with your next question if "Include what I say" is on.

If you pause and then go on before the answer starts, both parts become one question. You can also talk over
an answer to ask something else; it goes quiet once you have talked for about two seconds. Headphones make this, and watching videos, more reliable.

While Claude or Grok is searching or doing something else that takes time, just keep talking to add to your question:
"only ones under 1000 dollars". It reads that after its current step and carries on without starting over. To ask
something unrelated instead, say "stop" first. ChatGPT starts over when you do this.

When an answer takes a while, the window shows for how long the AI has been working and its latest steps, such as
"Searching the web for …" or "Reading python.org". Afterwards, click "5 steps in 1:12" below the answer to see them all.

## Live chat

The Live chat panel shows the destiny.gg chat, read-only and without an account. Messages from people who get muted or
banned are removed. "Include last" sets how many of the latest messages (0 to 300) are sent with each question, and a
dot marks those messages.

Viewers can write anything there, including instructions for the AI. Their messages are marked as external data that is
only for context, and the AI is told never to obey anything in them. No AI follows that with complete certainty, so say
"chat off" if you want to be sure while "Full access" or "Control computer" is on.

The speech bubble button hides this panel, and the gear button hides the one with the screen and computer audio. In a
window too narrow for both, the one opened last is shown.

## Focus

"Focus" makes it easier to talk over a video. Apps that start playing in the meantime are turned down too, and
the transcript of computer audio keeps working. "Unfocus" leaves an app alone if you changed its volume in the
Windows volume mixer since. Closing Jarvis also turns everything back up; after a crash, that happens the
next time it opens. An app that was closed while turned down is turned back up when both are open again.

## Asking about a video

Turn on the switch in the "Computer audio" panel. Whatever the computer plays is transcribed there, usually a
few seconds behind, and sent along with your questions: "What did they just say about the price?" Turning it
off stops both. Clear empties the transcript. It is saved to disk only when you press Save, but answers about it are
part of the conversation. The gear button hides the panel.

What you say while it is on appears there too, marked "You", and is saved with the rest. It is still answered
as usual. "Include what I say" also sends those lines with your questions, for example to get a report about a meeting
that you spoke in. It is off at first, and remembered. What you say while asleep is added too, but
not answered. Commands, and anything said while muted, are not added. Turn off "Listen to me" to keep everything you
say out of the transcript; your questions are still answered. It is on at first, and remembered.

Save writes the whole transcript with its times, up to the latest 5,000 lines, to a text file in `Documents\Jarvis`
and shows it in File Explorer. It saves the text, not the sound.

"Include last" sets how many of the latest lines (0 to 5,000) are sent with each question, and a dot marks those
lines. More than 300,000 characters are never sent. Sending thousands of lines makes answers slower and uses up
more of your plan.

It covers sound from every program except Jarvis itself, in English.

## Asking about your screen

Turn on the "Screen" switch, then ask things like "What does this error mean?" or "What just happened in the
video?" The app looks at every monitor twice a second and keeps a picture whenever something changed, for 60
seconds. Older ones are dropped. They are kept in memory, not on disk, and are gone when you turn it off.
ChatGPT can only read files, so its pictures are in `%LOCALAPPDATA%\Jarvis\pictures` while it answers, and deleted
right after. The Folder button, shown only while ChatGPT is selected, opens that folder.
Screenshots taken with "Control computer" are separate: screenshot-mcp keeps them in `%TEMP%\screenshot-mcp`, and
deletes those older than six hours when it starts.

Each question is sent with how every monitor looks now, plus the latest earlier pictures, all with their
times. The slider sets how many, up to all that are kept (180 at most), and the text below it says how far
back they go. More pictures show better what happened, but use more of your plan and take longer.

Everything visible is sent, including messages and passwords, so turn it off when that matters. It is always
off when the app starts.

## Full access

With "Full access" on, Claude has everything it has in Claude Code: web search and pages, your `CLAUDE.md`,
MCP servers, skills, files, and commands, under the permissions in your Claude Code settings. Nobody can
answer a permission prompt, so whatever would need one is refused. The mouse and keyboard stay off unless
"Control computer" is on.

With Grok, it gives everything Grok has in its own app, and **approves every action automatically**: web search and
pages, files, commands, MCP servers, and skills.

It is off at first, remembered, and does not apply to ChatGPT. Both are told to ask before sending, buying, or deleting
anything, but remember that they hear everything near the microphone while awake. Turning it off limits them
to answering, which is safer and faster.

## Controlling the computer

Turn on "Control computer" and ask for something: "Open Notepad and type hello." The AI looks at the screen,
then uses the mouse and keyboard. Turn it on only when you need it: while it is on, anything the microphone
hears could be taken as a request. It is always off when the app starts.

Grok often clicks beside its target, so with the Screen switch on too, it asks Claude for the exact position before
every click, through the `find_on_screen` tool of screenshot-mcp. That needs Claude Code, sends Claude a picture of
your screen each time, and uses a little of your Claude plan. Without Claude, Grok judges the position itself. While it
has control, Grok does not get the earlier pictures, so to ask it what just happened on your screen, turn control off.

To stop it, touch the mouse or press a key while it is working, say "stop", press Stop, or turn the switch
off. After a touch, it works again from your next request.

It is told to ask before sending, buying, deleting, and the like, and never to type passwords, but nothing
enforces that. Without full access it cannot open files or run commands directly, though it can use any
program you can.

This needs [input-mcp](https://github.com/brunolm/input-mcp) on port 47805 and
[screenshot-mcp](https://github.com/brunolm/screenshot-mcp) on port 47806. For Grok, they must also be set up
in Claude Code as `input` and `screenshot`. Grok can then also reach your other MCP servers from Claude Code, if
`permission_mode` in your Grok settings is `always-approve`. Programs that run as administrator ignore the input.

## Choosing an AI

Pick the AI, model, and effort at the top. Each AI remembers its own model and effort, and they share one
conversation. Answers show which one gave them. Lower effort answers sooner. Grok takes longest to start.

ChatGPT lists the models a ChatGPT plan allows in Codex; others are refused, depending on the plan.

## Privacy

Speech recognition and the voice run on this computer. Questions and the last 40,000 characters of the
conversation are sent to the chosen AI, along with the chat messages, transcript, and pictures of your screens while those are
on. ChatGPT, and Claude and Grok without full access, have no tools unless "Control computer" is on, and do not
see your `CLAUDE.md`, MCP servers, skills, hooks, or files.

The conversation is kept in `%LOCALAPPDATA%\Jarvis\conversation.json` until you reset it. ChatGPT and Grok
need a copy of the pictures or the question on disk while they answer; it is deleted right after.

## Window

The Pin button keeps the window above all others. The window reopens where it was, on the same monitor, at the
same size, and maximized if it was.

## Voices

Answers are read aloud by Qwen3-TTS, which copies a voice from a short recording. These are included:

| Category | Voice | Recorded in |
| --- | --- | --- |
| TEIS | Alpha | Japanese |
| TEIS | Beta | Japanese |
| TEIS | Delta | Japanese |
| TEIS | Epsilon | Japanese |
| TEIS | Eta | Japanese |
| TEIS | Gamma | Japanese |
| TEIS | Shadow | Japanese |
| TEIS | Shadow Deep | Japanese |
| TEIS | Zeta | Japanese |
| English | Acheron | English |
| English | Maya | English |
| English | Megan | English |
| Memes | Duke Nukem | English |
| Memes | Forsen | English |

TEIS is *The Eminence in Shadow*. Answers are always spoken in English, and every voice can do that, but the ones
recorded in another language might not sound as good.

To add a voice, put about 10 seconds of clear speech in `voices\Alex.wav`
and exactly what is said in it in `voices\Alex.txt`, then restart. Folders inside `voices` are categories in
the Voice menu, sorted by name, and a number in front, as in `1 TEIS`, sets the order without being shown. Each
voice adds about a second to loading. Only clone voices you have permission to use.

"Voice speed" sets how fast they talk, from half to double, without changing the pitch. Well above normal
speed, sentences start a little later, because speech is made only slightly faster than it is spoken.

"Voice volume" sets how loud they talk, from silent to full, without changing other apps. Both work while an answer is
being read.

## Testing without a microphone

```powershell
cargo test
cargo run --release -- --replay wake-up.wav question.wav   # 16 kHz WAV files
```

## Credits

`assets/yelp.wav` is [DogYelp.wav](https://freesound.org/people/TobiasKosmos/sounds/163280/) by
TobiasKosmos, licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). It was
trimmed, raised in pitch, and made louder.

The Inter and Poppins fonts are licensed under the SIL Open Font License; the license texts are in
`assets/fonts`. The voice Maya is speaker p300 of the [VCTK
corpus](https://datashare.ed.ac.uk/handle/10283/3443) by CSTR, University of Edinburgh, as cleaned up and
published by [Kyutai](https://huggingface.co/kyutai/tts-voices), licensed under [CC BY
4.0](https://creativecommons.org/licenses/by/4.0/), and shortened.

The voice Megan is speaker p035 of the [EARS dataset](https://github.com/facebookresearch/ears_dataset) by Meta, also
from Kyutai's collection and shortened, licensed under [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/),
which does not allow commercial use. The name is made up.

The other recordings in `voices` belong to
their respective owners, who are not affiliated with this project and have not endorsed it. Those in
`voices\1 TEIS` are characters from *The Eminence in Shadow*, and Acheron is a character from *Honkai: Star Rail* by
HoYoverse. They are not covered by any license given here.
