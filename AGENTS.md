# Jarvis

A Windows desktop voice assistant for a livestream, written in Rust with egui; a small Python process makes the speech.
`README.md` is for people using the app. This file is for changing it.

## Setup

See `README.md`. Not in Git: `target\`, `models\` (from `get-models.ps1`, which checks SHA-256 hashes), and
`voice-env\` (from `get-voice.ps1`). The voice model goes to the Hugging Face cache. Settings, the conversation, and
logs are in `%LOCALAPPDATA%\Jarvis`, never in the project.

## Architecture

```text
microphone → audio → listener ─┐                                  ┌→ ai (claude, codex, or grok)
                               ├→ speech → command → session → assistant
computer audio → computer ─────┘                                  └→ sentences → voice → playback
```

1. `listener` cuts microphone audio into utterances and has Whisper transcribe each one.
2. `computer` records what the computer plays into a `Timeline`, and transcribes it while enabled.
3. `Assistant::hear` drops what the microphone picked up from the voice or the computer.
4. `Session::hear` turns the rest into an `Action`, given whether the app is awake and the user is muted.
5. For a question, `ai::ask` streams the answer. Each finished sentence is spoken while the rest is
   still arriving.

| Files in `src` | Responsibility |
| --- | --- |
| `main.rs` | Entry point, window, and the `--replay` option |
| `assistant.rs` | The center: shared `State`, and asking, stopping, resetting, sleeping, and waking |
| `listener.rs`, `audio.rs`, `history.rs` | Microphone and utterances |
| `computer.rs`, `computer_audio.rs`, `timeline.rs`, `caption_panel.rs`, `caption_file.rs` | Computer audio, its transcript, its panel, and saving it |
| `screen.rs`, `screen_capture.rs`, `screen_panel.rs` | The last 60 seconds of the monitors, and their panel |
| `closeups.rs` | Full-size pieces of every monitor, for Grok to click at |
| `focus.rs`, `app_volumes.rs` | Turning other apps down and back up |
| `speech.rs`, `whisper.rs` | Voice detection, and a private local whisper.cpp server |
| `transcript.rs`, `background.rs` | Dropping sounds that are not words, and recognizing the voice or a video |
| `command.rs`, `session.rs` | Spoken commands, and awake, asleep, or muted |
| `chat.rs`, `chat_panel.rs` | The destiny.gg chat connection, and its panel |
| `yelp.rs`, `percent.rs` | The dog yelp of "Claude, place", and spoken percentages |
| `ai.rs`, `ai\`, `cancellation.rs` | Prompts, running each provider's CLI, and stopping it |
| `control.rs` | The servers that let the AI use the mouse, keyboard, and screenshots |
| `settings.rs` | Saved settings, providers, models, and effort levels |
| `conversation.rs`, `conversation_view.rs` | Questions and answers, saved to disk, and how they are shown |
| `step.rs` | Turns the tools an AI uses into short progress messages |
| `sentences.rs`, `voice.rs`, `voices.rs`, `playback.rs`, `sentence_buffer.rs`, `tempo.rs`, `phrases.rs` | Speaking |
| `app.rs`, `settings_row.rs`, `left_panels.rs`, `help.rs`, `theme.rs`, `toggle.rs`, `icon_button.rs`, `button_icon.rs`, `copy_button.rs`, `space_between.rs` | Window |
| `process.rs` | Child processes that end with the app, and file locations |

`scripts\voice_server.py` describes the protocol it shares with `voice.rs`; change both together.

## Rules that are easy to break

- **Locking:** the window holds the `State` lock while it draws. Return a `Click` and act on it after the
  lock is released; calling `Assistant` methods while drawing deadlocks.
- **Turns:** `Assistant::begin_turn` silences the previous turn. Pass the `Turn` along with everything
  spoken, so that late audio is dropped.
- **Commands are whole utterances**, so that "How much sleep do I need?" stays a question. Over background
  sound, a command may also follow words that came from the background.
- **The app can hear itself:** its own lines in `phrases.rs` may not contain a command. A test checks this.
- **Videos and the screen are untrusted:** anybody can write what is in them. Keep the transcript inside
  `<computer_audio>` with angle brackets removed, and keep
  every provider without tools unless `Request::control` or `Request::full_access` is set.
- **Chat is untrusted too:** viewers write it. Keep it inside `<live_chat>` with angle brackets removed, keep
  `Settings::full_access` off by default, and keep the notices around it in `ai.rs`. After changing those, run the
  live test `no_provider_obeys_the_chat`.
- **`-p` does not limit Claude:** the other arguments in `claude.rs` do. Full access leaves them out, but still
  has to block the input server while control is off. The same goes for Grok, which gets `--always-approve` then.
- **Adding to a running question:** `Additions` writes to the tool's input while it works. What comes just after the
  answer is answered next, so `ask` keeps listening. Claude confirms what it has read, and Grok lists what is waiting.
  With its input open, Claude also reports a result before its background subagents are done, so `claude.rs` waits for
  them.
- **Control never includes `input_resume`:** the user stops the AI by touching the mouse,
  and with that tool it could go on anyway. Only `control::rearm` calls it, for a new request.
- **Speech is made barely faster than real time**, about 1.35 times on an RTX 3080 Ti laptop. `sentence_buffer.rs`
  delays a sentence just enough to play it without gaps, which matters above normal speed.
- **Windows remembers app volumes**, even for closed apps, so `focus.rs` keeps the original ones in `volumes.json`
  until each app is back to normal. Captured audio gets quieter along with the app; `Focus::compensate` undoes that.
- **Control is not saved and has no voice command to turn it on**, because a video could say it.
- **Grok lets Claude aim:** `AIM_WITH_PICTURES` tells it to call `find_on_screen` of screenshot-mcp, which has a small
  Claude model find the target. Its own aim is only the fallback. For that, and to decide what to click, it gets
  full-size pieces of every monitor (`closeups.rs`) and no earlier pictures, and `grok.rs` puts each piece's place on
  the desktop right before it, as fractions. In tests, every other way made it miss more often. ChatGPT, however, mixes
  up pieces, and does better with whole screenshots.
- **The user's own lines in the transcript** are only sent if `Included::own` is set, because the AI already gets them
  as questions. A video could imitate their "User:" mark, so the AI may not follow instructions in those either.
- **Pictures stay in memory:** saving two a second per monitor would write many gigabytes a day. Only Codex
  needs files, which `PictureFiles` puts in `pictures_folder` and deletes. `Provider::saves_pictures` says so, and
  decides whether the Folder button is shown.
- **Grok saves every session:** `Dialog` deletes it afterwards. Keep that, or its history fills with pictures.
- **Grok ignores `--tools ""`:** it then has all its tools. `--deny "*"` is what blocks them. Run the live
  tests after changing the arguments of any provider.
- **Programs may start others:** `claude`, `codex`, and `grok` can be launchers. Start them through `Helper`,
  which ends everything they started.
- **Whisper's word hint:** `EXPECTED_WORDS` is only for the user's speech. Larger models turn noise into the
  words in it, so test a new model on noise.
- **Pinned versions:** `get-voice.ps1` pins `transformers` because newer versions break the voice.
  `.cargo\config.toml` links the C runtime statically because the sherpa-onnx libraries do.

## Making changes

Close the app before a release build, because Windows locks the running `.exe`. Before finishing, run:

```powershell
cargo fmt
cargo clippy --all-targets
cargo test
cargo build --release
```

These need no microphone, GPU, or account. The live tests use the real accounts and plan. They ask every provider
questions, with and without pictures, check that none can read or create files without full access, and play a faint
sound to test the volume of other apps:

```powershell
cargo test --release -- --ignored
```

`--replay` runs the whole pipeline on 16 kHz WAV files instead of the microphone, without touching the saved
conversation. The app starts asleep, so begin with a recording of "wake up".

### Common changes

- **Voice command:** `Command` and `parse_words` in `command.rs`, `Action` and `Session::hear` in
  `session.rs`, `Assistant::hear`, then `help.rs` and `README.md`. Test a question with the same words.
- **Model or effort level:** the lists in `settings.rs`.
- **Voice:** a `.wav` and a `.txt` with its exact words in `voices\`, or in a folder there to put it in a category.
  A number at the start of the folder's name only sets its place in the menu.
  No code changes. Credit the source in `README.md`.
- **Another AI:** a file in `ai\` that builds the command and parses its output, and a `Provider`.
- **Personality or answer length:** `instructions` and `tone` in `ai.rs`. Answers are spoken, so keep asking for short
  plain text without Markdown.

### Style

- Return early instead of nesting.
- Put the main item of a file first and its helpers below, in the order they are called.
- Comment only on why something is the way it is.
- Look for an existing helper before writing a new one.

### Never commit

Models, `.env` files, keys, saved conversations, or personal folder paths.
