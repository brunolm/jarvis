# Jarvis

A Windows desktop app that listens for "Hey Claude" and shows Claude's answer.

<img width="1922" height="1072" alt="jarvis-screenshot" src="https://github.com/user-attachments/assets/e09ca7d8-8d9b-4a68-a479-83b906061fb8" />

## Setup

Needs Rust, PowerShell 7, an NVIDIA GPU, and [Claude Code](https://code.claude.com) signed in and on `PATH`.

```powershell
.\scripts\get-models.ps1   # once, downloads about 0.9 GB
.\scripts\get-voice.ps1    # once, downloads about 7 GB; needs uv
cargo run --release
```

## Voice commands

| Say | Result |
| --- | --- |
| "Hey Claude, what day is today?" | Answers the question |
| "Hey Claude" | Takes what you say in the next 8 seconds as the question |
| "Claude, stop" | Stops answering and talking right away |
| "Claude, place" | The same, with a dog yelp |
| "Claude, sleep" | Says good night and sleeps; everything except the wake phrase is ignored |
| "Claude, wake up" | Says hello and listens again |
| "Claude, reset" | Forgets the conversation and starts a new one |
| "Claude, chat on" / "Claude, chat off" | Includes recent chat messages with questions, or leaves them out |
| "Claude, seriousness 50%" | From 0% (only jokes) to 100% (brief and precise) |

"Jarvis" works in place of "Claude" in all of these. The Awake switch and Reset button do the same as the spoken commands, and the ? button lists them all. The microphone stays open while
asleep, because it has to hear the wake phrase.

## How it works

Microphone → Silero voice detection → Whisper small.en on the GPU → command parser → `claude -p`

Speech recognition runs on this machine and is set to English. It uses the default Windows
microphone; a headset is much more accurate than a laptop microphone across the room. Only the text of a question is sent to
Claude. Claude runs without tools.

The conversation is kept until you reset it, including after a restart, in
`%LOCALAPPDATA%\Jarvis\conversation.json`. Each question is sent along with about the last 40,000
characters of it.

- `src/command.rs` recognizes the phrases
- `src/session.rs` holds the active/inactive rules
- `src/conversation.rs` keeps and saves the conversation
- `src/claude.rs` sets the system prompt
- `src/settings.rs` lists the models and effort levels to pick from
- `src/whisper.rs` runs whisper.cpp as a private local server
- `src/speech.rs` sets how long a pause ends a question

## Voice

Answers are read aloud on the default Windows speakers by Qwen3-TTS, running on the GPU. The Voice
picker lists the recordings in the `voices` folder, which comes with Forsen and Duke Nukem. To add one,
put in a clear WAV recording of about 10 seconds, such as `voices\Alex.wav`, and exactly what is said in
it as `voices\Alex.txt`, then restart Jarvis. Only clone voices you have permission to use. Without any
recordings, answers are only shown as text.

A new question, stop, sleep, and reset all interrupt it.

## Live chat

The panel on the left shows the destiny.gg chat, read-only and without an account. Messages from
people who get muted or banned are removed. The speech bubble button hides the panel. The latest
messages (0 to 300, set by the "Include chat" slider) are sent to Claude with each question,
and a dot marks those messages.

## Testing without a microphone

```powershell
cargo test
cargo run --release -- --replay question.wav sleep.wav   # 16 kHz WAV files
```

## Credits

`assets/yelp.wav` is [DogYelp.wav](https://freesound.org/people/TobiasKosmos/sounds/163280/) by
TobiasKosmos, licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). It was
trimmed, raised in pitch, and made louder.

The Inter and Poppins fonts are licensed under the SIL Open Font License; the license texts are in
`assets/fonts`.

The recordings in `voices` belong to their respective owners, who are not affiliated with this project.
