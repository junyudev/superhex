---
name: voicebuddy
description: Use VoiceBuddy, the person's voice input app, from the command line. Transcribe an audio or video file with VoiceBuddy Cloud, GPT or a local model; read dictation history and meeting transcripts; teach it names it mishears; check or change where dictation's speech goes. Use when asked to transcribe a recording, what was said in a meeting, to search past dictations, to add vocabulary, or to set up and configure VoiceBuddy.
---

# VoiceBuddy

VoiceBuddy turns speech into text at the cursor on macOS and Windows: the
person holds a shortcut, speaks, and lets go. Speech goes where they chose:
VoiceBuddy Cloud, GPT through their own Codex sign-in, or a model on this
computer. The `voicebuddy` command drives the app and reads what it keeps on
this computer.

Website: https://voicebuddy.jyu.app. Source: https://github.com/junyudev/superhex
(MIT), built on https://github.com/anomalyco/hex.

## Check what is installed

```sh
voicebuddy --version
voicebuddy status --json
voicebuddy speech
```

`voicebuddy status --json` says what the app is doing. On Windows, Setup puts
`voicebuddy` on PATH. On a Mac, the app links it into `/opt/homebrew/bin`,
`/usr/local/bin`, or `~/.local/bin` when it first launches. If the command is
still missing there:

```sh
ln -s /Applications/VoiceBuddy.app/Contents/MacOS/voicebuddy ~/.local/bin/voicebuddy
```

Do not install VoiceBuddy unless the person asks; it downloads from
https://voicebuddy.jyu.app. Read-only commands need no running app.

## Where speech goes

```sh
voicebuddy speech                    # dictation's service, and what each one needs
voicebuddy speech --json
voicebuddy speech test               # does VoiceBuddy Cloud answer? can GPT sign in?
voicebuddy speech use gpt            # cloud, gpt or local, in the running app
```

- VoiceBuddy Cloud and GPT send the audio off this computer. The local model
  keeps it here and must be downloaded first (`voicebuddy model list`).
- Setting up VoiceBuddy Cloud or connecting GPT happens in the app, under
  Settings › General › Speech. Leave that to the person.
- `speech test` sends no audio. For GPT it only checks the Codex sign-in.
- Don't switch services unless asked.

## Transcribe a file

```sh
voicebuddy transcribe memo.m4a                       # where dictation goes
voicebuddy transcribe interview.wav --raw            # word for word
voicebuddy transcribe call.mp3 --speech local        # stays on this computer
voicebuddy transcribe memo.m4a --speech gpt --json
voicebuddy transcribe interview.wav > transcript.txt
```

- It reads WAV, AIFF, CAF, FLAC, MP3, Ogg, WebM, and MP4/M4A/MOV, including
  a video's soundtrack, and works whether or not the app is running.
- By default the file goes where dictation goes. When the audio leaves this
  computer, stderr says where: `VoiceBuddy is sending memo.m4a to VoiceBuddy Cloud.`
- Text comes out polished like dictation: fillers gone and repeats merged.
  Use `--raw` for a full record (meetings, interviews, quotes), since
  polishing can drop a passage said twice.
- `--speech cloud|gpt|local` picks the service; `--model <id>` picks a local
  model. Long files go in pieces of up to two minutes, joined with a space.
- stdout carries only the transcript. Exit 4 means no speech was heard.
- A recording of other people, such as a meeting or a call, goes to a cloud
  service only if the person expects it. Otherwise ask, or use
  `--speech local`.

## Read meetings

Meetings, off until it is turned on in the Meetings tab, transcribes calls on
this computer with the local model.

```sh
voicebuddy meetings list --since 7d --json          # ids, titles, times, durations
voicebuddy meetings show latest --md                # the whole transcript as Markdown
voicebuddy meetings show <id> --from 12:30 --to 18:00 --md
voicebuddy meetings chapters latest --json          # topics with time spans
voicebuddy meetings search 'release schedule'       # ranked passages across meetings
voicebuddy meetings show latest --srt > call.srt
```

- `latest` is the newest finished meeting. A meeting still recording reports
  only its transcript so far.
- Speakers are `You` (the microphone) and `Them` (system audio). Remote
  speakers are not separated.
- Transcripts are speech recognition, so words can be misheard. Decisions and
  action items are in the transcript, not the notes.

## Read dictation history

```sh
voicebuddy history --since 3d --json
voicebuddy history --since 7d --search 'problems board' --json
voicebuddy history --app 'Slack' --grep 'migration' --json
voicebuddy history stats --since 7d --json
```

History keeps text, never audio unless Keep recordings is on. Do not clear it
without an explicit request: `voicebuddy history clear --yes` is permanent.

## Manage vocabulary

Vocabulary is the list of names and terms VoiceBuddy should spell right:
people, products, projects. GPT also reads it as hints. A term can carry
"sounds like" spellings, which are what a transcript shows when VoiceBuddy
mishears it. These commands go through the running app.

```sh
voicebuddy vocabulary list --json                   # every term with its spellings
voicebuddy vocabulary add Nodex                     # a term on its own
voicebuddy vocabulary add Nodex --sounds-like "no decks,node ex"
voicebuddy vocabulary add "Ada Lovelace" --sounds-like "aid a lovelace"
voicebuddy vocabulary remove Nodex
```

- `--sounds-like` takes the misheard spellings, comma-separated. The term is
  the one positional argument, so quote one with spaces.
- To find what to add, read `voicebuddy history --since 7d --json` and look
  in `final_text` for a name that comes out wrong the same way more than once.
  One odd transcript is not a pattern.
- Say what you added. Don't remove or respell a term the person didn't name.
- Without the app running these exit 3 with `not-running`. Start it with
  `voicebuddy start` only if the person asks.

## Drive the app

Only run these when asked; they change the person's computer.

```sh
voicebuddy start
voicebuddy dictation toggle
voicebuddy dictation stop --print               # answers with the transcript
voicebuddy settings list --json                 # every setting, its value and kind
voicebuddy settings get gpt.service_tier
voicebuddy settings set gpt.service_tier standard
voicebuddy labs list
```

Read a setting before writing it, and never change one the person did not
name.

## MCP for apps without a shell

An agent with a shell should run `voicebuddy`. For a client without one, the
read-only MCP server serves meetings and never starts the app.

```sh
claude mcp add voicebuddy -- voicebuddy mcp
```

```json
{ "mcpServers": { "voicebuddy": { "command": "voicebuddy", "args": ["mcp"] } } }
```

Tools: `list_meetings`, `search_transcripts`, `get_transcript`,
`get_meeting_notes`, `get_chapters`.

## Rules

- Never upload or copy audio, transcripts, or history to another service
  unless the person asks for that exact transfer.
- Never delete meetings, clear history, change retention, or set up,
  disconnect, or switch a speech service on your own.
- Say when a transcript is machine recognition, and quote the meeting id and
  time range with any excerpt.
- A read command never launches the app. Don't start it just to read.
