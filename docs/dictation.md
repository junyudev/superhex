# Dictation on macOS

## Choose where speech goes

General → Speech offers **Cloud** and **Local model**. VoiceBuddy Cloud is the
default choice on macOS. Hex uses local transcription until you complete setup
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
dictation to Local. Choosing VoiceBuddy Cloud keeps your local model selection.
Meetings, Annotate, host audio and retranscription still use local models.

## Recover a dictation

VoiceBuddy Cloud shows live words even with the Live text lab off. If the
connection drops, Hex keeps recording. On release, the line stays visible
while the service finishes and, if enabled, polishes the text. Hex retries a
transient failure once with the whole clip. Results go through the same ordered
output queue as local dictations.

If a paste still fails at the speech step, focus the destination before
choosing **Try again**, using an installed local model, or pasting the words
heard so far. Pasting heard text skips further processing. A rejected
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

Run `scripts/check voice_buddy dictation recognition suppression mouse shortcut`
for the backend, capture, ordering, recovery and shortcut contracts. The
`mac-voice-buddy-*` and `mac-onboarding-voice-buddy*` scenes use fixtures.
They cannot verify a real service connection, OS permission prompts, physical
button delivery or pasting into another app.
