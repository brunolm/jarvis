# Jarvis

A Windows desktop voice assistant for a livestream. It listens all the time, answers "Hey Claude …"
through the `claude` command line, shows the answer, and reads it aloud in a cloned voice. It also shows
the destiny.gg chat. Written in Rust with egui; a small Python process makes the speech.

`README.md` is for people using the app: voice commands, features, and credits. This file is for changing it.

## Setup

Needs Windows, an NVIDIA GPU, and these tools:

- Rust 1.98 or newer with the MSVC toolchain
- PowerShell 7
- [uv](https://docs.astral.sh/uv/), to install Python and the voice packages
- [Claude Code](https://code.claude.com), signed in, with `claude` on `PATH`

```powershell
.\scripts\get-models.ps1    # speech recognition, about 0.9 GB, into models\
.\scripts\get-voice.ps1     # voice packages and model, about 7 GB, into voice-env\ and the Hugging Face cache
cargo run --release
```

None of these are in Git:

| Path | What it is | How to get it |
| --- | --- | --- |
| `target\` | Build output | `cargo build --release` |
| `models\` | Whisper small.en, a CUDA build of whisper.cpp, and the Silero voice detector | `get-models.ps1`, which checks SHA-256 hashes |
| `voice-env\` | Python 3.12 with PyTorch and `faster-qwen3-tts` | `get-voice.ps1` |

The voice model, `Qwen/Qwen3-TTS-12Hz-1.7B-Base`, is downloaded to the Hugging Face cache in the user folder.

### Voices

`voices\` comes with Forsen and Duke Nukem. Each voice is a pair of files, and the file name is the name in the Voice picker:

- `voices\Alex.wav`: about 10 seconds of clear speech from one person
- `voices\Alex.txt`: exactly what is said in it

Restart Jarvis after adding one. Without any, answers are only shown as text.

## Architecture

```text
microphone → audio → listener (voice detection, Whisper) → command → session → assistant
                                                                                   │
              speakers ← playback ← voice ← sentences ← claude (claude -p) ←───────┤
                                                                                   │
                                      app (window) ← State ← conversation, settings, chat
```

1. `listener` cuts microphone audio into utterances and has Whisper transcribe each one.
2. `command::parse` turns a transcript into a `Command`, or nothing.
3. `Session::hear` decides what it means right now, given whether Jarvis is awake or waiting for a
   question, and returns an `Action`.
4. `Assistant` carries out the action. It owns `State`, which the window draws from.
5. For a question, `claude::ask` streams the answer. Each finished sentence is spoken while the rest
   is still arriving.

### Where things are

| Files in `src` | Responsibility |
| --- | --- |
| `main.rs` | Entry point, window, and the `--replay` option |
| `assistant.rs` | The center: shared `State`, and asking, stopping, resetting, sleeping, and waking |
| `listener.rs`, `audio.rs`, `history.rs` | Microphone, voice detection, and utterances |
| `speech.rs`, `whisper.rs` | Speech recognition, through a private local whisper.cpp server |
| `command.rs`, `percent.rs` | Spoken phrases, and names that are often misheard |
| `session.rs` | Awake or asleep, and the 8 seconds to ask after a bare "Hey Claude" |
| `claude.rs`, `cancellation.rs` | Prompts, running `claude -p`, and stopping it |
| `conversation.rs` | Questions and answers, saved to disk |
| `sentences.rs`, `voice.rs`, `voices.rs`, `playback.rs` | Cutting answers into sentences and speaking them |
| `phrases.rs`, `yelp.rs` | Sleep and wake lines, and the yelp |
| `chat.rs`, `chat_panel.rs` | The live chat connection, and its panel |
| `app.rs`, `help.rs` | Window layout, and the list of voice commands |
| `theme.rs`, `toggle.rs`, `icon_button.rs`, `space_between.rs` | Colors, fonts, and reusable controls |
| `settings.rs` | Saved settings, and the models and effort levels to pick from |
| `process.rs` | Child processes that end with Jarvis, and finding project files |

`scripts\voice_server.py` is the speech process. Its opening comment describes the protocol it shares
with `voice.rs`; change both together.

Conversation, settings, and `voice.log` are in `%LOCALAPPDATA%\Jarvis`.

### Rules that are easy to break

- **Locking:** the window holds the `State` lock while it draws. Return a `Click` and act on it after the
  lock is released; calling `Assistant` methods while drawing deadlocks.
- **Turns:** `Voice::interrupt` starts a new `Turn` and silences the previous one. Pass the `Turn` along
  with everything spoken, so that late audio is dropped.
- **Commands are whole utterances:** except for questions, a command must be everything that was said,
  so that "Hey Claude, why do cats sleep so much?" stays a question. Only stopping is also found inside
  other speech, because Jarvis may be talking over it.
- **Jarvis can hear itself:** nothing it says on its own may contain a command. A test checks the phrases.
- **Chat is untrusted:** viewers write it. Keep it inside `<live_chat>` with angle brackets removed, and
  keep Claude running without tools.
- **Whisper needs its word hint:** `EXPECTED_WORDS` in `speech.rs` is what makes small.en hear "Claude".
  large-v3-turbo transcribes noise as "Claude, sleep" with the same hint, so test a new model on noise.
- **Answers are spoken:** prompts must keep asking for short plain text without Markdown.
- **Pinned versions:** `get-voice.ps1` pins `transformers` because newer versions break the voice.
  `.cargo\config.toml` links the C runtime statically because the sherpa-onnx libraries do.

## Making changes

Close Jarvis before a release build, because Windows locks the running `.exe`. Before finishing, run:

```powershell
cargo fmt
cargo clippy
cargo test
cargo build --release
```

Tests need no microphone, GPU, or Claude account. To try the whole pipeline without a microphone, replay
16 kHz WAV files; this does use Claude, and leaves the saved conversation alone:

```powershell
cargo run --release -- --replay question.wav
```

### Common changes

- **Voice command:** add it to `Command` and `parse_control` in `command.rs`, to `Action` and
  `Session::hear` in `session.rs`, and to `Assistant::hear`. Add tests, including a question with the same
  words that must stay a question. List it in `help.rs` and `README.md`.
- **Setting:** add a field and default to `Settings`, then a control in `app.rs`. Missing fields in a saved
  file get their defaults.
- **Claude model or effort level:** `Model` and `Effort` in `settings.rs`.
- **Personality or answer length:** `system_prompt` and `tone` in `claude.rs`.
- **Sleep and wake lines:** `phrases.rs`. Keep them to nine words or fewer.
- **Colors and fonts:** `theme.rs`.
- **Icon:** replace `assets\icon.png` and `assets\icon.ico`.

### Style

- Return early instead of nesting.
- Put the main item of a file first and its helpers below, in the order they are called.
- Comment only on why something is the way it is, never on what the code does or how it came to be.
- Look for an existing helper before writing a new one.

### Never commit

Models, `.env` files, keys, saved conversations, or personal folder paths. `.gitignore`
covers the usual names, but check `git status` first.
