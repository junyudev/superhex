# Dictation

## Choose where speech goes

General → Speech offers **Cloud**, **GPT** and **Local model**. VoiceBuddy
Cloud is the default choice on every OS. Hex uses local transcription until you complete setup
or import a working configuration. The first-run chooser waits for you to
continue before registering, importing or downloading a model.

- **Set up** registers a random device identity and verifies it with a second
  connection. Hex reads no hardware identifier for registration.
- **Use it** imports a MouseVoice configuration found on this Mac. Hex checks
  for it while showing setup.
- **Choose file…** imports a configuration you select. Hex leaves the source
  alone, saves a private copy in the Hex data folder as `voice-buddy.json`
  (0600), and copies its speech options into Settings.

Once set up, the Speech row names the host that receives your voice while
you dictate. In **Options**, test the connection, change polishing, repetition
removal, paragraph breaks or Traditional Chinese, replace the configuration,
or confirm removal. If the service refuses the configuration, set up again
or choose another file. Changing `dictation_backend` alone never registers
or imports an identity.

Choosing a local model in Settings, the menu bar or `hex model use` switches
dictation to Local. Choosing a cloud keeps your local model selection.
Meetings, Annotate, host audio and `/streams` still use local models.

## Beyond dictation

The same choice reaches the recordings Hex is handed, through
`dictation::recording`. Each goes whole to the service, with no HUD, Buddy,
held retry or History entry. GPT stands in for VoiceBuddy Cloud as it does
for a dictation, and its tokens count in GPT's usage.

```ts
Where speech goes                            // hex speech [use|test]
├── hex transcribe <file>                    // where dictation goes; --speech, --raw
│   └── POST /transcriptions?speech=voice_buddy|gpt|local&raw=true
│       (no model named: where dictation goes; two-minute pieces)
└── History › Transcribe again               // Labs › Keep recordings
    └── VoiceBuddy Cloud and GPT, once set up, above the installed models
```

A file is polished as a dictation is; `--raw` turns polishing off for both
services (GPT gets its word-for-word instructions, whatever your own say).
stderr names the service a file is sent to. `hex speech` reports the choice
and each service from the saved settings, `speech use` saves it in the
running app, and `speech test` reaches VoiceBuddy Cloud without audio. Set a
service up or disconnect it in the app.

## Dictate with GPT

```ts
General › Speech › GPT                      // dictation.gpt
├── Connect → reads Codex's sign-in ($CODEX_HOME or ~/.codex/auth.json)
│   ├── ChatGPT sign-in found → gpt.connected, Speech = GPT
│   └── none (or an API key) → "Sign in to Codex with ChatGPT on this Mac first."
│       ("…on this computer first." on Windows and Linux)
├── While you speak → VoiceBuddy Cloud, when set up, shows the words (gpt.live_words)
├── Each dictation → the whole clip, as Ogg Opus (16 kHz mono, 24 kbps), to GPT-6.3-Astra
│   ├── POST chatgpt.com/backend-api/codex/responses, streamed, store: false
│   ├── service tier: Fast (priority, default) or Standard (gpt.service_tier)
│   ├── waits 45 s plus the clip's length, at most 10 minutes
│   ├── instructions: polish like VoiceBuddy Cloud, shaped by the voice options
│   │   and naming your vocabulary terms
│   └── the HUD follows the words as they stream; the paste waits for the end
├── Options → shared voice options, live words, Buddy rules, service tier and usage,
│   Prompts, Disconnect
└── Sign-in expired or gone → row says so; dictation stays local meanwhile
```

Connecting is your consent to send audio to OpenAI. Hex reads Codex's
`auth.json` fresh for each request and never writes or refreshes it, so
Codex keeps its own sign-in; open Codex to renew an expired one. GPT hears
the whole clip once you stop, so its text arrives a few seconds after
release. Meanwhile, with VoiceBuddy Cloud also set up, **Live words from
VoiceBuddy Cloud** (on by default) shows the words as you speak: the audio
also goes to that service, its words stay on the HUD until GPT's replace
them, and they are the words heard if GPT can't finish.
`gpt.model` (default `gpt-6.3-astra`) names another model.
`~/.config/voicebuddy/gpt-instructions.md`, when present and not empty,
replaces the built-in instructions (the voice options then no longer shape
them; the vocabulary still follows). VoiceBuddy reads it for each dictation,
so an edit applies to the next one; delete it to return to the built-in.

**Service tier** in GPT's options picks **Fast** (OpenAI's priority tier,
about twice as quick, using more of the ChatGPT plan) or **Standard**. Under
it, today's and the last seven days' tokens and dictations on the current
model. Each request's tokens come from OpenAI's completed response, with the
tier VoiceBuddy asked for (the service reports `default` either way), and are
kept for 90 days in the private `gpt-usage.json` beside History, with no
text. A History entry GPT wrote shows its tokens and tier.

With GPT connected, **Fall back to GPT-6.3-Astra** appears under VoiceBuddy
Cloud (on by default, `gpt.fallback`). When VoiceBuddy Cloud can't finish a
dictation, GPT transcribes the same recording at once instead of the
service's own retry, and History names GPT as the model. The menu bar's
Speech Model menu lists both clouds; choosing one that can't run opens
Settings.

## Windows and Linux

Cloud, GPT and Buddy rules work as on macOS. The listener opens the chosen
service's session once a hold counts, and `dictation::remote` holds the
transcript, failure and recovery logic all three share: a dictation a
service couldn't finish waits on the same capsule, its retry pastes into the
app in front between dictations, and Buddy's rule proposals and edits appear
as they do on a Mac. Enhanced dictation, the menu bar's Speech Model menu and
direct mouse access stay macOS-only.

## Enhanced dictation

On macOS, set up **Cloud** in **General → Speech**. Open **General →
Enhanced dictation** beside the shortcut settings and connect GPT through
Codex if needed. Cloud stays selected. Choose how to ask GPT to finish one
recording.

| Choice | Gesture |
| --- | --- |
| Double-tap or hold (default) | Use either gesture below. |
| Double-tap to start | Tap twice within 300 ms. The first press starts recording immediately. Tap once more to finish. |
| Hold to finish | Tap to start. When done, hold the shortcut until the sparkle shows GPT (300 ms), then release. A shorter press finishes with Cloud. |
| Separate shortcut | Record a keyboard or mouse shortcut for GPT. It follows the current shortcut mode and leaves the main shortcut alone. |
| Off | Disable both gestures and the separate shortcut. Keep your GPT connection and fallback preference. |

The gestures use **Tap** mode on the main shortcut, and on Labs › Second
dictation shortcut, which dictates the same way. A regular tap to start
and tap to finish keeps the usual Cloud behavior, including its fallback
preference. Cancel with the usual cancel shortcut. The separate binding
stays saved while another choice is selected.

Cloud supplies the live words. On an enhanced finish, VoiceBuddy sends
the full recording to OpenAI, keeps the words visible while GPT works
and inserts only the final result. If GPT fails, choose **Try again** to
repeat the request with Buddy rules or explicitly paste the words heard.
The next recording starts with your usual settings.

## Buddy rules

Buddy rules come on with **GPT** under General → Speech (`gpt.buddy`, on by
default); turn them off in **GPT → Options**. Use the usual dictation shortcut.
VoiceBuddy listens only during the recording. It sends the clip and all saved
rules to OpenAI together once you stop.

- **Edit once.** “I'll be ten minutes late. Buddy, make that polite and
  translate it into Japanese.” You can also give instructions first. To
  experiment with sound, count aloud, clap between two numbers, then say
  “Buddy, insert [clap] where you heard a clap.” Recognition depends on the
  audio and the model.
- **Teach.** “Buddy, remember that when I end with ‘in English’, write
  everything before it in English.” Check the proposal beside the HUD and
  click **Save**. The next time, just end with “in English”.
- **Revise.** “Buddy, change my ‘in English’ rule to use Japanese.” Compare
  both versions before replacing the old one. “Buddy, forget my ‘in English’
  rule” asks you to confirm removal. **GPT → Options** lists the saved rules;
  × removes one at once. Cancel or begin a new dictation to dismiss a proposal.

Rules are plain text, at most 24 entries of 120 characters each. Only a
confirmed change writes the private `buddy-rules.json` in Application Support.
Turning Buddy rules off keeps the file. A pending proposal neither inserts text
nor enters History. Use the raw shortcut to dictate without invoking Buddy.
Automatic Cloud fallback and service requests also bypass Buddy. Only a
retry of an explicitly enhanced recording can use Buddy rules again.

The model classifies each response as ordinary dictation, an edit, a
proposed change or a request for clarification. VoiceBuddy checks the
response before delivery. Edits bypass mode processing and automatic Return.
Normal dictation keeps the existing output pipeline. Triggers, including
sound cues and the distinction between quoting and invoking a command, are
interpreted by the model and can be misheard.

## Edit prompts

Open **General → Application → Prompts**, or **GPT → Options → Prompts**.
Choose a prompt to see its current text. **Restore default** puts the built-in
text in the editor. **Save** applies the draft to the next request. **Cancel**
leaves the saved prompt untouched. Restoring GPT dictation reconnects its text
to the current voice options. Words from Vocabulary, confirmed rules, runtime
context and the required response format are provided separately.

Overrides are UTF-8 Markdown files up to 64 KiB under
`~/.config/voicebuddy/`. An empty or absent file uses the current default.
The editor checks for changes made outside the window before writing.

| What the prompt controls | File |
| --- | --- |
| GPT dictation | `gpt-instructions.md` |
| Buddy trigger, edits and teaching | `buddy-instructions.md` |
| OpenCode rewrite, before mode instructions | `opencode-rewrite.md` |
| Apple Intelligence cleanup, neutral voice and coding prompts | `apple-cleanup.md`, `neutral-voice.md`, `prompt-rewrite.md` |
| Meeting summary and provisional title | `meeting-summary.md`, `meeting-title.md` |
| Live and final chapters | `live-chapters.md`, `final-chapters.md` |

## Recover a dictation

VoiceBuddy Cloud shows live words even with the Live text lab off. If the
connection drops, Hex keeps recording. On release, the line stays visible
while the service finishes and, if enabled, polishes the text. Hex retries a
transient failure once with the whole clip, or hands it to GPT when GPT
stands in. Results go through the same ordered output queue as local
dictations.

If a paste still fails at the speech step, focus the destination before
choosing **Try again**, **Try GPT** (when GPT is connected and hasn't just
failed too), using an installed local model, or pasting the words heard so
far. The capsule offers at most three. Pasting heard text skips further processing. A rejected
configuration offers Settings. [`hex dictation retry`](cli.md) requests
another attempt for the newest held clip.

Hex holds up to eight failed paste clips in memory for ten minutes, with
128 MiB of audio in total and 64 KiB of heard text per clip. Dismissal,
expiry or quitting releases the clip. Failed clips stay out of History and
diagnostic recordings. Print and programmatic requests return the failure
to their caller without holding a clip.

## Record a mouse shortcut

Click Record, then press and release a button anywhere. Mouse 1, 2 and 3
mean left, right and middle. Hold a modifier to record a left or right
click. Release a button already held when recording started before using it.
Escape or Cancel ends recording. No Labs switch is needed.

For buttons macOS doesn't deliver as ordinary mouse events, allow Input
Monitoring in the mouse access row. Hex listens only for physical pointer
buttons 3–32. An ordinary event for the same button within 80 ms takes
precedence. Otherwise the shortcut is read from the mouse's own reports,
for example `option+mouse5@native`. It names the button, not the mouse, so
it works on any mouse, including one that changes identity between cable,
receiver and Bluetooth. If access is revoked, restore
it in System Settings or record a different shortcut. Ordinary mouse
shortcuts keep working without direct device access.

## Verification

Run `scripts/check voice_buddy gpt dictation recognition suppression mouse shortcut speech pieces`
for the backend, capture, ordering, recovery, file and shortcut contracts. GPT's
request, event stream, sign-in reading and instructions are covered by
`dictation::gpt` tests; none of them reaches OpenAI. The
`mac-voice-buddy-*` and `mac-onboarding-voice-buddy*` scenes use fixtures.
They cannot verify a real service connection, OS permission prompts, physical
button delivery or pasting into another app.
