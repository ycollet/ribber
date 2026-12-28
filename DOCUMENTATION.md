# Ribber documentation

See the [README](README.md) for a quick start.

Ribber is a standalone Rust application for audiovisual live coding.
It includes a JavaScript editor and a limited Gibber-style application programming interface (API).
It requires no browser, Node.js, Web Audio, WebGL, or upstream JavaScript libraries at runtime.

**Version 0.2.0** adds isolated script execution, polyphony, drums, local WAV samples, effects, and pattern tools.
It also adds constructive solid geometry (CSG), animation, editor recovery, and native release packaging.
CSG combines shapes through operations such as `Difference(Box(0.7), Sphere(0.85))`.

## Compatibility baseline

The behavioral reference is **Gibber 2.1.0**, application commit
[`f4ec1cce11134ca793eb82b2d73d600b5834f4b2`](https://github.com/gibber-cc/gibber/tree/f4ec1cce11134ca793eb82b2d73d600b5834f4b2),
dated September 17, 2024.
[`compatibility/upstream.toml`](compatibility/upstream.toml) records exact reference files and historical dependency versions.
The committed application bundles, not current library branches, are the reference.

Ribber is an independent, incremental reimplementation, not an upstream release or a drop-in replacement.
Its presets, envelopes, effects, and renderer are native approximations.
Neither sound nor pixels are guaranteed to match Gibber.

## Run

Use a current stable Rust toolchain:

```sh
cargo run --release
cargo run --release -- --file examples/polyphony.js
```

On Debian/Ubuntu, install native build prerequisites first:

```sh
sudo apt-get install build-essential pkg-config libasound2-dev libudev-dev \
  libxkbcommon-dev libx11-dev libwayland-dev libegl1-mesa-dev
```

macOS requires the Xcode command-line tools.
Windows requires the Microsoft Visual C++ (MSVC) Rust toolchain and Visual Studio C++ build tools.
The native editor needs a working desktop and graphics processing unit (GPU) driver.
Live sound uses the default audio output device.
Graphics-only scripts still work without audio; **Retry audio** reconnects.
Linux file dialogs require a working desktop portal, such as `xdg-desktop-portal`.

After building, the executable is `target/release/ribber` (`ribber.exe` on Windows).
The binary includes the JavaScript bootstrap and the example menu.

## Editor and live session

- **Run** evaluates the whole editor immediately.
  **Ctrl/Cmd+Enter** schedules selected text or the current line for the next bar.
- **Ctrl+Space** opens property-aware completion.
  Typing a period opens member suggestions automatically.
  Use arrow keys to choose, Enter or Tab to accept, and Escape to dismiss.
- **F1** or **Help (F1)** opens the offline help viewer and focuses its search bar.
  Search matches topic titles and contents; try `sampler` to find sample instructions.
  Choose a matching topic to read it.
  Documentation renders as Markdown, including tables, links, lists, emphasis, and syntax-highlighted code blocks.
  Bundled documentation links open inside the viewer.
- **Open**, **Save**, and **Save as** import/export local JavaScript.
  Saving replaces the file atomically and preserves existing file permissions.
- **Examples** loads bundled demonstrations without executing them.
- **Overlay code on graphics** switches to a single canvas with editable code
  over the graphics, like Gibber. Uncheck it to restore the split view.
  The setting is remembered with the recovered session.
- Syntax highlighting runs in the background.
  Text remains editable while colors refresh.
  The latest edit replaces obsolete highlighting jobs.
- **Pause/Resume** freezes/restarts musical time.
  **Volume** adjusts stereo output.
- **DC Blocker** removes constant offset with a 5 Hz high-pass filter.
  DC means direct current, a constant signal offset.
  For example, enable it when an asymmetric waveform shifts the audio baseline.
  It starts disabled and remembers your choice across launches.
- **Stop** cancels JavaScript immediately and resets the entire live session.
  **Reset** also creates a fresh session.
  Neither changes editor text.

JavaScript variables persist between successful evaluations.
Errors, deadlines, or native commit failures reset both JavaScript and native engines.
This prevents partially updated or stale state.
A failed evaluation does not restore the previous session.

`console.log` and `console.error` appear in the console.
For example, `console.log(Clock.bpm)` prints the tempo.
Reported source locations are clickable.
Completion and diagnostics are basic, not a language server or debugger.
Ribber recovers editor text, file path, volume, and display and audio preferences between launches.
It saves every ten seconds and on normal exit.
Recovered editor code never executes automatically.
Explicit `--file` overrides recovered editor text.

### Execution, display, and navigation shortcuts

On macOS, Option replaces Alt.
Physical Control also works for command-style shortcuts.

| Shortcut | Action |
| --- | --- |
| Ctrl/Cmd+Enter | Run selection or current line at the next bar |
| Shift+Enter | Run selection or current line immediately |
| Alt+Enter | Run selection or surrounding blank-line block at the next bar |
| Shift+Alt+Enter | Run selection or surrounding blank-line block immediately |
| Ctrl/Cmd+Period or Ctrl/Cmd+Shift+Period | Clear audiovisuals and cancel pending execution |
| Ctrl/Cmd+H | Hide or reveal code, toolbar, and native console |
| Ctrl/Cmd+Alt+B | Toggle the code background in overlay mode |
| Ctrl/Cmd+Equals or Ctrl/Cmd+Minus | Increase or decrease editor font size |
| Ctrl/Cmd+Shift+C | Toggle native camera navigation |
| Ctrl/Cmd+Shift+S | Save the editor as a registered preload |
| Ctrl/Cmd+Shift+L | Load the registered preload into the editor without executing it |

Explicit selections take precedence over line and block execution.
For example, selecting `synth.note(0)` runs only that selection.
With no selection, Shift+Enter runs the cursor's current line.
For example, place the cursor on `synth.note(2)` to trigger that note immediately.
Blocks extend to surrounding empty lines.
Whitespace-only lines remain inside blocks, matching the upstream introductory tutorial.
For example, a line containing one space joins two neighboring statements into one block.
Diagnostics keep the snippet's original document line numbers.

The worker evaluates JavaScript before a timed run's native effects start.
Rust applies the entire returned audio batch at the next bar after compilation finishes.
Graphics and console output follow that bar at the native display cadence.
For example, Ctrl+Enter on `Clock.bpm=100; synth.note(0)` changes both native controls together at the bar.
Only one evaluation may await a bar.
Editing remains available, but further execution waits or can be cancelled with the clear shortcut.
Paused transport rejects bar-timed execution until resumed.
For example, use Shift+Enter while paused to apply controls immediately.
`Clock.quantize` still controls native note and sequence starts; it does not schedule an entire evaluation.
The **Run** button retains whole-document, immediate execution.

Display shortcuts leave code and audio unchanged.
For example, Ctrl+H reveals the same editor text after hiding it.
Font shortcuts affect only editor text and retain sizes from 8 through 36.
For example, Ctrl+Equals increases the editor font without changing toolbar text.
Camera mode releases editor focus.
Use W/A/S/D to move, arrow keys to turn, and Alt to move or turn faster.
For example, enable camera mode and hold W to approach the scene.
Clicking the editor or focusing help stops camera navigation while typing.
Execution and completion shortcuts do not intercept the focused help search.

Completion uses recognized constructors and nested property names without evaluating JavaScript.
For example, `s=Synth(); s.gain.` offers sequence and fade methods, not graphics rendering methods.
Unknown receivers retain generic suggestions.
Completion does not inspect running audio state.

### Native preload consent

Use **Preload > Save editor as preload** to choose a local JavaScript file.
For example, save `Clock.bpm=100;` as `preload.js`.
The registered path persists with native session preferences.
Saving or loading never executes the file.
For example, **Load preload into editor** allows edits before an ordinary Run.
Preloads must be regular UTF-8 files of at most 64 KiB.

Each startup asks before running a registered preload, including startups with an explicit `--file`.
Review the script, then choose **Run once**, **Do not run**, or **Load into editor**.
Closing the prompt never runs code.
For example, choose **Run once** to apply the saved tempo without replacing the current editor.
Approval applies only to that startup and cannot enable future automatic execution.
Preload failures use the same isolated worker and session reset rules as ordinary code.

## Audio and patterns

```javascript
Gibber.clear();
Clock.bpm = 120;
Theory.root = "C3";
Theory.mode = "minor";

var melody = Synth("square.perc", { gain: 0.12 });
melody.note.seq(Pattern([0, 2, 4, 7]).reverse(), [1/4, 1/8, 1/8]);
melody.pan = lfo(0.2, 0.8, 0);

Sphere(0.9).material(Material("blue")).render();
```

Notes are integer scale degrees, not Musical Instrument Digital Interface (MIDI) note numbers.
Use `notec` for fractional degrees and `notef` for direct frequencies.
`null` is a rest.
Rhythm durations are whole-note fractions.
For example, `1/4` is a quarter note, or 0.5 seconds at 120 beats per minute (BPM).
Note and rhythm patterns cycle independently.

Low-frequency oscillators (LFOs) vary controls over time.
For example, `melody.pan = lfo(0.2, 0.8, 0)` moves the sound between channels.

| Area | Supported API |
| --- | --- |
| Synths | `Synth`, `Monosynth`, `FM`, `PolySynth`, `PolyFM`, `PolyMono`; [constructor families and presets](#constructor-families-and-presets) |
| Additional families | Continuous `Sine`, additive `Pluck`, membrane-style `Conga`, and `PolyConga` |
| Oscillators | `sine`, `saw`, `square`, `triangle` |
| Constructor options | Gain, pitch, voices, stereo spread, oscillators, envelopes, and filters; see [synthesis controls](#synthesis-controls) |
| Approximate presets | Inspect `Synth.list()`, `FM.list()`, and `FM.presets.perc`; catalogs contain only implemented presets |
| Playing | `.note(degree)`, `.chord(degrees)`, `.note.seq(values, durations)`, `.chord.seq(chords, durations)`, `.note.tidal(text, duration)` |
| Controls | Mutable/sequenced/modulated gain, pitch, envelopes, filters, loudness, FM depth/feedback, pulse width, detuning, and Pluck blend |
| Discrete synth settings | Mutable `octave`, `waveform`, `antialias`, `useADSR`, `shape`, `filter`, `filterModel`, `filterMode`; instrument restrictions apply |
| Drums | `Kick`, `Snare`, `Hat`, `Clap`, `Clave`, `Cowbell`, `Conga`; `.trigger`, `.trigger.seq`, `Drums`, `EDrums`, `Hex`, and `Steps` |
| Samples | `Sampler`, voice shorthand, local banks/directories, playback-rate notes, `rate`, `start`, `end`, `loops`, `pick`, `pickplay`, and listing |
| Effects | `Delay`, `Reverb`, native `Freeverb`, `Filter`, `Distortion("earshred")`, `BitCrusher`; multiple sends, variadic `.fx.add(effect1, effect2)` |
| Stereo buses | `Bus2(options)`, named presets, `gain`, `pan`, and effect collections |
| Effect controls | `gain`, `pan`, `mix`; filter `cutoff`; delay `time`, `feedback`, `wetdry`; additional controls below |
| Theory | Note-name or MIDI roots, modes, offline tunings, and Roman degrees; see [scales, tuning, and pitch entry](#scales-tuning-and-pitch-entry) |
| Pattern tools | Live arrays, `Pattern(values)`, `Euclid(pulses, steps, rotation)`, transformations, snapshots, and `.seq(...)` |
| Modulation | `lfo(frequencyHz, amplitude, offset, waveform)`; `sine(frequencyHz, amplitude, offset)` for note patterns |
| Transport | `Clock.bpm`, `.time` in seconds, `.position` in whole notes, `.sampleRate`, time conversions, `.pause()`, `.resume()`, `.quantize`; `Out.gain` |

`Clock.quantize = 1/4` aligns new notes and note-sequence starts to a quarter-note boundary.
`1` aligns them to a whole-note boundary.
It does **not** defer the entire JavaScript evaluation, effect changes, or scene replacement.

Envelopes have a finite hold/gate.
This version does not expose arbitrary note-on/note-off control.
Polyphony replaces existing voices when all available voices are busy.

```javascript
var echo = Delay({ time: 0.3, feedback: 0.4, mix: 0.35 }).bus();
var pad = Synth[4]("bassPad", { gain: 0.1 }).connect(echo);
pad.chord([0, 2, 4, 7]);
Kick().trigger.seq(1, Euclid(4, 16));
```

Drum/sample triggers support strengths from `0` to `1`; `0` and `null` are rests.
For example, `Hat().trigger.seq([1, .5], 1/8)` alternates full and half-strength hits.

### Local samplers

Samples use regular local Waveform Audio File Format (WAV) files, up to eight mebibytes (MiB).
Ribber validates mono/stereo pulse-code modulation (PCM) or floating-point data.
It decodes samples outside the interface and audio threads.
Relative sample paths resolve beside the opened script.
Unsaved/bundled scripts resolve paths against the working directory.
For example, `Sampler("kick.wav").trigger(1)` plays a sample beside your saved script.
Local files require WAV; remote sources use the optional workflow below.
For example, `Sampler("https://example.com/drum.wav")` asks before downloading an uncached sample.
Files require one or two channels, 8000–384000 Hz, and two frames through ten seconds.
For example, a mono 8000 Hz WAV containing one second of audio is valid.
Ribber decodes every requested file before publishing a sampler handle.
For example, `Sampler(["kick.wav","missing.wav"])` fails without consuming an instrument slot.
Each bank allows 32 MiB of decoded mono audio.
Each evaluation allows 64 MiB across all emitted sample commands.
For example, split large bank creation across evaluations while respecting the per-bank limit.
Pass an array of local paths to create a sample bank with up to eight entries.
For example, `drums=Sampler(["kick.wav","snare.wav"], {voices:2})` loads two local sounds.
Object options also accept `files`.
For example, `var drums=Sampler({files:["kick.wav","snare.wav"],voices:2})` creates the same bank.
File arrays preserve their supplied order.
Directories load immediate WAV files in alphabetical order, without recursion.
For example, `Sampler("samples/kicks")` loads up to eight WAV files from your local directory.
Larger directories report an explicit bank-limit error.
Listing scans at most 256 directory entries and never decodes audio.
For example, `Sampler.list("samples")` returns and logs local entries.
Directories with more than 256 entries report an explicit listing-limit error.
`drums.length` reports the entry count.
`drums.files` exposes a read-only list of resolved paths.
For example, `console.log(drums.length,drums.files[0])` shows the count and first file.
Use `drums.pick(1)` to choose a sound, or `drums.pick.seq([0,1], null)` to choose before each trigger.
Direct selection rejects indices outside the bank and rounds fractional indices down.
For example, `drums.pick(.9)` selects the first sound.
Generated selection wraps at the bank length, including ramp endpoints.
For example, `drums.pick.seq(gen(beats(4)*drums.length),null)` cycles through the bank.
`pickplay(index)` selects a buffer and triggers it in one native event.
For example, `drums.pickplay.seq([0,1],1/4)` alternates two sounds.
Each voice retains its selected buffer until the next note replaces it.
For example, `Sampler[5](["kick.wav","snare.wav"]).spread(.95)` supports five overlapping voices with stereo placement.
Sampler notes use playback speed, not scale degrees or the current tuning.
For example, `drums.note(1)` plays normally; `drums.note(-1)` plays backward.
Fractional speeds and note sequences preserve this meaning.
For example, `drums.note.seq([.5,3,-1],[1/4,1/4,1/2])` alternates slower, faster, and reverse playback.
Each voice captures its note speed independently.
The live parent `rate` multiplies that speed and also affects trigger-based voices.
For example, `drums.rate=-1;drums.note(-1)` plays forward because both rates are negative.
Rate controls and note speeds stay between `-16` and `16`.
For example, `drums.rate=gen(1+cycle(1)*.75)` changes playback speed without worker callbacks.
For example, `drums.rate.seq([-1,1,2],1/4)` schedules native rate changes.
`start` and `end` delimit a normalized buffer region from `0` to `1`.
Constructor regions require `start < end`; crossed live bounds produce silence.
For example, `Sampler("kick.wav",{start:.25,end:.75}).note(-1)` reverses the middle half.
For example, `drums.end.seq([.05,.1,.2,.5],1)` changes the playback region on the native clock.
`loops=1` repeats the selected region in either direction; `loops=0` ends playback at its boundary.
For example, `var loop=Sampler("tone.wav",{loops:1});loop.trigger(1)` repeats a local buffer.
Stopping a looping sampler releases its voices and preserves sequence restart handles.
For example, `loop.stop();loop.trigger(1)` stops and retriggers the loop.
Ribber interpolates samples and converts file rates to the output device's sample rate.
For example, an 8000 Hz WAV plays at normal speed on a 48000 Hz device when both rates equal `1`.
Named upstream sample catalogs remain separate work.
For example, `Sampler("cr7030")` requires your own local directory with that name.

### Optional remote samples

The default workflow stays offline and needs no credentials.
For example, `Sampler("kick.wav").note(1)` uses your own licensed local WAV.
Uncached remote constructors request approval in the editor; they never download inside JavaScript evaluation or audio rendering.
For example, `Sampler("https://example.com/kick.wav")` asks for network approval, its license, and its author.
Closing the approval window denies access and logs an error.
For example, choose **Deny** to keep your current audio session running without the new sample.
The editor permits four pending requests and one active download.
For example, cancel an active request before approving another.

Freesound accepts IDs, text, options, and bounded raw queries:

```javascript
var a = Freesound(4048);
var b = Freesound("crickets");
var c = Freesound[2]({query:"atari -loop",sort:"downloads",max:2,count:5});
var d = Freesound("query=kick&sort=rating_desc&filter=duration:[0 TO .25]",{count:2});
```

Simple text queries default to one single-event sound, at most half a second.
For example, `{query:"drums",single:false,filename:false,max:5,count:2}` permits longer recordings.
Banks contain one to eight sounds; voice shorthand permits one to eight voices.
For example, `Freesound({query:"beat",count:50})` reports a limit error instead of clipping the bank.
Search text permits 256 bytes; raw queries permit 1024 bytes and only `query`, `sort`, and `filter`.
For example, authentication parameters in a raw query produce an error.
Set `FREESOUND_API_KEY` in the native process environment, never in scripts.
For example, launch Ribber from a shell that already provides your registered API key.
Ribber uses preview audio; original downloads and their OAuth authentication are outside this scope.
See [Freesound authentication and downloads](https://freesound.org/docs/api/overview.html).
Freesound provides free API access for noncommercial purposes; commercial API use requires a separate agreement.
For example, review [Freesound API terms](https://freesound.org/docs/api/terms_of_use.html) before distributing a commercial integration.

Prepare the exact query through the shared native downloader:

```sh
ribber samples '{"query":"kick","count":2,"max":1,"single":false}' --allow-network
ribber check examples/remote-samples.js
ribber samples 'https://example.com/kick.wav' --allow-network --license cc-by --author 'Example creator'
```

The first command prepares `examples/remote-samples.js`; the second checks it entirely offline.
Run `ribber samples SOURCE` without network approval to inspect an existing cache entry and its attribution.
For example, `ribber samples 4048` prints the cached sound's creator, source, and license.
The cache defaults to `$HOME/.ribber/sample-cache`; `RIBBER_SAMPLE_CACHE` overrides its location.
For example, launch both preparation and Ribber with `RIBBER_SAMPLE_CACHE=/path/to/cache`.
The preparation command also accepts `--cache /path/to/cache`.
`check` and `render` reject uncached requests and never download.
For example, prepare your query before `ribber render script.js --output mix.wav`.

Creative Commons Zero (CC0) permits reuse without required attribution.
Creative Commons Attribution (CC BY) requires creator attribution and the original license.
For example, preserve the manifest's creator, source link, license link, and conversion notice when sharing a CC BY sample.
Creative Commons Attribution Noncommercial (CC BY-NC) also prohibits commercial use without separate permission.
For example, enable the editor's noncommercial checkbox or pass `--allow-noncommercial` for an eligible project.
Other licenses fail explicitly; samples do not inherit Ribber's MIT license.
See [Freesound licensing guidance](https://freesound.org/help/faq/).

Remote decoding supports WAV, MP3, Ogg Vorbis, and FLAC.
For example, a supported stereo preview becomes a mono floating-point WAV in the licensed cache.
Decoder components use Mozilla Public License 2.0; Ribber's own code remains MIT.
For example, packages include decoder notices and link to [Symphonia's source](https://crates.io/crates/symphonia/0.5.5).
Files permit ten seconds, 8000–384000 Hz, and eight MiB before and after decoding.
For example, a longer recording fails without publishing a cache manifest.
Banks permit 32 MiB; the cache permits 512 MiB and 4096 entries per directory.
Requests use a 30-second work deadline and ten-second network timeouts; cancellation stops attachment immediately.
For example, canceling never attaches an already queued completion to a replacement instrument.
Unavailable services, invalid credentials, unsupported licenses, and missing cached assets produce explicit errors.
For example, repeat preparation with `--allow-network` to repair a missing or corrupt cached sample.
Redirects are unsupported; provide the final public HTTPS address.

Pending samplers expose the requested `.length`, but their `.files` array stays empty.
For example, a pending two-sample bank allows `drums.pick.seq([0,1],1/4)`.
Pending triggers stay silent and do not replay after loading.
For example, keep a sequence running or trigger again after the editor reports successful loading.
Reevaluating the constructor loads cached files offline and exposes their paths in `.files`.
For example, rerun `var drums=Freesound("kick")` after preparation.
Use local WAV paths instead of the upstream browser server, browser console, and cross-origin access instructions.
For example, replace `Sampler("http://127.0.0.1:8080/kick.wav")` with `Sampler("kick.wav")`.
The pinned Freesound tutorial still exceeds eight sounds in its raw-query section.
For example, adapt its ten-sample request to `count:2` and use valid pick indices.

### Effect chains and stereo buses

Effects are simple native implementations, not upstream equivalents.
Instruments, buses, and effects can send to multiple destinations.
The first explicit connection replaces the default direct output.
Connecting the same destination again updates its gain.
Effect chains can connect to any live bus, effect, or `Out`, regardless of creation order.
Ribber rejects feedback routing cycles.
For example, `pad.connect(echo, .25).connect(verb, .125)` sends to two buses.
Use `pad.fx.add(Distortion({pregain: 2, postgain: .5}))` to insert an effect before its output routes.

Variadic `.fx.add` returns the owning instrument, kit, or bus.
It checks the complete insertion before changing routes.
For example, `Synth().fx.add(Delay(), Reverb()).note(0)` inserts both effects in order.

`Bus2` mixes stereo inputs and supports sequenced, modulated, and faded gain and pan.
Bus pan ranges from `-1` (left) to `1` (right), matching Ribber's existing convention.
Center pan multiplies each channel by `1 / sqrt(2)`.
Panning attenuates stereo channels instead of moving sound between them.
For example, `Bus2({gain: .5, pan: -1})` outputs only its left channel at half gain.
Select upstream's `0` to `1` convention through [compatibility settings](#compatibility-settings) before creating a bus.

```javascript
var group = Bus2({gain: .5}).fx.add(Filter({cutoff: 1200}));
var drums = Drums().disconnect().connect(group);
var bass = Monosynth().disconnect().connect(group);
drums.tidal("kd sd");
bass.note.seq([0, 7], 1/4);
group.gain.fade(0, .5, 2);
```

Effect constructor `input` routes a live instrument, kit, bus, or effect into the new effect.
For example, `var s = Synth(); Reverb({input: s}); s.note(0)` uses manual effect routing.
`Bus2` also accepts an `inputs` array.
For example, `Bus2({inputs: [Synth(), Drums()]})` groups two sources.
Input routing uses the source's final effect when it already has a chain.

Bus presets create native effect chains:

- `spaceverb` adds reverb. For example, `Bus2("spaceverb").fx.verb.feedback = .8`.
- `echoverb.1/3` and `echoverb.1/6` add delay and reverb. For example, `Bus2("echoverb.1/3")`.
- Delay presets use `1/3`, `1/5`, `1/6`, `1/8`, or `1/9`. For example, `Bus2("delay.1/8")`.
- Delay presets `delay.1/3.fb` and `delay.1/6.fb` use stronger feedback. For example, `Bus2("delay.1/3.fb").delay`.

Delay presets expose `time`, `feedback`, and `fx.delay`.
For example, `Bus2("delay.1/3").feedback.seq([.2, .4], 1/2)` sequences delay feedback.
Reverb presets expose `fx.verb` and `fx.reverb`.
Their native reverb approximates upstream presets; it does not implement upstream `roomSize` or `dry` controls.
The native `echoverb.1/6` preset constructs both intended effects despite the pinned upstream preset's missing alias.

`.disconnect()` removes all output sends, including the final output of an effect chain.
For example, `bass.disconnect().connect(group)` moves the instrument's output into a group.
Disposing an inserted effect reconnects its preceding sources to surviving output routes.
For example, `bass.fx[0].dispose()` removes the first effect without discarding later effects.
Disposing a bus retires its unshared effects and removes incoming sends.
Sources without remaining sends fall back to `Out`.
For example, `group.dispose()` releases the group while preserving independently shared effects.

Shared effects survive while other owners or connected sources still use them.
Independent collections cannot reroute shared chains.
Build a chain before sharing it:

```javascript
var first = Delay(), second = Reverb();
var a = Synth(), b = Synth();
a.fx.add(first, second);
b.fx.add(first, second);
a.dispose();
b.note(0);
```

`synth.stop()` stops its sequences and pending notes, but preserves the instrument, routes, and finishing voices.
For example, `synth.stop(); synth.note(7)` reuses the same instrument.
`effect.stop()` stops its property sequences, but preserves its bus and remaining sound.
Use `.dispose()` to retire a synth or effect and reclaim its slot.
For example, replace an old destructive `synth.stop()` call with `synth.dispose()`.
Disposed handles reject further use.
`Gibber.clear()` clears sound, effects, displayed geometry, and `onframe`.
It retires synth/effect handles, but does not reset JavaScript variables or tempo.

### Sequence identities and lifecycle

Use `.seq(values, timings, sequenceId, startDelay)` for note methods, chords, triggers, properties, and `Theory.degree`.
For example, `synth.note.seq(0, 1/4, 0); synth.note.seq(7, 1/8, 1)` creates concurrent sequences.
Each target supports identifiers from `0` to `7`; omitted identifiers default to `0`.
Matching target/identifier pairs replace only their previous sequence.
Different methods and properties keep separate identities.
For example, `synth.chord.seq([[0,2,4]], 1, 0)` does not replace `synth.note[0]`.
Configure enough synth voices for simultaneous notes.

Numeric start delays use whole-note fractions and capture seconds at registration tempo.
For example, `synth.note.seq(0, 1/4, 0, 1/8)` waits 250 milliseconds at 120 beats per minute.
Use `ms(125)` or `samples(6000)` for explicitly fixed delays.
Tempo changes preserve captured delays; subsequent intervals follow musical time.
`Clock.quantize` selects the next grid boundary after a delay expires.
For example, `Clock.quantize=1/4` aligns eligible starts to quarter-note boundaries.
Transport pause freezes sequence progress and remaining delays.
Audio starts within one sample; graphics update at frame resolution, approximately 30 frames per second.
Graphics estimate missed delay boundaries using the current tempo.

Handles appear at entries such as `synth.note[0]`, `synth.gain[1]`, and `Theory.degree[0]`.
For example, `synth.note[0].stop(); synth.note[0].start(ms(125))` resumes after another delay.
Restarting preserves pattern indices; starting an already-running sequence does nothing.
Use `.clear()` to remove an individual sequence; cleared or replaced handles reject further use.
For example, `synth.gain[0].clear()` preserves `synth.gain[1]`.
`synth.note.seq.stop()` stops all identifiers on that method.
Scalar assignments leave sequences registered; their next events can override the assigned value.
Simultaneous events follow registration order; replacement preserves the original place.
Audio applies property and harmony events before note events.

Ribber allows 64 audio sequences and 64 graphics sequences.
Stopped sequences retain capacity until cleared or disposed.
For example, `synth.note[0].clear()` reclaims one entry.
Delays cannot exceed 120 seconds; unsupported later arguments fail explicitly.
`shape.stop()` stops its subtree's geometry and attached texture sequences without affecting audio.
Shared textures stop for every consumer.
For example, `fractal.stop()` also stops `fractal.texture.scale.seq([2,20,50,100],1/4)`.
`Graphics.clear()` removes displayed geometry and graphics sequences, but preserves audio and `onframe`.
For example, `Graphics.clear(); synth.note(0)` keeps the instrument available.
Global clear and session reset cancel all sequence entries.

### Generated patterns and per-note controls

Sequence values accept native `gen` signals, `sine` patterns, and bounded callable generators.
For example, `synth.note.seq(gen(cycle(1)*7), 1/16)` samples an oscillator at each scheduled note.
Arrays can mix generated entries, static values, and rests.
For example, `synth.note.seq([gen(2),()=>4,_,0], 1/16)` combines all three.
Generated arrays share 32 graph nodes and support at most eight generated entries.
For example, eight constant generators fit alongside additional static notes.
Generated notes round to the nearest scale degree, with half-way values rounding toward positive infinity.
For example, `gen(-.5)` produces note `0`.
Signals advance while individual sequences stop; transport pause freezes them.
For example, `synth.note[0].stop().start()` resumes the signal's current phase.

Callable generators need no arguments and one pure return expression.
Supported expressions use numbers, captured properties, native signal operations, or chord arrays.
For example, `function melody(){return 2+cycle(1)*4}` can feed `synth.note.seq(melody, 1/8)`.
Define callable generators before assigning them to sequences.
Ordinary calls retain their original JavaScript behavior.
For example, `f=()=>3; f()` still returns `3`.
Ribber builds the signal when registering the sequence; it never invokes the function from audio rendering.
State changes, loops, and arbitrary function calls remain unsupported.
Only the random helpers below support generated timings.
For example, `synth.note.seq(()=>++counter, 1/4)` fails explicitly.

Generated chord arrays share one bounded signal graph.
For example, `Synth({voices:3}).chord.seq(()=>[cycle(1)*2,2,4], 1/4)` generates three simultaneous notes.
Arrays such as `[[gen(cycle(1)*2),2,4]]` also work for a single generated chord.
Chords support eight notes and 32 graph nodes, including output markers.
For example, eight constant outputs fit; eight complex oscillator expressions can exceed the node limit.

Omitted or `null` synth-property timings sample values immediately before each played note.
For example, `synth.decay.seq([1/8,1/4], null)` alternates envelope times on note events.
Rests do not advance these property sequences.
Effects and graphics retain their native quarter-note default; note and chord methods retain their existing defaults.
Explicit timings still schedule property updates independently.
For example, `synth.gain.seq([.1,.2], 1/4)` runs on quarter-note boundaries.

Use `loudnessV`, `cutoffV`, and `QV` for controls captured by each allocated voice.
For example, `synth.cutoffV.seq(gen(.5+cycle(6)*.45))` chooses a filter setting for every new note.
Already-playing voices retain their previous settings.
`loudnessV` multiplies voice envelope and timbre strength from `0` to `16`.
For example, `synth.loudnessV.seq([.25,1.25])` alternates quieter and stronger notes.
`cutoffV` and `QV` use normalized values from `0` to `1`.
Native polyphonic filters keep separate state for each voice and avoid filtering the combined signal again.
For example, `synth.QV=.5` sets resonance for future voices without changing older voices.
Envelope durations, sustain level, ADSR selection, and shape also stay captured for each note.

Timed harmony and property events run before note events.
Each simultaneous note then samples note-triggered properties in sequence registration order.
For example, two concurrent notes consume successive entries from `synth.loudnessV.seq([.2,.8])`.
Each chord note also samples these properties separately.
For example, a three-note chord consumes three entries from a note-triggered loudness pattern.

Use `_` or `null` as rests in note, chord, trigger, and property sequences.
For example, `synth.note.seq([_,0,null,2], 1/8)` plays two notes, including the valid zero degree.
Callable generators can also return `_` or `null`.
For example, `synth.note.seq([()=>null,()=>0], 1/8)` alternates a rest with note zero.
Zero trigger strength means a rest; zero property values remain ordinary values.
For example, `synth.loudnessV.seq([0,1])` mutes every other note without removing it.
Sample-selection generators follow the same note-triggered rules.
For example, `drums.pick.seq(gen(beats(4)*drums.length), null)` samples the bank index before each trigger.

### Tidal-style patterns

Rust compiles mini-notation once and queries bounded musical cycles.
JavaScript never runs inside audio callbacks.
This implements selected Gibber examples, not full TidalCycles compatibility.

| Feature | Example |
| --- | --- |
| Integer notes, rests, and subdivisions | `synth.note.tidal("0 ~ [2 4]")` |
| Nested alternation | `synth.note.tidal("<<0 1> 2>")` |
| Repetition, including 24 | `drums.tidal("<kd*16 kd*24> sd")` |
| Slowing | `drums.tidal("kd/2")` |
| Embedded Euclidean rhythms | `drums.tidal("[kd, ch(3,8)] [sd, kd(5,9)]")` |
| Rotated Euclidean rhythms | `drums.tidal("ch(3,8,1)")` |
| Random branches | `drums.tidal("[kd*4 | sd*8]")` |
| Event removal probability | `drums.tidal("[kd?0.2]*16")` |
| Fractional trigger strengths | `Hat().trigger.tidal(".5 .25")` |
| Fractional properties | `synth.pan.tidal("0 .5 .99")` |
| Native graphics properties | `sphere.texture.scale.tidal("1 2 [4 10]*2 50")` |

The optional second argument sets cycle length in whole notes.
For example, `synth.note.tidal("0 2",1/2)` repeats every half note.
Fast alternation follows queried musical time, rather than repeating the current alternative.
For example, `<7 9>*2` plays 7 and then 9 within each cycle.
Commas combine drum branches, including root-level electronic drum patterns.
For example, `EDrums().tidal("[kd*4 | kd*8], ch*4")` combines independent branches.
Scalar property patterns do not support simultaneous values.

`?` removes half the events by default; `?0.2` removes twenty percent.
Write probability numbers directly after the operator.
For example, `0? 2` keeps 2 independent from the preceding probability.
Random choices use captured native seeds.
All tracks of one drum pattern share decisions.
For example, `Drums().tidal("[kd | sd]*8")` chooses exactly one instrument per step.
Probability uses musical onsets, so slowing and acceleration do not reroll duplicated events.
For example, `0/2?0.5*2` applies one removal decision to each resulting onset.
These seeds do not reproduce upstream JavaScript random streams.

Property values use their existing limits.
For example, `synth.cutoff.tidal(".45 .95 .325 1.5")` explicitly rejects 1.5.
Properties measured in whole notes convert values using the current native tempo.
For example, `synth.decay.tidal(".05 .1")` follows tempo changes.
Zero trigger strength means silence; zero property values remain ordinary values.

Sequences retain existing stop, start, clear, and replacement behavior.
For example, `synth.pan[0].stop().start().clear()` controls its property pattern.
Note patterns retain `synth.note.tidal[0]`; trigger patterns use `hat.trigger[0]`.
Transport pause preserves pattern phase, and tempo changes preserve musical positions.
For example, `Clock.bpm=240` speeds up an already running pattern.

#### Native query bounds

Each query covers one logical cycle and emits at most 64 events.
Native cursors query the next onset without speculative look-ahead.
Fractional positions stay rational until native scheduling converts durations to its musical clock.
Rational positions store an integer numerator and denominator.
For example, `0(3,8)` starts at zero, three eighths, and three quarters.
Queries retain onsets; existing voices and scalar values continue across later windows.
For example, `0/2` does not create a second onset during its second cycle.
The audio engine delivers each due onset on the first matching sample.
Graphics processes at most 64 overdue cursor steps per frame and resumes remaining work on later frames.
For example, delayed graphics frames remain bounded instead of expanding every missed cycle.

Sources allow 2048 bytes, 64 compiled nodes, and 16 nesting levels.
Counts range from 1 through 64; deterministic periods cannot exceed 16 cycles.
Cycle lengths range from 1/64 through 16 whole notes.
Each subdivision must remain at least 1/1024 whole notes.
The combined onset grid follows the same spacing limit across every possible branch.
For example, `kd(1,64,1), kd(1,63,1)` rejects an excessively fine shared grid.
This conservative check can reject individually safe branches with incompatible subdivisions.
Rational resolution cannot exceed 65536 subdivisions per logical cycle.
Queries allow at most 4096 node and slot visits, including silent Euclidean patterns.
Compilation reports excessive events, periods, nesting, resolution, or query work explicitly.
For example, `synth.note.tidal("0*64*64")` fails before audio scheduling.
For example, `synth.note.tidal("0(0,64)/16*64")` exceeds the query work limit despite producing no sound.
Slowed notes retain their stretched gate timing without retriggering at cycle boundaries.
Notes use the existing eighty-percent native gate duration.
For example, `0/2` triggers once every two cycles.

#### JavaScript engine investigation

The default remains the independent MIT-licensed Rust implementation.
No JavaScript pattern engine ships, loads, or downloads automatically.
`Pattern(values)` remains unchanged; the proposed `TidalPattern` binding does not exist.

The pinned Gibber revision is `f4ec1cce11134ca793eb82b2d73d600b5834f4b2`.
Browserify packages JavaScript modules into a single file.
Module 265 contains a self-contained Strudel mini-notation engine, not the older `tidal.pegjs` backend.
No semantic package version could be recovered for that module.
SHA-256 is a cryptographic fingerprint of file contents.
The complete pinned bundle has SHA-256 `60c6c18c4a3599d1b0777d6b9ba7febef15391c1976d1fca888149f0f1b50957`.
That revision and module number identify the tested reference without guessing a package version.

| Reference | Revision | Boa result |
| --- | --- | --- |
| Pinned Gibber module 265 | Gibber revision above | Queries run with CommonJS exports and an explicit `String.prototype.substr` compatibility function |
| `gibber-cc/tidal.pegjs` 0.0.1 | `d7616d423a9c2c4d3a149079aab4fe5e46dd7683` | Verbatim bundle fails parsing; a utility-only regular-expression repair enables queries |
| `hexplus/tidaljs` 1.0.0 | `c56240fab0597341f57b72b756721e3db905d792` | Pattern-only initialization and queries run without browser audio or Node |

The investigation used Boa's 10000-iteration and 128-recursion limits.
CommonJS is a module format that supplies export objects.
For example, TidalJS evaluated `sound("bd [sn sn]").query(0,1)` without initializing audio.
The legacy bundle includes `fraction.js`, `bjork`, seeded randomness, and Node utility code.
Its package entry also references a missing generated parser file.
Bundling only its standalone distribution avoids those imports, but still requires the documented utility repair.

All three queried references agree on subdivisions, fast alternation, and the tested Euclidean onset positions.
For example, `0 [2 4] ~ <7 9>*2` produces onsets at `0,1/4,3/8,3/4,7/8` each cycle.
Rust matches those positions and verifies their native sample delivery.
All three references also match the unchanged tutorial's `0 [1 2]*2 <4 3>*2 5` pattern.
For example, its second and third notes start at one quarter and five sixteenths.
The legacy engine reports a shortened whole span for `0/2`.
Pinned Gibber, TidalJS, and Rust retain its two-cycle span.
Rust also verifies shared stochastic drum choices, probability boundaries, and nested repetition.
Random output streams differ between implementations; they do not promise identical random traces.

A future queried-event adapter would normalize values and rational whole/part arcs before publishing native commands.
It would reject more than 64 events per cycle and restrict query windows to one cycle.
For example, an event at `3/8` becomes a native onset at three eighths of the configured cycle.
No browser audio layer or JavaScript callback would participate in final scheduling.
This proposal does not introduce an arbitrary library-loading interface.

Both investigated JavaScript packages declare MIT, but declarations alone do not establish every generated bundle's provenance.
The Strudel project declares AGPL-3.0; the pinned vendored module lacks a recoverable independent license record.
Therefore, Ribber does not redistribute these reference sources or adopt their transitive dependencies.
The selected implementation uses Ribber's existing MIT license and introduces no third-party engine notices.
Research copies remained outside the repository.
The ignored `tests/tidal_reference.rs` harness requires explicitly supplied local sources and probe expressions.
For example, set `RIBBER_TIDAL_REFERENCE` and `RIBBER_TIDAL_PROBE` before running that ignored test.
Run `cargo test --test tidal_reference -- --ignored --nocapture` to evaluate an explicitly supplied local reference.
`RIBBER_TIDAL_FIX_LEGACY=1` explicitly enables the investigation-only compatibility repairs.

### Random values and patterns

Lowercase helpers sample once in the JavaScript worker.
For example, `synth.note.seq(rndi(0,7,4),1/8)` repeats the same four sampled notes.
`rndf()` returns a float; `rndi()` returns an integer.
Both default to bounds `0` and `1`, with repeats allowed.
For example, `rndi(0,0,4)` returns `[0,0,0,0]`.
An explicit count always returns an array, including count one.
For example, `rndf(0,1,1)` returns a one-element array.
Counts must be integers from `1` to `64`.
Bounds must remain within `-1000000` and `1000000`; integer helpers require integer endpoints.
For example, `rndi(-7,7,4,false)` produces four distinct integers.
Integer sampling rounds an interpolated value, matching the pinned implementation.
For example, `rndi(0,2)` selects the middle integer twice as often as either endpoint.

Uppercase helpers return callable generators and sample fresh values at native sequence events.
For example, `synth.note.seq(Rndi(0,7),1/8)` chooses a new degree for each note.
`Rndf` allows repeats by default; `Rndi` forbids repeats within each generated array.
Both return scalars when count is omitted or equals one.
For example, `Rndf(.1,.5)()` samples one float immediately.
Larger counts produce chord arrays, limited by the instrument's configured voices.
For example, `Synth[4]('cry').chord.seq(Rndi(0,10,4),2)` produces fresh four-note chords.
Uniqueness applies within each array, not between successive events.
For example, successive calls to `Rndi(0,1)` can return the same integer.
Impossible uniqueness requests fail instead of silently enabling repeats.
For example, `Rndi(0,1,3)` fails because the range contains only two integers.
Very narrow float ranges resolve collisions using unused representable values, avoiding unbounded retries.
For example, `Rndf(1,1,2,false)` fails because only one distinct value exists.

Array `.rnd()` selects an entry afresh without changing the array's order.
Duplicate entries provide weights.
For example, `synth.note.seq([0,0,0,7].rnd(),1/8)` selects zero about three-quarters of the time.
Values and timings use separate random streams.
For example, `synth.note.seq([0,2].rnd(),[1/8,1/16].rnd())` randomizes both independently.
Scalar timing generators must stay within `1/1024` and `16` whole notes.
For example, `synth.note.seq(0,Rndf(1/16,1/8))` generates fresh timing values.
The `.rnd()` method accepts no arguments; live transformations retain its captured random stream.
For example, `[0,1].rnd(2)` fails explicitly.
`Pattern.shuffle()` changes the order once; `.shuffle.seq(1,1)` schedules fresh permutations.
For example, `synth.note.seq(Pattern([0,2,4]).shuffle(),1/8)` repeats that fixed order.

Set `Gibber.seed` to an unsigned 32-bit integer to reproduce worker sampling and newly registered sequences.
For example, `Gibber.seed=42; synth.note.seq(Rndi(0,7),1/8)` captures a reproducible stream.
The seed getter returns the last configured seed, not the advancing random state.
For example, `Gibber.seed=42; rndf(); console.log(Gibber.seed)` prints `42`.
Worker state persists across evaluations; existing sequences retain their captured streams after seed changes.
For example, changing `Gibber.seed` does not replace an already-running melody.
Stopping preserves sequence random state; restarting continues it.
For example, `synth.note[0].stop().start()` does not restart the random stream.
Clearing removes sequences without resetting the worker seed.
For example, call `Gibber.clear(); Gibber.seed=42` before reproducing a complete setup.
Signal noise uses its existing independent state.
For example, `Gibber.seed=42` does not reseed `gen(noise())`.

Random generators also support properties, graphics, and shared signal parameters.
For example, `Box().render().size.seq(Rndf(.5,1),1/8)` changes size at each event.
Generated ranges must satisfy each target's native bounds.
For example, `synth.gain.seq(Rndf(0,2))` fails because gain cannot exceed one.
Musical duration properties validate ranges across every supported tempo.
For example, `synth.decay.seq(Rndf(.01,.02),1/8)` follows whole-note duration rules.
Upstream pan conversion preserves integer choices.
For example, upstream `synth.pan.seq(Rndi(0,1))` selects only the two stereo endpoints.
Each pattern supports eight random generators; scalar sequences reject multi-value outputs.
For example, `synth.note.seq(Rndi(0,7,4),1/8)` fails; use `chord.seq` instead.
Native events use fixed storage and never invoke JavaScript during rendering.
For example, a four-note generator consumes its captured native stream when its chord triggers.

### Live patterns

Sequences augment their original arrays and Euclidean rhythms without replacing them.
Their `.values` and `.timings` handles expose those same objects.

```javascript
var synth = Synth();
var notes = [0, 1, 4, 5];
var rhythm = Euclid(3, 8);
synth.note.seq(notes, rhythm);
console.log(notes === synth.note[0].values);
console.log(rhythm === synth.note[0].timings);
notes.transpose.seq(1, 1);
notes.reset.seq(1, 8);
```

Both identity checks print `true`.
Methods return the original pattern, so calls can chain.
For example, `notes.reverse().rotate(1)` reverses the order, then moves the last entry to the front.

| Method | Behavior | Example |
| --- | --- | --- |
| `range(start,end)` | Inclusive indices; reversed endpoints also work | `notes.range(0,2)` |
| `rotate(amount)` | Positive values move right; negative values move left | `rhythm.rotate(-1)` |
| `transpose(amount)` | Adds to numeric values and numeric chord components | `notes.transpose(7)` |
| `scale(amount)` | Multiplies numeric values and numeric chord components | `notes.scale(2)` |
| `invert()` | Reflects scalar numbers around the first scalar number | `notes.invert()` |
| `reverse()` | Reverses entries and their Euclidean gates | `rhythm.reverse()` |
| `set(values)` | Replaces entries and restores the full range | `notes.set([0,7])` |
| `store(slot)` | Stores a snapshot; omitted slots use the next free slot | `notes.store(1)` |
| `switch(slot)` | Restores a snapshot and clamps the retained range | `notes.switch(1)` |
| `reset()` | Restores the original snapshot and clamps the retained range | `notes.reset()` |
| `shuffle()` | Changes the order once using a captured seed | `notes.shuffle()` |

Slot zero holds the original; slots one through seven hold other snapshots.
For example, `notes.store(); notes.reverse(); notes.switch(1)` restores the stored order.
Missing storage slots produce errors.
For example, `notes.switch(7)` fails unless slot seven exists.
Arithmetic skips generators and explicit time objects; inversion also skips chord arrays.
For example, `Pattern([1,ms(50)]).scale(2)` changes only the numeric entry.

Every transformation supports `.seq(arguments,timings,sequenceId,startDelay)`.
For example, `notes.rotate.seq([1,-1],1,0,ms(125))` alternates rotations after a captured delay.
Replacement sequences accept at most eight replacement arrays.
For example, `notes.set.seq([[0,7],[0,5]],1)` alternates two bass lines.
Transformation handles support independent stop, start, and clear operations.
For example, `notes.rotate[0].stop().start().clear()` affects only that transformation.
Stopping retains phase and random state; clearing reclaims its slot.
For example, `synth.note[0].stop().start()` resumes the same melody.

Native transformations run before consumer events and preserve absolute event phase.
For example, changing four entries to three selects the next entry using the existing event count modulo three.
Timing edits do not reschedule an already-pending event.
For example, `synth.note[0].timings.set([1/8])` changes the duration selected at the next event.
Shared sources update all bound consumers without changing unrelated sources.
For example, two synths sequencing `notes` both receive `notes.reverse()`.
Clear every consumer to release the pattern identifier and its native transformations.
For example, clearing the last sequence allows the same array to bind again with a fresh identifier.

Manual methods also update worker snapshots; native schedules do not send progress back to JavaScript.
For example, `notes.transpose.seq(1,1); console.log(notes)` prints the worker snapshot, not accumulated native transpositions.
Native storage can therefore differ from worker snapshots after scheduled edits.
For example, `.store.seq(1,1)` captures current native data; `.switch.seq(1,1)` restores that native snapshot.
Manual edits must satisfy worker and native bounds.
For example, repeated transposition fails when a note leaves the supported degree range.
Signal parameter patterns retain registered parameter bounds.
For example, re-register `signal.p0.seq([.25,1],1/4)` before using values beyond its previous range.
Native limit errors stop audio and report a diagnostic.
For example, use `Gibber.clear()` before rebuilding after a failed native transformation.

Each pattern supports 64 entries; chords support the consumer's configured voice count, up to eight.
For example, `Synth[4]().chord.seq([[0,2,4,7]],1/4)` supports four-note replacements.
The worker reserves 256 shared pattern identifiers.
Each output supports 64 transformation schedules, separate from its existing consumer sequence limits.
For example, clear an unused `notes.rotate[0]` handle before adding another schedule at capacity.
Native storage and scratch buffers initialize outside audio callbacks.
For example, maximum-capacity transformations retain the 128 KiB callback stack limit.
Existing generators can move, but new generator identities require a fresh pattern and sequence.
For example, use a new array when replacing `Rndi(0,7)` with `Rndi(8,14)`.
Direct index assignments do not update native data.
For example, use `notes.set([2,4,7])` instead of assigning `notes[0]=2`.

### Musical time and conversions

Time rules follow the [pinned clock](https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/bundle.js#L5647-L5707)
and [signal helpers](https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/bundle.js#L6989-L7000).
One beat means one quarter note in conversion helpers.
Numeric envelope and delay times instead use whole-note fractions.
For example, `btos(1)` and `time(1/4)` describe the same quarter note.
Sample counts use the actual audio device rate.
Offline checks and WAV rendering use 48000 samples per second.

These examples use 120 BPM and a 48000 Hz sample rate.

| Helper | Result | Example |
| --- | --- | --- |
| `Clock.btos`, `btos` | Quarter notes to samples | `btos(2)` returns `48000` |
| `Clock.stob`, `stob` | Samples to whole-note fractions, matching upstream | `stob(48000)` returns `0.5` |
| `Clock.mstos`, `mstos` | Milliseconds to samples | `mstos(500)` returns `24000` |
| `Clock.btoms`, `btoms` | Quarter notes to milliseconds | `btoms(2)` returns `1000` |
| `Clock.toSamples`, `time` | Whole-note fractions or annotated time to samples | `time(1/4)` returns `24000` |
| `Clock.ms`, `ms` | Explicit milliseconds | `time(ms(500))` returns `24000` |
| `Clock.samples`, `samples` | Explicit sample counts | `time(samples(24000))` returns `24000` |

`stob` is not the direct inverse of `btos`; its output uses whole notes.
Ribber corrects upstream's faulty `btoms` formula; milliseconds do not depend on the sample rate.
`Clock.time` remains transport seconds; use `Clock.toSamples` instead of upstream's callable `Clock.time`.

`gen(...)` supports captured numeric values, properties, and `+`, `-`, `*`, `/` arithmetic.
It also supports `cycle(frequency)`, `phasor(frequency)`, `beats(period)`, and numeric `btof(period)` calls.
Signals run in Rust, without JavaScript in the audio callback.
`cycle` produces a sine wave between `-1` and `1`.
`phasor` starts at zero and wraps within `[-1, 1)`.
For example, `gen(phasor(btof(4)))` produces the upstream bipolar ramp over four quarter notes.
`beats` starts at zero and wraps within `[0, 1)`.
For example, `gen((1 - beats(4)) * 16)` produces the upstream descending arpeggio ramp.
Note sequences sample shared signals when each note triggers.
`btof(4)` returns `0.5` Hz at 120 BPM; it does not produce a ramp.

`beats` and `btof` capture the tempo when created, matching the pinned implementation.
Existing signals retain their phase and speed when the tempo changes.
For example, `beats(4)` created at 120 BPM keeps its two-second cycle after switching to 240 BPM.
A newly created `beats(4)` then uses a one-second cycle.
Captured variables also retain their assignment-time values.
Signals allow 32 nodes and 16 nesting levels.
Unsupported operations, unsafe division, and out-of-range signals produce errors.

| Time setting | Units | Example |
| --- | --- | --- |
| Synth/Monosynth `attack`, `decay`, `release` | Whole-note fractions, or explicit `ms`/`samples` | `Synth({decay:1/4})` decays over 0.5 seconds |
| Synth time-valued `gen`/LFO controls | Quarter-note values at assignment tempo, matching upstream's transform | `s.decay=gen(1)` means 0.5 seconds |
| Native drum and sampler envelopes | Seconds; approximate upstream sound | `Hat({decay:.125})` uses a 0.125-second native decay |
| Native `hold` | Seconds | `Synth({sustain:.5,hold:1}).note(0)` holds a note for one second |
| `sustainLevel` | Level from `0` to `1` | `Synth({sustainLevel:.5})` uses a half-strength sustain level |
| Pitched `sustainTime` | Whole-note fractions, or explicit `ms`/`samples` | `Synth({useADSR:true,sustainTime:1/8})` sustains for 0.25 seconds |
| `sustain` | Native level alias unless ADSR is enabled; upstream duration alias | `Synth({useADSR:true,sustain:1/8})` sustains for 0.25 seconds |
| Native `glide` | Milliseconds, unlike upstream's sample-count control | `s.glide=100` selects 100 ms smoothing |
| Delay `time` | Whole-note fractions, or explicit `ms`/`samples` | `Delay({time:1/8})` delays sound by 0.25 seconds |
| Property `.fade(from,to,duration)` | Whole-note fractions, or explicit `ms`/`samples` | `s.gain.fade(0,.2,4)` takes eight seconds |

Native preset defaults retain their existing second-based envelope values.
For example, `Synth('acidBass2')` keeps its native 0.15-second default decay.
Linear and exponential envelopes remain native approximations of upstream behavior.
Time-valued signals use the native sample rate instead of upstream's hard-coded 44100-sample conversion.
Upstream hats and snares use exponential decays; kicks use a filter control instead of a duration.
Ribber does not reproduce those drum envelopes exactly.
For example, `Kick({decay:.125})` uses a native duration, not upstream's filter-decay setting.

Assigned envelope times, delay times, and fade lengths capture the current tempo.
For example, `s.decay=1/4` keeps its half-second duration after changing from 120 to 240 BPM.
Numeric time-property sequences convert each value using the tempo at that event.
For example, `s.decay.seq([1/8],1/4)` changes from 0.25 to 0.125 seconds after doubling the tempo.
Explicit `ms` and `samples` entries keep their fixed durations.
Delay buffers allow two seconds; time patterns must fit this limit at every supported tempo.
Envelope and fade durations allow at most 120 seconds.

`null` fade endpoints use the last JavaScript property value.
For example, `s.gain.fade(0,null,4)` fades toward the configured gain.
Getters do not continuously sample native automation.
Fades begin when native commands commit, even when the instrument has no active notes.
They stop competing property sequences; existing handles can restart those sequences.
For example, `s.gain.fade(0,.2,4); s.gain[0].start()` restarts a previously registered gain sequence.
Delayed fades remain unsupported and produce an error.
For example, use `s.gain.fade(0,.2,4)`, not `s.gain.fade(0,.2,4,2)`.

Pause freezes transport seconds, musical position, voices, delay buffers, signal phase, fades, and frame callbacks.
Resume continues without resetting phase.
For example, `Clock.pause(); Clock.resume()` preserves an existing ramp.
Reset clears signals and restores tempo 120 with both clock positions at zero.
Newly assigned signals start at phase zero.
Generated `sine` note patterns also use elapsed seconds, not whole-note position.
For example, `s.note.seq(sine(btof(4),7,0),1/4)` reaches degree seven on its second event.
For example, click **Reset**, then rerun `s=Synth();s.gain=gen(beats(4))`.
`Gibber.clear()` clears signals without rewinding transport.
Frame callbacks use transport seconds, unlike upstream's browser timestamp.
For example, `onframe=t=>shape.rotate(t*30)` pauses with the transport.

### Bounded custom synth definitions

`Make` creates native sources from definitions with `name`, `type: 'Ugen'`, `properties`, and `constructor`.
The `Ugen` type represents a sound generator with one output.
An audio graph connects operations that produce or change sound.
Each source produces one channel before native stereo routing.
Ribber reads the constructor's syntax; it never invokes the constructor.
Only constant local bindings, one final return, and these `Gibberish.genish` operations work:

| Operation | Meaning | Example |
| --- | --- | --- |
| `in(name)` | Read a named numeric property | `g.in('frequency')` |
| `cycle(value)` | Generate a sine wave | `g.cycle(220)` |
| `add(a,b)` | Add two graph values | `g.add(g.in('frequency'),10)` |
| `mul(a,b)` | Multiply two graph values | `g.mul(g.cycle(220),.15)` |

Use a zero-argument function or an arrow function with a block body.
Numeric constants and local graph references also work.
For example, `const wave=g.cycle(220); return g.mul(wave,.15);` scales a sine wave.
Properties appear only when the returned graph contains their corresponding `in` nodes.
Repeated input names share one control.
For example, `g.add(g.in('level'),g.in('level'))` reads the same `level` property twice.
Constructors keep their definition snapshot; each instance receives independent controls and oscillator state.
For example, `Tone({frequency:330})` overrides one instance without changing later instances.

```js
Tone = Make({
  name: 'Tone',
  type: 'Ugen',
  properties: {frequency:220, modFrequency:4, modDepth:10, gain:.15},
  constructor: function() {
    const g = Gibberish.genish
    const frequency = g.add(
      g.in('frequency'),
      g.mul(g.cycle(g.in('modFrequency')),g.in('modDepth'))
    )
    return g.mul(g.cycle(frequency),g.in('gain'))
  }
})
s = Tone().connect()
s.frequency.seq([110,220,330],1/8)
s.gain.fade(0,.2,8)
s.modDepth = 40
```

Sources remain silent until connected.
Use existing effects and buses; for example, `s.connect(Delay({time:1/8}))`.
Named properties support assignments, numbered numeric sequences, fades, and native signal assignments.
For example, `s.modDepth=gen(10+cycle(1)*5)` drives an input without worker callbacks.
Sequence lifecycle controls remain available; for example, `s.frequency[0].stop().start()`.
They use native musical timing, including transport pause and captured fade durations.

Shared signals also connect additively to named inputs.
For example, `vibrato=gen(cycle(1)*10); vibrato.connect(s.frequency)` adds vibrato to the base frequency.
Later-created signals reach the input in the same audio sample.
Connected values stay within the input bounds validated when registering controls and connections.
Later source changes can clip at those bounds; reconnect to register a wider source range.
For example, use `vibrato.disconnect(s.frequency); vibrato.connect(s.frequency)` after widening the modulation.
Disconnecting preserves the base input; for example, `vibrato.disconnect(s.frequency)` restores the frequency control.
`s.stop()` stops input sequences and disconnects that source without silencing shared effects.
`s.connect()` restores its output connection.
`s.dispose()` retires controls and reclaims its native instrument and graph slots.
Cleared or disposed handles reject further use.

Definitions allow eight properties, 32 graph nodes, and 16 nesting levels.
Each constructor allows 8192 source bytes, 32 constant bindings, 32 statements, and 128 visited expressions.
Expanded references count toward the graph limit.
For example, repeatedly doubling a graph eventually reports an error instead of creating unbounded audio work.
Audio cycles accept frequencies within `[-20000,20000]` Hz.
Graph output must remain within `[-1,1]`; for example, scale two added oscillators by `.5`.
Properties require finite numeric defaults within `[-1000000,1000000]`.
Names use letters, digits, and underscores; method names and private names cannot become inputs.
Custom sources share the sixteen-instrument, sixty-four-graph, and sixty-four-sequence session limits.
Audio rendering uses fixed storage and never runs JavaScript or allocates graph memory.

Arbitrary calls, captures, loops, branches, assignments, destructuring, and asynchronous constructors remain unsupported.
Other genish operations remain unsupported; for example, `g.noise()` reports an error.
Genish graph operations work only inside `Make` constructors.
For example, `Gibberish.genish.cycle(220)` outside a constructor reports that restriction.
These sources do not provide arbitrary note callbacks, polyphony, or custom JavaScript audio processing.

### Bounded native callbacks

A callback is a function scheduled for later execution.
Ribber compiles callback syntax into fixed native instructions.
It never invokes these function bodies through JavaScript during audio rendering.
The isolated script worker compiles them before submitting audio commands.
For example, `tr(() => { k.trigger(.5); return 1/4 }, 'drums', {k})` schedules native drum events.
See [the callback example](examples/callbacks.js) for a complete session.

#### Execution and state

- `run(callback, captures)` executes once when its native audio command applies.
  For example, `run(() => { global.offset = 0 })` initializes shared numeric state.
- `tr(callback, name, captures)` repeats using the returned whole-note interval.
  For example, `tr(() => { k.trigger(.5); return 1/4 }, 'drums', {k})` repeats every quarter note.
- Reusing a name replaces that callback, including its state and clock.
  For example, redefining `'drums'` replaces the preceding recursion instead of layering another one.
- Callback handles provide `stop()`, `start()`, and `clear()`.
  For example, `drums.stop(); drums.start(); drums.clear()` pauses, resumes, then releases the callback slot.
- `fn(callback, captures)` creates a native value callback.
  For example, `s.note.seq(fn(phase => phase++ % 4, {phase:0}), 1/8)` preserves a private numeric counter.
- `Seq({values, timings}).start()` schedules an `fn` independently of an instrument.
  For example, `Seq({values:fn(() => {global.offset++}), timings:2}).start()` changes shared state every two whole notes.

Captures support numbers, numeric arrays, nested numeric objects, and native instrument handles.
Graphics and signal handles do not qualify as instrument captures.
For example, `fn(() => 1, {shape:Sphere()})` reports an invalid capture.
They preserve dictionary order for corresponding function parameters.
Capture names also work directly inside function bodies.
For example, `fn((phase, notes) => notes[phase++ % notes.length], {phase:0, notes:[0,3,7]})` cycles captured notes.
Objects support scalar field updates.
For example, `fn(state => state.i++, {state:{i:0}})` updates private serialized state.
Double-underscore object fields remain reserved for native descriptors.
For example, captured state should use `phase`, not `__phase`.
Captured arrays support indexed reads, not element assignments.
Native changes do not mutate the original JavaScript objects.
Multiple consumers of one `fn` share its native state.
For example, two sequences using the same counter advance it twice when both fire.

Instrument captures store native identifiers and lifecycle versions.
Replacing or disposing a captured instrument cancels the callback on its next attempted invocation.
For example, `k.dispose()` invalidates callbacks capturing `k`, even when another instrument reuses that slot.
Rest parameters support dictionaries containing only instruments.
For example, `tr((...kit) => {kit[0].trigger(.5); return 1/4}, 'kit', {k,h})` captures two instrument identifiers.

Shared `global` properties support only numeric scalar state initialized through native callbacks.
For example, `run(() => {global.offset=2})` changes every filter reading that native property.
Global arrays remain unsupported.
For example, `run(() => {global.notes=[0,2]})` fails; pass `{notes:[0,2]}` explicitly to `fn` instead.
Worker code cannot read native globals through the JavaScript `global` object.
For example, use `run(() => console.log(global.offset))` to request a native numeric log.

`global.main(callback)` executes ordinary JavaScript only in the isolated script worker.
It does not access the editor thread, browser objects, or native callback state.
For example, `global.main(() => console.log('worker'))` produces an ordinary worker console message.
Calling it from `run`, `fn`, `tr`, or a filter remains unsupported.
For example, `run(() => global.main(() => alert('hello')))` reports an unsupported callback call.

#### Pattern filters

Scalar audio value patterns provide `addFilter(callback)` and `clearFilters()`.
Attach the audio sequence before adding a filter.
For example, `s.note.seq(notes=[0,1,2,3],1/4); notes.addFilter(args => {args[0]*=2; return args})` doubles outputs.
Filters cannot change instruments or call arbitrary functions.
Timing patterns, chord patterns, graphics patterns, and `fn` handles do not accept filters.
For example, add a filter to `s.note[0].values`, not `s.note[0].timings`.

Each filter receives `[value, increment, annotationPhase]`.
Filters run in insertion order and share the updated tuple.
Value selection uses the integer part of the consumer's phase.
The increment advances that phase after the event.
For example, setting `args[1]=.25` repeats each source value four times.
Increments from `-64` through `64` support backward motion and frozen phases.
For example, setting `args[1]=0` holds the current source entry.

The third element records annotation metadata without changing playback position.
It starts as the selected source index.
For example, setting `args[2]=2` changes metadata while the sequence keeps its own playback phase.
Native snapshots expose the latest tuple; Ribber does not yet highlight source entries from this metadata.
The optional second parameter provides read-only numeric pattern values.
For example, `notes.addFilter((args,p) => {args[0]=p.values[0]; return args})` selects the first current value.
Filters see original pattern units before native scaling.
For example, upstream pan filters see `[0,1]` values before conversion to native `[-1,1]`.
Outputs outside the target's bounds become rests instead of changing invalid controls.
For example, a native note filter producing `1000` suppresses that note.
Clear filters before releasing their sequence to reclaim their callback slots.
For example, `notes.clearFilters(); s.note[0].clear()` releases both kinds of resources.

Ordinary external captures remain inaccessible.
For example, `phase=0; notes.addFilter(args => {args[0]=phase++; return args})` reports an inaccessible capture.
The pinned `patternfilters.js` failure at lines 112-125 remains a negative compatibility case.

#### Math and note arguments

Callbacks support arithmetic, comparisons, short-circuit logic, scalar updates, `if`, and `return`.
For example, `return time % 1 > .75 ? 1/16 : 1/8` chooses the next recursion interval.
`time` uses native transport seconds; `position` uses whole notes.
For example, `Math.sin(time)` varies a callback value over elapsed transport seconds.
Scalar helpers include `abs`, `floor`, `ceil`, `round`, `min`, `max`, and `random`.
Their supported `Math` equivalents include `Math.sin`, `Math.cos`, `Math.random`, and `Math.PI`.
For example, `floor(random()*4)` selects a numeric index.
Native random state starts from seed zero and advances only after successful invocations.
For example, identical reset sessions produce the same native random choices.

`sin(period,gain,bias)` and `cos(period,gain,bias)` sample the whole-note clock.
`sinn` and `cosn` normalize their oscillator output before applying gain and bias.
Defaults are period one, gain one, and bias zero.
For example, `cosn(2,.5,.25)` produces values between `.25` and `.75`.
Zero periods cancel the callback with a numeric error.
For example, `sin(0)` does not silently produce an invalid number.

Native callbacks support `note`, `notef`, `notec`, `chord`, `trigger`, and `pick`.
Captured instrument assignments support `gain`, `pan`, sampler `rate`, and sampler `start`.
For example, `k.pan=.2; k.trigger(.5)` changes a captured drum's pan before triggering it.
Native callback pan uses `[-1,1]`, regardless of the worker's compatibility mode.
For example, `k.pan=0` centers the native instrument.
Native callback note degrees range from `-128` through `128`.
Direct methods retain their compatibility-mode bounds.
For example, a native callback can emit degree `32` without changing worker compatibility.
Callback chords require literal arrays containing at most eight pitches.
For example, `s.chord([-2,0],.3,1/8)` emits two pitches together.

Direct and callback note methods accept pitch, loudness, and duration.
Loudness ranges from zero through sixteen.
Explicit duration uses whole notes, not an upstream sound-bank duration multiplier.
For example, `s.note(0,.5,1/8)` uses half loudness and an eighth-note gate.
Direct calls specifying only loudness use a quarter-note gate.
Original one-argument calls preserve their existing envelope behavior.
For example, `s.note(0)` still uses the instrument's existing envelope.

#### Timing, budgets, and failures

A whole note lasts `240 / bpm` seconds.
First recurring calls honor native quantization.
Later calls add intervals to their previous deadlines, preventing accumulated scheduling drift.
For example, at 120 beats per minute, returning `1/4` schedules calls every half second.
Native scheduling fires on the first due audio sample, within one sample of the musical deadline.
For example, the half-second callback fires at sample 4000 when output uses 8000 samples per second.
Tempo changes affect later musical deadlines.
An omitted recursion return defaults to one whole note.
Intervals and `Seq` timings must remain within `[1/1024,16]`.
For example, returning zero cancels that recursion instead of spinning.

Each render pass allows 32 invocations, 128 instructions per invocation, and 64 instrument events.
Command-time `run` calls share the preceding pass's remaining allowance.
Combined command application and rendering allow at most 64 invocations and 128 events per sample.
For example, 33 simultaneous consumers of one `fn` cancel that callback at its invocation budget.
Programs allow sixteen callback slots, 32 stack values, and 64 private numeric state values.
Filters allow four callbacks per pattern and share the same sixteen-slot bank.
For example, five `addFilter` calls on one pattern fail during compilation.
Source limits include 16,384 bytes, 256 expressions, 32 statements per block, and sixteen nesting levels.
For example, deeply nested callback statements fail before native scheduling.
Capture objects allow four nesting levels.
Capture traversal limits objects to 256 total fields before serialization.
For example, a capture containing 257 fields fails before command submission.
Numeric values must remain finite and within `[-1000000,1000000]`.
For example, dividing by zero cancels a callback with a numeric error.

Failed invocations roll back numeric state, random state, logs, and queued instrument actions.
They cancel only the offending callback.
For example, returning an invalid interval after triggering a drum discards that invocation's drum event.
Redefine failed callbacks before restarting them.
For example, `drums.start()` reports cancellation after a runtime failure; `drums.clear()` still releases its slot.
Other native instruments and callbacks keep running.
The editor receives bounded numeric logs and errors through atomic snapshots.
Snapshots coalesce messages to the latest log and error instead of blocking audio.
For example, rapid `console.log(time)` calls produce the latest numeric sample when the editor refreshes.
Offline rendering reports callback errors without stopping unrelated native sound.

Transport pause freezes recurring callbacks and their musical clock.
For example, `Clock.pause(); Clock.resume()` pauses then resumes pending native schedules.
Reset clears callback programs, shared state, filters, and pending work.
Worker failure triggers the editor's existing session reset and invalidates queued batches.
For example, a failing `global.main` call resets the session without leaving old native recursions running.
Library users managing workers and engines separately must reset their engine after worker failure.

These are bounded native alternatives, not an arbitrary JavaScript audio worklet.
Loops, asynchronous functions, browser `this`, browser document access, and unsupported calls remain excluded.
For example, `run(() => console.log(this))` remains an explicit unsupported upstream case.
Scheduling does not wait for JavaScript, allocate storage, reclaim heap owners, or perform console output inside audio rendering.
Fixed instruction limits bound work; they do not guarantee every device can sustain every maximum-capacity combination.

### Shared signals and additive modulation

`gen` creates one bounded native graph.
Audio evaluates each graph once per sample, before sequencers and property controls.
Shared consumers use the same value, even when they start at different times.
For example, `a=gen(.5+cycle(1)*.25);s.gain=a;b.size=a` shares one oscillator.

`accum(increment, reset)` adds the increment for each audio sample and wraps within `[0,1)`.
For example, `gen(accum(.00001))` creates a slow ramp.
`phasor(frequency, reset, {min,max})` uses hertz and configurable bounds.
For example, `gen(phasor(1,0,{min:0,max:1}))` creates a unipolar one-second ramp.
Reset values at least one hold these ramps at their minimum.
`noise()` produces deterministic unipolar random values.
For example, `gen(noise()*6)` produces bounded random note degrees.
`sah(value, trigger, threshold)` captures only when the trigger crosses above the threshold.
For example, `gen(sah(noise()*10,noise(),.99))` holds random degrees between crossings.
Arithmetic also supports `abs`, `floor`, `round`, `min`, `max`, and `gt`.
For example, `gen(max(0,cycle(1)))` removes negative oscillator values.

Captured numbers become mutable parameters in expression order.
Oscillator reset inputs also occupy parameter slots.
For example, `a=gen(7+accum(.00001)*7)` exposes bias `p0`, increment `p1`, reset `p2`, and amplitude `p3`.
Parameters support numeric assignments, sequences, and fades without resetting graph phase.
For example, `a.p0=0;a.p1=.00005;a.p3=14` changes the same running graph.
Historical parameter ranges remain validated because stopped sequence handles can restart.
Every consumer limits future updates; invalid changes report errors before native command submission.
For example, `s.gain=gen(.5)` cannot later accept a parameter value of `2`.
Native note degrees remain within `[-28,28]`.
The final `arp.js` amplitude sequence reaches `32`; use upstream compatibility before creating its instrument.

Waveform-first LFOs support sine, saw, square, triangle, and noise.
For example, `a=lfo('sine',4,40,0)` creates vibrato with zero bias.
Aliases `frequency`, `gain`, and `bias` expose its mutable parameters.
For example, `a.frequency.seq([2,4,8],1)` changes speed without restarting phase.
The optional fifth argument rounds output values.
For example, `lfo('sine',2,4,4,true)` produces integer values.
Numeric-first LFOs retain their existing behavior.
Native noise LFOs hold deterministic random values at their frequency, unlike upstream's per-sample noise.
For example, `lfo('noise',2,.25,.5)` changes its held value twice per second.

Connections add modulation after the base sequence or property control.
For example, `a.connect(s.frequency)` adds vibrato to each voice's note-derived frequency.
Audio connections support synth frequency, synth gain and pan, and effect gain and pan.
Graphics connections support existing geometry properties.
For example, `gen(.25).connect(b.size)` adds to the box's sequenced size.
Combined values saturate at native property bounds.
Upstream pan connections scale deltas by two without adding a bias.
`a.disconnect(parameter)` removes one connection; `a.disconnect()` removes all connections.

Graphics uses the latest complete audio snapshot when graph versions match.
For example, sharing `a` between `s.gain` and `b.size` preserves phase across both outputs.
Without audio, graphics samples graphs at frame times using the transport clock and configured sample rate.
Frame-only noise and sample-and-hold can differ because graphics skips intervening audio samples.
Pause freezes graph phase; clear retires graph handles and rejects stale snapshots.
For example, `Gibber.clear();a.p0=1` reports a cleared signal.

### Fades and effect controls

Fades use whole-note durations and capture the tempo when created.
They finish at the exact duration boundary and remain constant afterward.
Pause preserves their position; Reset discards them.
Null endpoints use the last assigned value or a previous fade's destination.
In upstream compatibility mode, `.fade()` defaults to `0`, `1`, and four measures.
Native mode retains its null endpoints and one-measure default.

```javascript
var bass = Monosynth("bass.stab").note.seq([0, 7], 1/4);
bass.gain.fade(0, null, 8);
```

Gain changes final output strength without changing synthesis.
Loudness also changes modulation and envelope-driven filtering.
For example, compare `bass.gain.fade(0,1,4)` with `bass.loudness.fade(0,1,4)` in separate sessions.

BitCrusher holds independent stereo samples and reduces their amplitude precision.
`sampleRate` ranges from `0` to `1`, as a fraction of the device sample rate.
Zero holds the last captured sample; one captures every frame.
`bitDepth` ranges from `1/16` to `1`.
The pinned multiplier is `(bitDepth * 16)^2`, not a literal bit count.
For example, `.5` quantizes values in steps of `1/64`.
Native sample holding fixes the pinned implementation's missing history updates and shared right-channel history.
It does not reproduce those defects.

```javascript
var crusher = BitCrusher({sampleRate: .5, bitDepth: .5});
Synth("bleep").fx.add(crusher).note.seq([0, 2, 4], 1/4);
crusher.sampleRate.seq([.25, .35, .5], 1/2);
crusher.bitDepth.seq([.25, .5], 1);
```

All listed controls support assignments, sequences, generated signals, and fades.
Effect gain, pan, and blend retain their existing behavior.

| Effect | Additional controls | Native behavior |
| --- | --- | --- |
| Delay | `time`, `feedback`, `wetdry` | `wetdry` shares the `mix` property and its sequences |
| Distortion | `drive`, `pregain`, `postgain` | Hyperbolic-tangent shaping, not upstream's asymmetric distortion |
| Reverb / Freeverb | `roomSize`, `damping`, `dry`, `wet1`, `wet2` | Fixed delay taps, damped feedback, and independent stereo weights |
| BitCrusher | `sampleRate`, `bitDepth` | Normalized sampling and quantization controls |

```javascript
var delay = Delay({time: 1/8, wetdry: .5});
delay.wetdry.fade(null, .25, 2);
var distortion = Distortion("earshred");
distortion.pregain.seq([10, 30], 1/2);
distortion.postgain = .1;
```

Reverb maps room size to feedback using `roomSize * .98`.
Damping smooths the wet signal before feeding it back.
Assigning feedback replaces room-size control; assigning room size replaces feedback control.
Explicit dry and wet weights override the corresponding blend weights.
`wet1` weights the same channel; `wet2` weights the opposite channel.
Assigning or sequencing `mix` restores its ordinary complementary dry/wet blend.
During construction, choose either `roomSize` or `feedback`.
For delay construction, choose either `wetdry` or `mix`.

```javascript
var reverb = Reverb({roomSize: .985, damping: .5, dry: 1, wet1: .5, wet2: .1});
Synth("bleep").connect(reverb).note(0);
reverb.roomSize.seq([.5, .9], 2);
reverb.dry.fade(null, .5, 4);
```

The native reverb does not reproduce Freeverb's eight comb filters and four all-pass filters.
Distortion shape controls remain unsupported.
All processing uses fixed storage and keeps the existing eight-effect and 128 KiB callback limits.
Run the upstream effects tutorial in separate sections instead of accumulating every example's effects.

### Upstream acid bass example

[`examples/acid-dorian.js`](examples/acid-dorian.js) preserves the user-supplied example from [Gibber](https://github.com/gibber-cc/gibber).
Open it from **Examples > Acid bass and drums**, then click **Run**.
Click **Stop** before rerunning the whole example to free its instruments and effects.
You can also validate it without opening a window:

```sh
cargo run --release -- check examples/acid-dorian.js
```

The script uses native approximations, not Gibber's original sound generators.
`acidBass2` uses a saw oscillator, saturation, and a resonant low-pass filter.
`rhodes` uses frequency modulation, decaying harmonics, and a short built-in delay.
Its delay appears at `pad.fx[0]`.
For example, `Synth[4]('rhodes', {decay: 8})` creates four voices with a long decay.

`Delay('1/6')` converts a whole-note fraction to seconds using the tempo when you create it.
At 120 BPM, this example delays sound by one third of a second.
Later tempo changes do not retime an existing delay.
`Reverb('space')` selects a long native reverb.
Distortion supports `pregain` up to 100 and `postgain` up to 10.
For example, `Distortion({pregain: 100, postgain: .1})` heavily distorts sound while reducing its output.

Synth `cutoff` and `Q` use normalized values from `0` to `1`.
Cutoff maps logarithmically from 20 to 20000 Hz.
`Q` controls resonance.
Glide uses milliseconds; numeric synth decay uses whole-note fractions.
For example, `bass.glide.seq([1, 100], 1/4)` alternates short and long pitch slides.

`beats(16)` produces a ramp over sixteen quarter notes, not a frequency.
For example, `hat.decay = gen(.02 + cycle(beats(16) * 4) * .0125)` varies the hat's decay.
See [musical time](#musical-time-and-conversions) for phase, units, and tempo-change behavior.

`Drums()` combines kick, snare, closed hat, and open hat instruments.
`EDrums()` adds clap and cowbell.
Both kits synthesize sounds natively; they do not load upstream samples.
For example, `var drums = EDrums()` creates six independent native instruments.
Each kit consumes four or six of the sixteen instrument slots.
For example, two electronic kits leave four slots for other instruments.
The following aliases expose stable, read-only instrument handles.

| Index | Code | Member | Kits |
| --- | --- | --- | --- |
| 0 | `kd` | `kick` | Both |
| 1 | `sd`, `sn` | `snare` | Both |
| 2 | `ch`, `hh` | `closedHat`, `hat` | Both |
| 3 | `oh` | `openHat` | Both |
| 4 | `cp` | `clap` | Electronic |
| 5 | `cb` | `cowbell` | Electronic |

For example, `drums.kick.decay = .1` changes only the kick's native decay.
Use `play(nameOrIndex)` for individual hits.
For example, `drums.play("cp")` plays the clap; `drums.play(0)` plays the kick.
Default play strengths are `1` for kick/snare, `.2` for hats, and `.5` for clap/cowbell.
Individual `.trigger(value)` calls retain the instrument's compatibility limits.
For example, `drums.clap.trigger(.75)` overrides the default play strength.
Standalone constructors also provide the new native sounds.
For example, `Clave({gain:.1}).trigger.seq(.5, Euclid(3,8))` plays a clave rhythm.
`Hat("short")`, `Hat("closed")`, and `Hat("open")` select bounded native envelope presets.
For example, `Hat("open").trigger(1)` produces a longer hat tail.

Brackets subdivide time; commas combine parallel patterns.
For example, `drums.tidal("kd [oh, cp]")` plays open hat and clap together on the second step.
The kit's `.fx` collection applies shared effects to its instruments.
For example, `drums.fx.add(Reverb("space"))` adds a shared reverb.
Fractional trigger/property Tidal and the documented bounded operators run on the native clock.
For example, `hat.trigger.tidal(".5 .25")` alternates native trigger strengths.

#### Hexadecimal rhythms

`Hex(mask, stepDuration=1/16, rotation=0)` expands hexadecimal bits from left to right.
Each set bit triggers a hit; each zero advances time without consuming a note value.
For example, `Kick().trigger.seq(1, Hex(0x8001))` plays the first and last slots of sixteen.
Numeric masks require nonnegative safe integers and pad to at least sixteen bits.
String masks contain one to sixteen hexadecimal digits, with four slots per digit.
For example, `Hex("8")` has four slots, while `Hex(8)` has sixteen.
Step duration uses whole notes, not total pattern duration.
For example, `Hex("8", 1/8)` repeats every half note.
Masks reuse native timing-pattern transformations and snapshots.
For example, `var h=Hex("8"); Kick().trigger.seq(1,h); h.rotate.seq(1,1)` rotates the rhythm each whole note.
`set` accepts another timing pattern, a numeric mask, or a hexadecimal string.
For example, `h.set("4")` replaces the four-slot mask while preserving the consumer's event phase.
Arithmetic transformations retain native timing-pattern semantics and bounds.
For example, `h.scale(2)` doubles step durations.

#### Steps

`Steps(scores, target)` creates independent native sequences for a kit or pitched instrument.
Each string initially spans one whole note, regardless of its length.
For example, `var steps=Steps({kd:"xxxx", cp:"x..x.x.."}, drums)` combines quarter and eighth-note grids.
Different lengths produce independent repeating rhythms.
For example, `Steps({kd:"x.x...", oh:".x.x."}, drums)` combines six-step and five-step grids.
String scores compile to numeric strengths and rests.
`x` means strength `1`; `X` means an accent at `1.5`.
Hexadecimal digits `1` through `f` mean strengths from `1/15` through `1`.
Periods and zero digits produce rests.
For example, `Steps({kd:"xX..", ch:"..69"}, drums)` combines accents and softer hats.
Step strengths and their live transformations stay bounded from `0` to `16`.
For example, `steps.kd.scale(.5)` halves its hit strengths.
Numeric keys select fixed scale degrees on pitched instruments.
For example, `Steps({0:"xX", 2:"xxx"}, PolySynth())` combines two accented note patterns.
Numeric timing arrays, Euclid patterns, and Hex masks also work.
For example, `Steps({kd:Hex("8"), cp:[1/4,1/8]}, drums)` uses explicit timing patterns.
Track members expose stable live patterns; `seqs` exposes their sequence handles.
For example, `steps.kd.rotate(1)` moves only the kick pattern.
Whole-group transformations affect each distinct pattern once, including shared patterns.
For example, `steps.reverse()` reverses every track.
Transformations can run on the native clock without worker callbacks.
For example, `steps.kd.rotate.seq(1,1); steps.reverse.seq(1,2)` schedules individual and group changes.
Group schedules consume one transformation slot per distinct pattern.
For example, a two-track reverse schedule normally consumes two of the sixty-four transformation slots.
Stop/start preserves event phase and restart handles.
For example, `steps.stop(); steps.start()` pauses and resumes its consumers.
Parent instrument stop also stops its Step sequences.
For example, `synth.stop()` stops Steps targeting that synth without disposing it.
Clear releases Step sequences and their unused pattern schedules, not the target instrument.
For example, `steps.clear()` leaves the drum kit available for new patterns.
Steps share the sixty-four audio sequence slots and the sixty-four-command evaluation limit.
For example, `steps.seqs.kd.clear()` clears one track when a larger group would exceed the command limit.
Run the upstream Steps tutorial's sections independently; its repeated setup exceeds one command batch.

`Theory.degree` accepts Roman numerals from `i` through `vii`, including uppercase forms and octave prefixes.
Lowercase selects minor; uppercase selects major.
Each `-` lowers the root by an octave; each `+` raises it.
Up to two octave prefixes are supported.
Offsets follow the selected base mode, not a fixed minor-key table.
For example, `Theory.degree.seq(['i', '-iv', '-V'], [8, 4, 4])` sequences root offsets and modes.
Native sequencing does not update JavaScript property getters on each audio sample.

### Scales, tuning, and pitch entry

`Theory.mode` supports major/ionian, minor/aeolian, dorian, phrygian, lydian, mixolydian, locrian, pentatonic, chromatic, and `null`.
It also supports the pinned upstream `melodicminor` intervals.
For example, `Theory.mode = "lydian"` raises the fourth degree of the major scale.
`Theory.root` retains note-name and integer MIDI-root semantics.
For example, `Theory.root = "A4"` anchors degree zero at 440 hertz.
Negative degrees wrap through lower octaves.
For example, degree `-7` in a seven-note mode sits one octave below degree zero.

Tunings change the frequency ratios between steps.
They do not change the native root automatically.
`Theory.mode = null` removes mode mapping and addresses tuning steps directly.
For example, Slendro degree `5` sits one octave above degree zero because this tuning has five steps.
Chromatic mode also addresses tuning steps directly.
For example, `Theory.mode = "chromatic"` exposes all twelve steps of `ji_12`.

```javascript
Theory.root = "A4";
Theory.tuning = "slendro";
Theory.mode = null;
Synth("square.perc").notec.seq([0, .5, 1, 5], 1/8);
```

All supported tunings load from fixed native tables without network access.
The four added tables preserve ratios from the pinned upstream tuning files.
Hertz measures cycles per second.

| Tuning | Native steps per octave | Example with mode `null` |
| --- | --- | --- |
| `et` | 12 equal-tempered steps | Root A4, degree `12`: 880 hertz |
| `ji_12` | 12 just-intonation steps | Root A4, degree `4`: 550 hertz |
| `pyth_12` | 12 Pythagorean steps | Root A4, degree `4`: 556.875 hertz |
| `bach2` | 12 Bach temperament steps | Root C4, degree `4`: approximately 327.771638 hertz |
| `slendro` | 5 observed Javanese steps | Root C4, degree `1`: approximately 298.452952 hertz |

Unknown tuning names report errors instead of substituting another tuning.
For example, `Theory.tuning = "missing"` fails.
Use `null` mode for non-twelve-step tunings unless you intentionally want western mode mapping.
For example, `Theory.tuning = "slendro"; Theory.mode = null` exposes the five-step scale.
Native equal temperament retains the existing precise formula, rather than upstream's rounded default table.

| Pitch method | Behavior | Example |
| --- | --- | --- |
| `note` | Integer scale degrees; generated notes round at trigger time | `Synth().note.seq([0,2,4],1/4)` |
| `notec` | Fractional degrees interpolate adjacent frequencies linearly in hertz | `Synth().notec.seq([0,.25,.5,.75,1],1/8)` |
| `notef` | Direct frequencies from 20 through 10000 hertz | `Synth().notef.seq([100,200,300,400],1/4)` |

`notec` uses the same captured degree limits as `note`.
For example, native `notec(-.5)` interpolates between degrees `-1` and `0`.
Both new methods support direct calls, static patterns, pure generators, rests, delays, and independent sequence identifiers.
For example, `bass.notef.seq([100,gen(200),_],1/8,1)` creates frequency sequence `1`.
Their handles remain separate from `note` handles.
For example, `bass.notef[1].stop()` leaves `bass.note[1]` running.
Instrument-wide stop and disposal include all three note methods.
For example, `bass.stop()` stops both degree and frequency sequences.
Native drums reject the new pitch methods because they use fixed oscillators.
For example, `Kick().notef(100)` fails rather than ignoring frequency.

`notef` bypasses root, mode, tuning, Roman transposition, instrument octave, and the mutable frequency override.
For example, `Synth({frequency:880,octave:3}).notef(220)` still targets 220 hertz.
Glide and envelope controls still apply.
`note` and `notec` retain the existing constructor-frequency and mutable-frequency precedence.
For example, `Synth({frequency:220}).notec(.5)` retains the explicit 220-hertz override.
Oscillators limit their rendered frequency below the sample rate's halfway point.
For example, a requested 10000-hertz note cannot render unchanged at an 8000-hertz sample rate.
Theory changes affect subsequent notes, not pitches already captured by active voices.
For example, changing `Theory.tuning` does not retune a sustained note.

Roman degrees select a root from the base mode set through `Theory.mode`.
Chord modes do not change that base mode.
For example, `Theory.mode = "major"; Theory.degree = "III"` selects E from a C root.
With minor mode, the same degree selects E-flat.
For example, `Theory.degree.seq(["I","iii","VI"],1)` retains the selected key throughout the progression.
Changing `Theory.mode` changes the reference for subsequent scheduled degrees.
For example, switching major to minor changes a later `VI` offset from nine semitones to eight.
Direct degree assignments apply immediately without creating a repeating sequence.
For example, `Theory.degree = "IV"` selects the new root before a following `Theory.mode = null`.

| Roman suffix | Selected chord mode | Example |
| --- | --- | --- |
| None, lowercase | Minor | `"iv"` |
| None, uppercase | Major | `"IV"` |
| `7`, lowercase | Dorian | `"iv7"` |
| `7`, uppercase | Mixolydian | `"IV7"` |
| `o`, lowercase | Locrian | `"ivo"` |
| `M7`, lowercase | Pinned upstream `melodicminor` | `"ivM7"` |

The pinned `melodicminor` mode uses `[0,2,3,5,7,8,11]`, not the conventional ascending melodic-minor scale.
For example, its sixth degree remains eight semitones above its root.
Prefixes `-`, `--`, `+`, and `++` shift one or two octaves in every tuning.
For example, `Theory.degree = "+I"` doubles the tonic frequency even with five-step Slendro.
Malformed numerals and unsupported suffixes report errors.
For example, `"IIIo"` fails because the diminished suffix supports lowercase numerals.

Pinned tuning references:
- [ji_12.js](https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/resources/tune.json/ji_12.js), blob `46597e911558c35de0deb00f6cdb7a15f23bbdf6`.
- [pyth_12.js](https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/resources/tune.json/pyth_12.js), blob `cb017196c7c875f2f90cd54c5ca065d7c587d64d`.
- [bach2.js](https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/resources/tune.json/bach2.js), blob `120f7f07559de97349bc531940fa66b41fee89a4`.
- [slendro.js](https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/resources/tune.json/slendro.js), blob `9a19dfee7940da81c58eceb950c892e4191ce9a1`.

## Audio analysis and audiovisual mapping

Rust measures native instrument and effect output without running JavaScript in the audio callback.
Root mean square (RMS) measures average signal energy over a sample window.
Source meters report RMS values from zero through one.
Ribber's RMS smoothing differs from Gibber's amplitude follower.

Assign an audio source directly, then change its mapping controls:

```javascript
kick = Kick().trigger.seq(1, 1/4)
sphere = Sphere().render()
sphere.radius = kick
sphere.radius.multiplier = 4
sphere.radius.offset = 1
```

Alternatively, `sphere.radius.map(kick, 4, 1)` sets all three values together.
Native mappings require no `onframe` callback.
They support geometry, texture, camera, fog, blur, and inversion properties.
For example, `sphere.texture.time.map(kick, 20, 0)` maps an attached texture.
Each property clips mapped values to its existing bounds.
For example, a mapped sphere radius cannot exceed four.
Mapping coefficients must be finite numbers from -10000 through 10000.

`.out(multiplier, offset, windowSize)` returns a number from the latest published analysis.
Its default multiplier is one.
Its default offset is zero.
The initial source window contains 1024 samples.
Omitting the window keeps that source's current setting.
The numeric result uses `abs(RMS * multiplier) + offset`.

```javascript
onframe = () => {
  sphere.radius = kick.out(2, 1, 512)
}
```

`kick.__out` exposes the unscaled meter and activates analysis when first read.
For example, `console.log(kick.__out)` reads the latest available measurement.
`.follow(multiplier, offset, windowSize)` returns a reusable callback.
For example, `meter = kick.follow(2, 1); console.log(meter())` reads scaled output.
`.out(2, 1, 512, true)` also returns a callback.
Callbacks preserve signed multipliers.
For example, `kick.follow(-1, 1)()` reverses the meter's direction.

FFT means fast Fourier transform, a method for measuring frequency content.
`FFT.start()` measures the final stereo mix.
The default window contains 512 samples.
The default bands cover frequencies below 150 Hz, 150–1400 Hz, and remaining frequencies.

```javascript
FFT.start()
FFT.windowSize *= 2
onframe = () => {
  sphere.radius = 1 + FFT.low * 2
}
```

`FFT.low`, `FFT.mid`, and `FFT.high` return normalized RMS band energy.
A Hann window softens sample-block edges before frequency analysis.
The zero-frequency bin does not contribute to the bands.
Custom upper boundaries expose `FFT[0]` through `FFT[7]`.
The named getters alias the first three custom bands.

```javascript
FFT.start([100, 500, 2000, 22050])
onframe = () => {
  sphere.radius = 1 + FFT[1] * 2
}
```

Band boundaries must increase and cannot exceed half the current sample rate.
For example, 24000 Hz is the maximum boundary at 48000 samples per second.
`FFT.stop()` clears the bands.
For example, call `FFT.stop()` before switching to instrument-only mappings.

### Analysis timing and sampling

All windows must be powers of two from 64 through 8192 samples.
For example, `kick.out(1, 0, 64)` sharpens transient responses.
Changing a source window resets its history for every mapping using that source.
FFT window or band changes also reset pending analysis.
For example, `FFT.windowSize = 128` starts a fresh, shorter measurement.

Source histories start with silence.
Their energy changes immediately as samples arrive.
Old energy disappears after one window.
For example, 1024 samples span 21.33 milliseconds at 48000 Hz.
FFT needs a complete window and at most another quarter-window of processing.
For example, 512 samples require at most 13.34 milliseconds at 48000 Hz.
Publication adds an audio-buffer interval and a graphics-frame interval.
Worker callbacks read the latest available snapshot.
For example, a cached `.out()` number stays unchanged; a `.follow()` callback reads each new snapshot.

Each audio sample performs at most 128 FFT processing steps.
Double buffers protect captured audio during processing.
Audio rendering allocates no analysis storage and reclaims none.
Tests exercise all 24 source taps and eight FFT bands on a 128 KiB audio-thread stack.

Instrument taps measure output after voice processing, gain, and pan.
They run before routing gains and attached effect chains.
Effect taps measure summed inputs after that effect's processing, gain, and pan.
They also run before outgoing routing gains.
For example, `kick.connect(verb, .5); sphere.radius.map(verb, 4, 1)` measures the effect's processed output.
FFT measures master output after gain and limiting, before optional direct-current filtering.
Direct-current filtering removes a signal's constant offset.
For example, `Out.gain = 0` leaves source meters active while subsequent FFT windows become silent.

### Mapping lifecycle

Sequence stopping keeps existing sound and effect tails measurable.
Transport pause freezes analysis histories and values.
`shape.stop()` freezes mappings in that subtree, including attached textures.
For example, `sphere.stop()` holds its current mapped radius.
Constant assignments and sequences replace a property's mapping.
For example, `sphere.radius = 1.25` detaches its audio source.
`Graphics.clear()` removes native mappings.
`Gibber.clear()` also clears meters and stops FFT.
For example, `Gibber.clear(); FFT.start()` starts fresh master analysis.

Source versions prevent disposed instruments from driving old mappings after slot reuse.
For example, disposing a mapped kick reduces its native mapping to the clipped offset.
Source getters and callbacks reject disposed instruments.
Graphics property getters retain assignment-time snapshots, like other native controls.
For example, `Number(sphere.radius)` does not inspect a running native mapping.
Use `kick.__out` or FFT getters for current analysis.

The complete unchanged `mapping.js` now validates.
Native tests verify thirteen unchanged selections across mappings, textures, FFT, and numeric outputs.
Native Hydra and p5 alternatives work; remote Freesound samples require the optional licensed workflow.

## Native console and object inspection

The native console shows creation, sequence, routing, and explicit log messages.
For example, `synth = Synth().note.seq(0, 1/4)` produces creation and sequence notifications.
Executions producing at least two messages form collapsed groups.
- Click a group's disclosure arrow to reveal its messages.
- Set `Console.detail = 5` to group executions producing at least five messages.
- Call `Console.clear()` or `console.clear()` to remove console history.
- Press `Ctrl+\` or `Cmd+\` to clear only the console.

Clearing leaves the editor, audio, graphics, and grouping threshold unchanged.
For example, `Console.clear()` keeps a running synth playing.
`Console.detail` accepts integers from 1 through 64.
For example, `Console.detail = 1` groups even single-message executions.
A session reset restores the default threshold of two.

Instruments and effects expose `.inspect()` in the native console.
For example, `synth.inspect()` shows supported numeric properties and other supported members.
Inspection tables distinguish JavaScript assignment-time snapshots from native processed controls.
For example, `synth.gain.seq([0.2, 0.8], 1/8)` changes native gain without updating its JavaScript getter.
Run `synth.inspect()` afterward to compare both values.
The native column captures the next processed frame and arrives after its audio buffer finishes.
Each result includes its native capture time.
Run `.inspect()` again to refresh; previous results remain historical.

Native samples show shared controls, not individual voice pitches or envelope levels.
For example, a note sequence displays frequency as `per-voice pitch` without a shared frequency control.
Native instrument settings also show waveform, octave, voice counts, filter settings, and envelope settings.
Native pan ranges from -1 through 1.
Upstream JavaScript pan ranges from 0 through 1.
For example, create `synth = Synth()` after `Gibber.compatibility = 'upstream'`; its default pan maps to zero.
Paused transport captures held native values without advancing audio or clocks.
For example, `Clock.pause(); synth.inspect()` inspects the paused state.

Inspection never executes JavaScript or samples signal generators inside the audio callback.
Cleared or replaced sources cannot provide another object's pending result.
For example, `synth.inspect(); synth.dispose()` marks that native state unavailable.
Clearing console history prevents delayed results from recreating removed entries.
For example, `synth.inspect(); Console.clear()` leaves no inspection entry.
Audio failure and session resets cancel pending results.

Console history retains at most 64 entries, including group headers and children.
Older groups or messages disappear when this limit is reached.
Messages contain at most 4096 characters.
Each execution supports eight inspections, each with 32 numeric properties and 24 other members.
For example, a ninth `.inspect()` in one execution throws a range error.
Native capture uses fixed storage and allocates no audio-thread memory.
Browser developer tools, worklets, and arbitrary audio-thread callbacks remain unsupported.
The unchanged console tutorial validates with native console behavior tests.

## Graphics and animation

### Bounded native two-dimensional drawing and video

`use('p5')` and `use('hydra')` enable bundled native alternatives.
They do not download or execute the browser libraries.
Unknown names and URLs fail without network access.
For example, `use('https://example.org/library.js')` reports an unsupported extension.
Loading finishes immediately and remains valid until graphics or session clearing.
`use('hydra').then(init => init())` preserves the tutorial's loading syntax.
The ready handle calls `.then` synchronously in the isolated worker; it is not a downloading promise.

#### Drawing

Native p5 supports `background`, `fill`, `rect`, and `translate`.
Colors accept one grayscale value or three red, green, and blue values within `[0,255]`.
For example, `background(0); fill(255,0,0)` selects a black background and red rectangles.
`rect(x,y,width,height)` requires nonnegative sizes.
For example, `rect(100,100,50,50)` draws a fifty-unit square.
`translate(x,y)` accumulates until the next drawing frame.
For example, `translate(20,30); rect(0,0,50,50)` moves that square to `(20,30)`.
Static drawings persist until `background` clears their rectangles.
For example, `background(64)` clears the drawing with a gray background.
Coordinates and sizes must remain within `[-16384,16384]`.

The logical canvas is always 800 units wide and 600 units high.
`width` and `height` expose those fixed dimensions.
Loading p5 requires these names to be free and preserves existing script variables.
For example, `var width=3; use('p5')` reports a name conflict instead of overwriting `width`.
Graphics clearing releases the canvas dimension names.
Coordinates start at the top-left corner and stretch to fill the native preview.
For example, `rect(width/2-50,height/2-50,100,100)` centers a square.

Drawing callbacks compile into the shared bounded native interpreter.
They never execute JavaScript during native rendering.
Use explicit numeric captures for mutable state:

```javascript
use('p5');
P5.draw((x) => {
  background(0);
  fill(255,0,0);
  rect(x += 5,100,50,50);
  if (x > width) x = 0;
}, {x:0});
```

`draw = () => rect(100,100,50,50)` provides a shortcut without captures.
Callbacks support numeric expressions, supported math, local declarations, conditionals, and numeric captured arrays or objects.
See [native callback syntax and limits](#bounded-native-callbacks).
Native drawing reserves two state values for the canvas dimensions.
Ordinary closure variables, captured instruments, shared globals, console calls, loops, and browser APIs remain excluded.
For example, `x=0; draw=()=>rect(x++,100,50,50)` requires rewriting with explicit captures.

Each native graphics update runs the drawing callback once.
Update timing follows editor repaints, not audio samples or the monitor's refresh rate.
Use `time` for rate-independent animation.
For example, `draw=()=>rect(200+Math.sin(time)*100,100,50,50)` follows native elapsed seconds.
Each frame clears rectangles and resets translation, while preserving fill and background colors.
Replacing `P5.draw` replaces its captured state.
`draw=null` stops the callback and keeps its last frame.
Invalid calculations or drawing commands cancel the callback and retain the last valid frame.
Redefine the callback after a runtime failure.
Unrelated native audio keeps running.
For example, a callback drawing a negative rectangle width reports an error without stopping a playing synth.

#### Video synthesis

Hydra-style chains compile into native graphics programs.
They approximate the browser library's appearance rather than reproducing its shaders.

| Operation | Native behavior | Example |
| --- | --- | --- |
| `osc(frequency=60,speed=.1,offset=0)` | Colored horizontal waves | `osc(10,.1,1).out()` |
| `noise(scale=10,speed=.1)` | Animated smooth noise | `noise(8,.1).out()` |
| `.kaleid(segments=4)` | Fold coordinates into repeated wedges | `osc(10).kaleid(4).out()` |
| `.modulate(graph,amount=.1)` | Offset coordinates using another graph | `osc(10).modulate(noise(8)).out()` |
| `.out()` | Replace the single native video output | `osc().out()` |

Call `use('hydra')` before these examples.
Numeric parameters also accept native `gen` signals and bounded numeric callbacks.
For example, `osc(() => 10 + Math.sin(time)*2).out()` updates frequency without calling JavaScript during rendering.
Video parameter callbacks cannot use ordinary closures or share native audio callback globals.
Loading Hydra preserves `gen(noise())` audio behavior.

Use `.follow` for continuous instrument analysis instead of capturing browser instrument objects:

```javascript
use('hydra');
var k=Kick().trigger.seq(.5,1/4);
osc(100,.1,1).kaleid(k.follow(25,2)).out();
```

`FFT.follow(index,multiplier=1,offset=0)` supplies a live native frequency band.
Start frequency analysis before creating band handles.
For example, `FFT.start(); osc(FFT.follow(0,20,2)).modulate(noise(FFT.follow(2,500))).out()` connects two bands.
These handles capture the active analysis configuration's version.
Stale or missing snapshots use the offset, clipped to the target's bounds.
Recreate the graph after changing the analysis configuration.
For example, `FFT.windowSize=1024; osc(FFT.follow(0,20,2)).out()` attaches the new configuration.
Closures reading `k.__out` or `FFT.low` remain unsupported; use follow handles instead.

Parameters clip to their native bounds after signal, callback, or analysis sampling.
Oscillator frequency supports `[-1000,1000]`; speed and color offset support `[-16,16]`.
Noise scale supports `[.01,1000]`, kaleidoscope segments `[1,64]`, and modulation amount `[0,10]`.
For example, a silent frequency band supplying noise scale clips to `.01`.
Invalid numeric callbacks stop the video graph and retain its last valid frame.
Library users can read coalesced runtime errors with `world.take_video_error()`.
Native audio remains independent.

#### Limits and lifecycle

Static drawings support 32 rectangles.
Drawing callbacks support 32 drawing commands and 128 native instructions per update.
For example, a thirty-third static `rect` call fails before command submission.
Video graphs support sixteen stored nodes, 32 expanded node visits, and sixteen numeric parameter callbacks.
Expanded visits count shared branches each time the renderer evaluates them.
These limits also reject malformed links and cycles.
For example, adding sixteen kaleidoscope operations after one oscillator exceeds the stored-node limit.
Existing native callback limits also apply to callback source, stack, state, and nesting.
Graphics quality settings continue to limit preview resolution.
These limits bound work but do not guarantee every device can sustain the largest graph.

One preview displays either drawing, video, or the underlying three-dimensional scene.
A p5 command replaces video playback; `.out()` replaces a drawing callback.
`hush()` clears video without clearing audio and reveals any underlying native scene.
`Graphics.clear()` and `Gibber.clear()` reclaim video programs and invalidate graph handles.
For example, `var h=osc(); Graphics.clear(); use('hydra'); h.out()` reports a cleared handle.
`Graphics.animate=false` freezes native graphics updates.
For example, `Graphics.animate=true` resumes updates without replacing captured drawing state.

Browser canvas access, images, fonts, stroke drawing, camera capture, microphone capture, and external shaders remain excluded.
Multiple outputs, browser feedback buffers, and unsupported Hydra operations fail clearly.
For example, `osc().out(1)` rejects a second output instead of silently ignoring it.
The pinned p5 tutorial still requires explicit captures for `x`.
The pinned Hydra tutorial first exceeds native drum velocity bounds.
Supported unchanged selections have native behavior tests; browser-oriented closure examples remain explicit negative cases.
Open either standalone example from the terminal:

```bash
cargo run -- --file examples/native-p5.js
cargo run -- --file examples/native-hydra.js
```

### Native three-dimensional graphics

```javascript
Gibber.clear();
var shape = Difference(Box(0.7), Sphere(0.85));
shape.material(Material("metal", [0.25, 0.55, 1])).render();
shape.rotation.seq([0, 45, 90, 135], 1/4);
Graphics.camera.pos.z = 6;
Graphics.camera.fov = 55;
Graphics.quality = "med";
```

Supported primitives are `Sphere(radius)`, `Box(x, y, z)` (half-sizes), and `Torus(radius, thickness)`.
Combine them with `Union`, `Difference`, `Intersection`, `SmoothUnion(a, b, smoothing)`, and `Union2(...shapes)`.
Transforms are hierarchical: `.translate(x,y,z)`, uniform `.scale(n)`, and `.rotate(degrees,x,y,z)`.
For example, `Sphere(0.9).translate(1, 0, 0).render()` moves a sphere along the horizontal axis.
`.color(r,g,b)` and `.material(Material(...))` apply to the geometry subtree.
String materials work too: `Sphere().material("yellow").render()`.
Material names include plastic, metal, matte, glow, red, blue, green, white, gold, yellow, black, grey, gray, and purple.
`Sphere().material("normal").render()` displays surface normals as colors.
Native materials approximate Gibber's appearance; they do not reproduce its shadow or ambient occlusion algorithms.

Radius/size, `position.x/y/z`, and Y-axis `rotation` support native property sequencing and LFOs.
Camera control uses `Graphics.camera.pos.x/y/z`, `.lookAt(x,y,z)`, `.fov`, and `Graphics.fog`.
`camera` aliases `Graphics.camera`.
Camera rotation turns the viewing direction around the vertical axis, without moving the camera.
For example, `camera.rotation = Math.PI / 4` turns it by 45 degrees.
Camera rotation uses radians, unlike geometry rotation.
Its range is -1000 through 1000 radians.
`Graphics.quality` accepts `low`, `med`, or `high`, with 48/96/192 marching steps.
Integers 1, 2, and 3 select the same levels.
For example, `Sphere().render(3, false)` selects high quality and disables graphics animation.
The optional second argument must be a boolean.
Unsupported values, including `render(10)` and `render("fractal.ultra")`, fail explicitly.
Preview edges have limits of 384/640/960 physical pixels respectively.
The preview preserves aspect ratio and caches its image between updates.
It renders approximately 30 times per second at most, except when resized or shown/hidden.
Editor input redraws the cached image rather than rerunning the ray marcher.

For example, `onframe = t => shape.rotate(t * 30, 0, 1, 0)` rotates a shape.
The callback runs in the JavaScript worker approximately 30 times per second.
`t` is native transport seconds, not browser wall time.
Native graphics property sequencing uses the same musical clock as audio.
Display and subprocess latency mean graphics are not sample-accurate.
Pause freezes callbacks and musical animation.

### Extended geometry and deformation

Sphere radii range from .05 through four, including the original `Sphere(3)` fractal example.
`Plane(normal,distance)` defines a plane using a normalized direction and signed offset.
The default normal is `Vec3(0,1,0)`; the default distance is one.
For example, `Plane(Vec3(0,1,0),1).render()` places the plane at height -1.
Plane distances range from -20 through 20.
Geometry transforms also move and rotate planes.
`Torus82(radius,thickness)` uses a circular ring with a flattened, square-like cross-section.
Its default radii are .5 and .1.
For example, `Torus82([.8,.2]).material("red").render()` accepts an array containing both radii.

`Twist(child,amount)` twists coordinates around the vertical axis.
Its default amount is one; its range is -8 through eight.
For example, `var twist = Twist(Box(.5,.3,.2)).render(); twist.amount = gen(2+cycle(.5)*2)` animates the twist.
`Repeat(child,distance)` repeats a shape throughout space.
Distance accepts one number or a vector with independent axis spacing.
Spacing must remain between .05 and four.
For example, `var repeat = Repeat(Sphere(.1),Vec3(.5,.6,.7)).render(); repeat.distance.x = .8` changes horizontal spacing.
Repeat and Twist preserve their nesting order and their children's transforms.
For example, `Repeat(Twist(Box(.2,.3,.1),2),1).render()` repeats an already twisted box.
Their distance estimates use conservative steps to reduce missed surfaces.
The renderer also handles cameras inside repeated shapes.

`RoundUnion(a,b,c)` rounds the connection between two shapes.
For example, `RoundUnion(Sphere().translate(-.5),Box().translate(.5),.2).render()` creates a rounded join.
`RoundIntersection(a,b,c)` rounds their shared region.
For example, `RoundIntersection(Sphere(),Box(.8),.1).render()` rounds the intersection.
`StairsUnion2(...shapes,c,count)` creates stepped joins between two through sixteen shapes.
For example, `StairsUnion2(Torus82(),Torus82().translate(.3),.5,15).render()` creates fifteen steps.
Rounding defaults to .2 for rounded operations and ranges from zero through two.
Stairs require an explicit integer count between one and 32.
The `.c` property changes rounding: `var join = RoundUnion(Sphere(),Box()); join.c = .1`.

Operations expose stable child handles.
Binary operations provide `.a` and `.b`; unary operations provide `.a` and `.child`.
For example, `var join = RoundUnion(Sphere(),Box()); join.b.rotate(30,1,0,0)` edits the existing box.
Variadic operations form nested binary operations; they preserve each original shape handle.
Amount, repeat distances, fold, and rounding support direct edits, native signals, and property sequences.
For example, `twist.amount.seq([0,2],1/4)` sequences twist strength.
Graphs retain the existing limits of 32 unique nodes, 64 expanded nodes, and sixteen nested levels.

### Native fractals and quality presets

`Julia(fold)` renders a three-dimensional quaternion Julia distance estimate.
Its default fold is two; fold ranges from zero through sixteen.
For example, `var julia = Julia().render("fractal.low"); julia.fold = gen(5+cycle(.05))` changes its coefficient.
`Mandelbulb(fold)` renders a spherical-power fractal distance estimate.
Its default fold is eight; fold ranges from one through sixteen.
For example, `var bulb = Mandelbulb().render("fractal.med"); bulb.fold = 5` changes its power.
These native fractals approximate Gibber's shapes; they do not reproduce its exact formulas.
Iterations always remain bounded, including when shapes repeat or combine.

Fractal presets reduce marching steps and preview size:
Fractal geometry also applies these safety limits when you select ordinary quality names.

| Preset | Maximum iterations | Marching steps | Maximum preview edge |
| --- | --- | --- | --- |
| `fractal.low` | 6 | 48 | 256 pixels |
| `fractal.med` | 8 | 64 | 384 pixels |
| `fractal.high` | 12 | 96 | 512 pixels |

For example, `Mandelbulb().render("fractal.high",false)` selects a detailed, static preview.
`Graphics.quality = "fractal.low"` selects the same bounded settings.
Selecting ordinary quality removes the fractal preset: `julia.render("high")`.
Native procedural textures work; optional external samples require explicit download approval.
The unchanged graphics introduction and lighting tutorials now validate completely.
The fractal demonstration requests random indices 0–14 from a one-sample bank, which blocks the complete script.

### Procedural textures and shared handles

`.texture(name,options)` attaches a native procedural pattern to geometry.
For example, `Sphere().texture("truchet",{scale:10}).render()` adds curved tiles.
Supported names are `truchet`, `dots`, `checkers`, `zigzag`, `stripes`, `cellular`, and `noise`.
These patterns approximate Gibber's textures; they do not reproduce its exact shaders.
The first five patterns blend two-dimensional projections across local geometry coordinates.
Cellular and noise use bounded three-dimensional sampling.
For example, `Box().texture("cellular",{scale:10,strength:.25}).rotate(45,1,1,1).render()` shows a cellular pattern.
Time moves sampling coordinates rather than generating exact four-dimensional noise.
For example, `Box().texture("noise",{time:1}).render()` shifts the noise pattern.

`Texture(name,options)` creates an inspectable, shared handle.
Attaching a handle to several shapes shares its mutable properties.
Attaching a texture to an operation applies it to all descendants.
For example, `var t = Texture("dots"); Union(Sphere().texture(t),Box().texture(t).translate(1)).render()` shares dots.
Each graphics generation supports 32 handles.
`Graphics.clear()` and `Gibber.clear()` retire existing texture handles.
For example, `Graphics.clear(); t.scale = 10` reports a cleared handle.

| Property | Bounds | Default |
| --- | --- | --- |
| `scale` | .1–128 | 5 |
| `radius`, dots only | .01–1 | .25 |
| `strength` | 0–1 | 1 |
| `time`, seconds | -1000–1000 | 0 |

`shape.texture()` returns the attached handle.
The callable `shape.texture` method also forwards mutable properties.
For example, `var s = Sphere().texture("dots").render(); s.texture.radius = .4` enlarges dots.
Unknown presets, options, and radius properties on other presets fail explicitly.
For example, `Texture("noise",{radius:.4})` reports an unsupported option.
Strength zero preserves the original material colors.
For example, `s.texture.strength = 0` hides dots without removing their handle.

Texture properties accept native sequences, signals, and additive signal connections.
For example, `s.texture.scale.seq([5,10,20,50],1/2)` sequences the shared texture.
For example, `s.texture.time = gen(cycle(.025)*4)` animates sampling coordinates.
Worker getters show assigned values, not native sequence progress.
`Graphics.animate = false` freezes dynamic controls without pausing audio.
Direct edits still apply while animation remains disabled.
For example, `Graphics.animate = false; s.texture.scale = 20` updates a frozen scene.

### Bounded bump mapping

`.bump(textureOrName,amount)` displaces the native distance field and changes surface normals.
The amount defaults to .025 and ranges from -.05 through .05.
For example, `Box().bump(Texture("noise",{scale:4}),.025).material("red").render()` adds shallow bumps.
Maximum local displacement equals half the absolute amount, multiplied by texture strength.
For example, amount .05 and strength one limit displacement to .025 local units.
Bump sampling caps scale at sixteen and reduces marching steps to avoid skipping displaced surfaces.
For example, `Box().bump(Texture("noise",{scale:100}),.05).render()` samples bumps at scale sixteen.
Strength zero bypasses displacement and restores the ordinary rendering budget.
For example, `var bump = Texture("noise"); Box().bump(bump).render(); bump.strength = 0` disables bumps.

| Quality | Maximum marching steps | Maximum preview edge |
| --- | --- | --- |
| Low | 128 | 256 pixels |
| Medium | 192 | 384 pixels |
| High | 256 | 512 pixels |

For example, `Box().bump("truchet").render("low")` selects the smallest bump preview.
Arbitrary shader code and direct instrument-to-texture mapping remain unsupported.
For example, `s.texture.time = Kick()` requires the future audio-analysis mapping implementation.
Render quality ten remains unsupported: `s.render(10)` fails explicitly.
The unchanged `meld.js`, introduction, and sequencing tutorials now validate completely.
Texture tutorial selections verify native properties, sequences, signals, shared handles, and bumps.

### Materials, lights, and fog

`Vec3(x,y,z)` supplies three coordinates or color channels.
One argument fills all channels: `Vec3(.5)` equals `Vec3(.5,.5,.5)`.
Coordinates must remain between -1000 and 1000; colors must remain between zero and one.
`Light(position,color)` adds a point light.
Explicit lights replace the default rotating native light.
Scenes support eight lights, with positions between -20 and 20 on each axis.

```javascript
Graphics.clear();
Light(Vec3(2,2,3), Vec3(1));
Light(Vec3(-2,2,3), Vec3(1,0,0));
var material = Material("phong", Vec3(.05), Vec3(.5), Vec3(1), 8, Vec3(0,4,5));
Sphere().material(material).render();
Background(Vec3(0,0,.5));
Fog(.125, Vec3(0,0,.5));
```

Phong materials accept ambient, diffuse, and specular colors, followed by shininess and optional Fresnel controls.
These colors control constant light, directional brightness, and highlights.
Shininess ranges from zero through 256; higher values produce tighter highlights.
Fresnel adds a rim effect using bias, scale, and power.
Their ranges are zero through one, zero through 100, and zero through 32 respectively.
For example, `Material("phong", Vec3(.05), Vec3(.5), Vec3(1), 8, Vec3(1,50,5))` adds a strong rim.
`Background(color)` replaces the default sky.
`Fog(density,color)` mixes the rendered scene toward the supplied color.
Fog density ranges from zero through one; its default is .025.
For example, `Fog(.5, Vec3(0))` adds dense black fog.

### Postprocessing and graphics lifecycle

Postprocessing samples the cached preview; it does not add another ray-marching pass.
`Blur(amount)` accepts zero through one, with a maximum spread of four cached-preview pixels.
For example, `var blur = Blur(.5); blur.amount = 1` changes the blur.
`Invert(threshold)` inverts pixels whose normalized scene depth falls below the threshold.
Thresholds range from zero through one; zero disables inversion.
The default .99 affects scene objects while preserving the background.
One also inverts the background.
For example, `var inverse = Invert(); inverse.threshold = 1` inverts the whole image.
`.amount` also names the inversion threshold.
Effect properties accept direct values, native sequences, signals, fades, and additive modulation.
For example, `blur.amount.seq([0,.5],1/4)` sequences blur without re-rendering unchanged geometry.
For example, `inverse.threshold = gen(.5+cycle(.1)*.25)` animates inversion depth.
For example, `blur.amount.fade(0,1,ms(1000))` starts a one-second fade when the native world accepts it.
Numbered sequences support stop, restart, and clear.
For example, `blur.amount.seq([0,.5],1/4,1); blur.amount[1].stop()` preserves the restart handle.

Camera position, yaw, field of view, and fog density support the same native controls.
For example, `camera.pos.z.seq([5,7],1/4); camera.rotation = gen(cycle(.1))` animates the camera.
For example, `camera.fov.seq([40,70],1/2); Graphics.fog.seq([.025,.2],1/4)` changes framing and fog.
Position remains bounded to ±20; yaw remains bounded to ±1000 radians.
Field of view ranges from ten through 120 degrees.
Fog, blur, and inversion remain bounded to zero through one.
These controls share the existing limits of 64 graphics sequences and 64 property controls.
For example, `gen(.1).connect(blur.amount)` adds modulation after the current base control.
Background and light colors remain direct scene settings, not sequenced scalar properties.

Frame callbacks and scene snapshots preserve native-controlled geometry, textures, and scene values.
For example, `onframe = t => s.rotate(t*30)` does not reset `s.texture.scale.seq([5,20],1/4)`.
Edits to an owned property replace its base control; registered sequences can override them at their next events.
For example, `blur.amount = .2` changes the base value without retiring its sequence.
Repeated geometry edits still produce one final scene update per evaluation or frame.
For example, `onframe = t => { s.translate(t); s.rotate(t*30); }` produces one scene snapshot.
Split and overlay modes preserve editable code and native sequence progress.
For example, toggle the code overlay while `s.radius.seq([.5,1],1/4)` runs.

`Graphics.animate = false` freezes graphics sequences, signal controls, callbacks, and the implicit light.
Audio keeps running, and direct scene edits still work.
For example, `Graphics.animate = true` resumes graphics using current transport time.
`Graphics.stop()` also stops graphics sequence clocks, without clearing the scene or touching audio.
For example, `Graphics.animate = true; shape.rotation[0].start()` restarts a stopped graphics sequence.
`Graphics.clear()` removes geometry and resets lights, background, fog, effects, yaw, and animation.
It retains camera position, field of view, quality, audio, and the installed `onframe` callback.
For example, `Graphics.clear(); Sphere().render()` starts a fresh graphics scene.
Camera snapshots preserve the native pose and lens when editing targets after clear.
For example, `Graphics.clear(); camera.lookAt(0,0,-2)` keeps the last sequenced camera position.
Clearing retires old effect handles; updating them fails explicitly.
For example, `Graphics.clear(); blur.amount.seq([0,.5],1/4)` rejects the retired effect.
Render quality accepts one through three or the documented quality names.
For example, `s.render(3,false)` selects a static high-quality preview.
Unsupported numeric values remain explicit errors: `s.render(10)` does not imply a different distance or quality.

## Headless validation and recording

```sh
./target/release/ribber check examples/demo.js
./target/release/ribber render examples/polyphony.js --seconds 10 --output demo.wav
```

These commands use the isolated worker and need no window, GPU, or audio device.
Recording produces stereo WAV at 48 kilohertz (kHz), with 32-bit floating-point samples.
It refuses to overwrite an existing file.
Recording evaluates the script once.
It does not execute `onframe` or record graphics.
Validation checks the supported script/command representation, not compatibility with the complete upstream runtime.

## Constructor families and presets

All families use native Rust sound generation.
They do not load upstream JavaScript libraries.
Polyphonic families default to four voices.
Other families default to one voice.
Each instrument supports at most eight voices.

```javascript
var pad = PolySynth({maxVoices: 4});
pad.chord([0, 2, 3, 5]);
var percussion = FM[3]("perc").spread(.975);
percussion.note.seq([0, 2, 4], 1/8);
```

`Synth`, `Monosynth`, `FM`, `PolySynth`, `PolyFM`, and `PolyMono` accept named presets with optional overrides.
For example, `FM("gong", {gain: .1})` changes the preset's output gain.
`Sine`, `Pluck`, `Conga`, and `PolyConga` accept options objects.
All these families support voice-count shorthand from `[1]` through `[8]`.
For example, `Conga[4]().chord([0, 2, 4, 7])` plays four membrane-style voices.
Use `voices` or `maxVoices`, not both.
Voice-count shorthand overrides `voices` and rejects a conflicting `maxVoices`.
`maxVoices` becomes read-only after construction.
`voices` exposes a stable, read-only array of individual voice controls.
For example, `pad.voices.forEach((voice, i) => voice.pan = i / 3)` spreads four voices.
Individual voice pan always uses `0` for left, `.5` for center, and `1` for right.
The parent instrument's pan keeps the selected compatibility profile's units.
For example, native `pad.pan = -1` pans the combined output left.
Individual gain multiplies the parent gain.
For example, `pad.voices[0].gain = .5` halves only that voice's output.
Other numeric synthesis controls override the parent's defaults for that voice.
For example, `pad.voices[0].cutoff = .35` changes only its filter, including an already-playing note.
Explicit parent filter disabling still disables every voice's filter.

Individual `attack`, `decay`, `release`, `hold`, `sustainTime`, and its `sustain` alias use samples.
For example, `pad.voices[0].decay = Clock.btos(2)` captures a two-beat duration at the current tempo.
Later tempo changes do not change that captured duration.
Use `sustainLevel` for amplitude; sustain duration requires `useADSR`.
For example, `pad.voices[0].sustainLevel = .5` keeps half-strength sustain.
Voice time writes support at most one million samples, within the corresponding parent control's seconds limit.
Other controls retain their documented native units, including glide in milliseconds.
For example, `pad.voices[0].glide = 500` uses half a second of native glide.
Individual envelope edits preserve other active notes and their captured envelopes.
Parent envelope changes still affect subsequent notes.

Voice controls support native signals, fades, and timed property sequences.
For example, `pad.voices[0].pan.seq([0, 1], 1/4)` alternates stereo positions.
Sequence timings use whole notes, not samples; omitted timings default to quarter notes.
Voice sequences share the existing 64 audio sequence slots.
For example, `pad.stop()` stops voice sequences too; their handles can restart them.
Disposal retires voice handles and removes their controls and sequences.
For example, writing `voice.pan = .5` after disposing its parent raises an error.
Per-note `cutoffV` and `QV` take precedence when a note allocates a voice.
A subsequent individual edit overrides that active note; continuous individual automation takes precedence while running.
For example, `pad.voices[0].Q = .75` overrides that voice's captured resonance.
Voice allocation still cycles through the fixed slots and replaces busy notes.
Counts above eight fail rather than truncate.
The twenty-voice Soundfont example in `temporalrecursion.js` remains unsupported.
Soundfont now plays licensed local banks within the same eight-voice limit.

`spread(amount)` distributes voices across stereo channels.
The range is `0` to `1`.
Zero keeps voices centered.
One places the first and last voices at opposite sides.
For example, `PolyFM("gong").spread(.75)` produces a narrower stereo group.
Single-voice instruments remain centered.
The instrument's `pan` still controls its final channel balance.
Spread resets individual pan overrides and stops their pan sequences without retiring restart handles.
For example, `pad.spread(.25)` restores a centered quarter-width group after manual pan edits.

### Native sound banks

`Soundfont` plays local SoundFont 2 (SF2) banks without a browser or network.
SF2 stores instrument presets and sampled audio in one file.
For example, `Soundfont('Acoustic Grand Piano', {bank:4})` selects a piano from local catalog entry four.
Ribber supports uncompressed 16-bit sample data.
It rejects compressed SoundFont 3 (SF3) banks and banks containing 24-bit sample extensions.
No banks ship with Ribber, and Soundfont never downloads them.

Place `soundfonts.json`, a licensed bank, and its original license beside your script:

```json
{
  "schema": 1,
  "banks": [
    {
      "index": 4,
      "name": "My licensed bank",
      "file": "bank.sf2",
      "license": "LICENSE-bank.txt",
      "source": "https://example.com/bank"
    }
  ]
}
```

The catalog accepts one to five entries with unique indices from zero through four.
Paths resolve beside the script, including scripts opened through the editor.
The optional `source` records an HTTPS reference; Ribber does not fetch it.
HTTPS means Hypertext Transfer Protocol Secure.
License files must contain nonempty UTF-8 text.
UTF-8 is the text encoding used by Ribber.
Keep all required notices and verify permissions for the exact bank you provide.
A license file's presence does not certify its contents or sample rights.

Choose instruments by their General MIDI name, actual preset name, or zero-based program number:

```javascript
var piano = Soundfont('Acoustic Grand Piano', {bank:4, decay:2});
piano.chord([0,2,4,6]);
piano.load('String Ensemble 1',4).note.seq([0,2,4],1/4);
```

General MIDI defines 128 standard instrument programs.
MIDI means Musical Instrument Digital Interface.
Program zero selects its acoustic piano.
`bank` selects a catalog entry, not an SF2 MIDI bank.
`presetBank` selects the bank inside that SF2 file.
For example, `Soundfont(0,{bank:4,presetBank:128})` selects program zero from the file's percussion bank.
Missing presets fail explicitly.
Direct files also work without a catalog:

```javascript
var piano = Soundfont(0,{file:'bank.sf2',license:'LICENSE-bank.txt'});
```

`Soundfont.list()` returns the 128 canonical General MIDI names without loading assets.
`Soundfont.list({bank:4})` lists the configured file's actual names, programs, and MIDI banks.
For example, `Soundfont.list({bank:4,presetBank:128})` lists only its percussion-bank presets.
Listings also appear in Ribber's console.
`Soundfont()` and `Soundfont('')` list names and create silent, unloaded handles.
For example, `Soundfont({maxVoices:8}).load(0,4)` loads an initially silent handle.
Loading stops old notes and clears pending chords before replacing their sample regions.
Existing note sequences continue with the new preset.
The frozen `piano.soundfont` object identifies its selected files, catalog name, program, source, and MIDI bank.

Soundfont uses the existing native envelopes, filters, note scheduling, routing, analysis, and voice controls.
For example, `Soundfont[4](0,{bank:4}).spread(.15)` selects four native voices.
Counts range from one through eight; eight is the default.
Busy voices use the existing replacement policy.
Requests above eight fail before bank lookup, without clipping.
The temporal-recursion tutorial's twenty-voice request therefore remains unsupported.
Parent `decay` uses seconds.
For example, replace the tutorial's `44100 * 8` assignment with `piano.decay = 8`.
Dividing those historical sample counts by `44100` gives the same conversion.
`btos(8)` already returns seconds and needs no additional division.
Individual voice envelope controls retain their documented sample units.

Bank decoding and preset preparation run outside audio rendering.
Immutable banks share their sample storage.
Rendering uses fixed voice layers without allocating or reclaiming assets.
Reset retires assets after the audio thread acknowledges its new generation.

| Resource | Native limit |
| --- | --- |
| Each encoded bank | 64 MiB |
| Bank data per evaluation | 128 MiB, counting shared banks once |
| Distinct prepared presets per evaluation | 16 |
| Retained bank data, including pending retirement | 256 MiB, counting shared banks once |
| Combined retained sample and preset assets | 64 until Reset |
| Catalog or license file | 64 KiB |
| Parsed presets / instruments | 1,024 / 2,048 |
| Regions per selected preset | 256 |
| Overlapping regions per key and velocity | 4 |

MiB means mebibytes; KiB means kibibytes.
One MiB contains 1,048,576 bytes.
For example, a 65 MiB bank fails before decoding.
Presets exceeding the overlap limit fail rather than dropping layers.

This is bounded native sample playback, not a complete SF2 synthesizer.
RustySynth parses immutable bank data; Ribber's existing voices render it.
Key and velocity regions, pitch tuning, interpolation, attenuation, and sample loops work.
For example, loop-until-note-off samples stop looping when their native envelope enters release.
Ribber ignores bank envelopes, modulators, built-in effects, and original stereo positioning.
Linked left/right regions mix into mono before native voice spreading.
For example, use `.spread(.5)` and native `Reverb` instead of expecting bank-specific stereo effects.
Banks relying on advanced modulation will sound different.

#### Bank licenses and sizes

The tutorial names Asprin, Chaos, FluidR3, GeneralUserGS, and JCLive.
The source collection spells its first file `Aspirin.sf2`.
These are separately licensed assets, not automatically covered by Ribber's MIT license.
The following sizes describe specific source files, not every edition:

| Bank | Encoded bytes | License review |
| --- | ---: | --- |
| Aspirin | 16,188,642 | Bank-specific grant not verified; not distributed |
| Chaos | 12,189,088 | Bank-specific grant not verified; not distributed |
| FluidR3 GM 3.1 | 148,398,306 | MIT; exceeds Ribber's 64 MiB bank limit |
| GeneralUserGS, source collection edition | 31,279,314 | Own license; retain notices and inherited sample rights |
| JCLive | 52,489,526 | Bank-specific grant not verified; not distributed |

[The source collection](https://github.com/surikov/webaudiofontdata/tree/master/sf2) records four files and their sizes.
[Debian's FluidR3 source inventory](https://sources.debian.org/src/fluid-soundfont/3.1-5.3/) records the FluidR3 GM file.
[Its copyright record](https://sources.debian.org/src/fluid-soundfont/3.1-5.3/debian/copyright/) quotes the author's MIT grant.
[GeneralUser's original license](https://github.com/surikov/webaudiofontdata/blob/master/sf2/GeneralUserGS_LICENSE.txt) permits private and commercial use.
It preserves inherited rights and discusses uncertain historical sample provenance.
[The maintained GeneralUser license](https://github.com/mrbumpy409/GeneralUser-GS/blob/main/documentation/LICENSE.txt) provides further context.
For example, keep the GeneralUser license with your local bank instead of substituting Ribber's MIT license.
No review here authorizes redistribution of an unverified bank.

[`examples/native-soundfont.js`](examples/native-soundfont.js) requires a licensed catalog entry four.
After supplying its local assets, validate and render it offline:

```sh
ribber check examples/native-soundfont.js
ribber render examples/native-soundfont.js --seconds 4 --output piano.wav
```

Pinned tutorials remain unchanged.
The original `soundfont.js` still contains the line-62 syntax error and the separate `s4,decay` defect.
The native example avoids those defects and uses seconds-based decay.

### Native sound models

| Family | Native model | Example |
| --- | --- | --- |
| `Sine` | Continuous sine oscillator | `Sine({frequency: 220, gain: .1})` |
| `FM`, `PolyFM` | Two sine oscillators with a decaying modulation index | `FM({cmRatio: 1.4, index: 3})` |
| `Pluck` | Eight damped harmonics, not a physical string simulation | `Pluck({decay: .1}).note(0)` |
| `Clap` | Three filtered noise bursts with a short tail | `Clap().trigger(1)` |
| `Clave` | A short, damped high-frequency tone | `Clave().trigger(1)` |
| `Cowbell` | Two damped, saturated metallic tones | `Cowbell().trigger(1)` |
| `Conga`, `PolyConga` | Two decaying membrane modes with a short noise transient | `Conga().note(2)` |
| `Monosynth`, `PolyMono` | Three averaged oscillators with independent detuning | `Monosynth({detune2:-.5,detune3:1}).note(0)` |

Frequency modulation (FM) changes a carrier oscillator through another oscillator.
`cmRatio` controls the modulator-to-carrier frequency ratio.
`index` controls modulation depth.
`feedback` feeds the previous modulator sample back into that oscillator.
These FM controls accept constructor values, assignments, sequences, generated signals, and fades.
Their ranges are `.1..20`, `0..20`, and `0..0.95`, respectively.
For example, `FM({cmRatio: 2, index: 3, feedback: .2})` selects a brighter native sound.
For example, `FM().index.seq([1,8],1/8)` alternates modulation depth.
Envelope strength scales FM index and feedback independently of final gain.

`Sine` starts sounding during construction and continues until stopped or disposed.
For example, save `var tone = Sine({frequency: 220})`, then call `tone.stop()`.
Other families start through `.note`, `.chord`, or sequences.
`Conga` also supports `.trigger`.
For example, `Conga().trigger.seq(1, 1/4)` repeats its default pitch.
Use `Sine` for audible oscillation and lowercase `sine` for generated sequence values.
For example, `FM().note.seq(sine(1, 7, 0), 1/8)` uses the sequence helper.

PolyConga now uses the bounded native Conga model.
PolyComplex remains unsupported because it requires a distinct complex oscillator.
See [synthesis controls](#synthesis-controls) for oscillator, envelope, and filter settings.
Sine, FM, Pluck, and Conga reject unsupported waveform options.
For example, `Pluck({waveform: "saw"})` fails instead of changing an unrelated oscillator.

### Inspecting preset catalogs

`.list()` prints and returns the implemented preset names.
`.presets` exposes read-only metadata.
Each entry contains settings, constructor controls, mutable controls, owned effects, and an approximation marker.
Settings list preset values, not every constructor default.

```javascript
Synth.list();
FM.list();
console.log(FM.presets.perc);
console.log(Synth.presets["bleep.echo"].effects);
```

Metadata assignments produce explicit errors.
For example, `FM.presets.perc.settings.index = 8` cannot modify future instruments.
Use constructor overrides instead.
For example, `FM("perc", {index: 8})` creates the intended variation.
Preset accessors create a fresh object on every read.
For example, `Reverb.space` and `Reverb.space` allocate two separate effects.
`Synth.bleep`, `FM.gong`, and `Bus2.spaceverb` follow the same rule.
Names containing dots require brackets, such as `Synth["bleep.echo"]`.

### Added native presets

The settings below describe native approximations, not upstream digital signal processing equivalence.
Preset envelope defaults use seconds.
Explicit instrument envelope overrides retain the documented musical units.
Bass presets use octave offsets suited to Ribber's retained C3 root.

| Family / preset | Main native settings | Owned effects |
| --- | --- | --- |
| Synth `bleep` | Sine; attack `.0078125`, decay `.0625` | None |
| Synth `bleep.echo` | Bleep envelope; gain `.25` | Delay `1/12`, feedback `.5`, mix `.35` |
| Synth `blank` | Sine; disabled filter; existing native envelope | None |
| Synth `bass.hollow` | Saw; octave `-1`, cutoff `.65`, resonance `.2`, saturation `20` | None |
| Synth `pwm.squeak` | PWM, width `.15`, exponential envelope; cutoff `.65`, resonance `.8`, saturation `5` | None |
| Monosynth `shinybass` | Saw; octave `-1`, cutoff `.8`, decay `.2` | None |
| Monosynth `bass` | Square; octave `-1`, cutoff `.35`, decay `.5` | None |
| Monosynth `easyfx` | Saw; cutoff `.55`, decay `.3` | Delay `1/6` and reverb |
| Monosynth `bass.stab` | Saw; detuning `1.5` and `.5`, octave `-1`, cutoff `.5`, gain `.3` | None |
| Monosynth `lead` | Saw; cutoff `.7`, sustain level `.5` | None |
| Monosynth `pluckEcho` | Saw; attack `.0001`, decay `.125`, cutoff `.3` | Delay `1/6`, feedback `.65`, mix `.35` |
| FM `gong` | Ratio `1.4`, index `.95`, decay `4` | None |
| FM `perc` | Ratio `4/3`, index `.5`, decay `.25`, spread `.99` | None |
| FM `deepbass` | Ratio `1`, index `3`, feedback `.005`, octave `-1`, decay `1` | None |
| FM `bass` | Ratio `1`, index `3`, decay `.125` | None |
| FM `bass.electro` | Bass settings; cutoff `.6835`, resonance `.25`, saturation `20` | None |
| Kick `deep` | Decay `.12`, release `.45` | None |
| Kick `long` | Decay `.3`, release `.65` | None |
| Kick `tight` | Decay `.035`, release `.075` | None |
| Snare `snappy` | Decay `.125`, release `.12`, gain `.25` | None |
| Distortion `earshred` | Pregain `100`, drive `5`, postgain `.06`, mix `1` | None |
| Bus2 `spaceverb` | Existing native stereo bus | Space reverb |
| Reverb / Freeverb `space` | Feedback `.85`, mix `.75` | None |

`pwm.squeak` uses native pulse-width modulation with an exponential envelope.
Native bass filters use the supported state-variable model, not upstream filter models.
Kick presets change native envelopes rather than reproducing upstream pitch and tone controls.
Pregain scales the effect's input.
Postgain scales its output.
Earshred combines bounded pregain and drive to reach an effective input multiplier of `500`.
It uses native hyperbolic-tangent distortion rather than upstream waveshaping curves.
Hyperbolic tangent limits waveform amplitude smoothly.
Freeverb currently uses Ribber's native reverb approximation.
For example, `Freeverb("space", {mix: .4})` selects a quieter reverb blend.
Existing Synth presets remain available.
Monosynth retains the existing Synth preset catalog alongside its new names.
Polyphonic aliases share their base family's catalogs.

### Preset effect ownership and limits

Instrument preset effects join the existing managed `.fx` chain.
Disposing an instrument reclaims its unshared preset effects.
Manually connected sources and shared owners keep those effects alive.
For example, `var lead = Monosynth("pluckEcho")` owns one delay.
Calling `lead.dispose()` reclaims that delay unless another source still uses it.

Preset constructors check effect capacity and command space before reserving instrument slots.
For example, `Monosynth("easyfx")` requires two free effect slots.
Instruments retain sixteen slots, with eight voices each.
Buses and effects share eight slots.
Each evaluation still allows at most 64 commands.
Unknown preset names produce errors instead of selecting default sounds.
For example, `FM("missing")` fails explicitly.

## Compatibility settings

`Gibber.compatibility` defaults to `"native"`.
Set it before creating instruments, effects, or buses.
Each object captures its mode, including later assignments, sequences, modulation, and fades.
Changing the global mode does not reinterpret existing objects.
This setting provides partial compatibility, not upstream sound or complete constructor defaults.

```javascript
Gibber.compatibility = "upstream";
var bass = Synth({pan: .5, saturation: 150});
bass.octave = -2;
bass.note.seq([0, 32], 1/8);
Gibber.compatibility = "native";
bass.pan = 0; // The existing object still uses upstream pan.
var nativeBass = Synth({pan: -1});
```

| Setting | Native mode | Upstream mode |
| --- | --- | --- |
| Pan | `-1` left, `0` center, `1` right | `0` left, `.5` center, `1` right |
| Note degrees | `-28..28` | `-128..128` |
| Trigger strength | `0..1` | `0..16` |
| Saturation | `0..100` | `0..1000` |
| `sustain` | Level alias unless `useADSR` is true; then duration | Sustain duration; enable `useADSR` for a sustain stage |

Pan getters retain the selected convention.
For example, upstream `bass.pan = .25` sends native pan `-.5`.
Generated pan conversion counts toward the existing 32-node signal limit.
For example, `bass.pan = gen(.5 + cycle(1) * .25)` moves between upstream `.25` and `.75`.
Wider numeric limits do not increase storage capacities.
Instruments still support eight voices, and patterns still support 64 entries.
Larger constructor families and voice pools remain separate tasks.

### Supported settings and explicit errors

Constructor options and mutable properties use separate supported-field checks.
Unknown options fail before reserving native slots.
Unsupported assignments and excess method arguments produce errors.
For example, `Synth({detune2: .1})`, `bass.filterMult = 17`, and `bass.note(0, 1)` fail explicitly.
Native methods and sequence metadata cannot be replaced through public assignments.
For example, `bass.note = () => {}` fails instead of disabling native playback silently.
Fades accept a legacy fourth argument only when it equals zero.

`octave` accepts integers from `-8` through `8` and transposes newly played notes.
`waveform` accepts `"sine"`, `"saw"`, `"square"`, `"triangle"`, or `"pwm"`.
For example, `bass.waveform = "square"` changes the native oscillator.
Native drums reject pitch and waveform options because their sounds use fixed oscillators.
Rhodes and Sampler also reject unsupported waveform options.
For example, `Kick({frequency: 440})` fails instead of ignoring the requested pitch.

`filterModel = 0` disables filtering, even after cutoff or resonance assignments.
`filterModel = 3` selects Ribber's native state-variable filter.
This filter maintains lowpass and bandpass state to derive its output.
Models `1`, `2`, and `4` provide distinct native approximations.
`filterMode` selects `0` lowpass, `1` highpass, `2` bandpass, or `3` notch.
For example, `Synth({filterModel: 3, filterMode: 1, cutoff: .2})` selects native highpass filtering.
These modes do not reproduce upstream filters exactly.

`sustainLevel` controls envelope level in both compatibility modes.
Without ADSR, `hold` controls direct-note gate length in seconds.
Timed note sequences use their scheduled gate lengths instead.
For example, `Synth({sustainLevel: .5, hold: 1}).note(0)` holds a half-strength sustain level for one second.
Both controls support per-note sequences, modulation, and fades.
For example, `bass.sustainLevel.seq([.2, .8])` snapshots a different level for each played note.
Enable `useADSR` for finite sustain duration.
Use `shape: "linear"` or `shape: "exponential"` for native envelope interpolation.

### Synthesis controls

These controls extend native models, not the exact upstream synthesis code.
ADSR means attack, decay, sustain, and release.
PWM means pulse-width modulation.

| Control | Native behavior and range | Example |
| --- | --- | --- |
| `waveform`, `pulsewidth` | Synth and Monosynth support PWM; width ranges from `.01` to `.99` | `Synth({waveform:"pwm",pulsewidth:.2}).note(0)` |
| `antialias` | Boolean edge correction for saw, square, and PWM oscillators | `Synth({waveform:"saw",antialias:false}).note(14)` |
| `detune2`, `detune3` | Monosynth frequency multipliers use `1 + detune`; range `-.99..4` | `Monosynth({detune2:-.5,detune3:1}).note(0)` |
| FM `cmRatio`, `index`, `feedback` | Ratio `.1..20`, depth `0..20`, feedback `0..0.95` | `FM().feedback.seq([0,.6],1/8)` |
| Pluck `blend` | Harmonic weighting changes from softer to brighter; range `0..1` | `Pluck({blend:.8}).note(0)` |
| `useADSR` | Boolean finite envelope selection; default false | `Synth({useADSR:true,sustain:1/8}).note(0)` |
| `sustainTime`, `sustainLevel` | Duration `0..120` seconds after conversion; level `0..1` | `Synth({useADSR:true,sustainTime:ms(50),sustainLevel:.5}).note(0)` |
| `shape` | Linear or exponential attack, decay, and release | `Synth({shape:"exponential"}).note(0)` |
| `filterMult` | Envelope-driven cutoff multiplier; range `0..16`, default `0` | `Synth({cutoff:.2,filterMult:2}).note(0)` |
| `loudness`, `loudnessV` | Envelope and timbre strength; range `0..16`, default `1` | `FM({gain:.1,loudness:2}).note(0)` |

Monosynth averages three oscillators to retain native gain when detuning equals zero.
For example, `detune2: -.5` halves the second oscillator's frequency.
Pulse width, detuning, FM controls, blend, durations, filter multiplier, and loudness support sequences, generated signals, and fades.
For example, `bass.pulsewidth = gen(.25 + cycle(.25) * .24)` moves the PWM duty cycle.
Waveform, antialias, ADSR selection, and shape use discrete assignments instead.
For example, `bass.shape = "exponential"` affects subsequent notes.

ADSR releases after attack, decay, and sustain duration, regardless of the scheduled note gate.
Each note captures its durations, sustain level, shape, and ADSR selection.
For example, changing `bass.sustainTime` does not shorten notes already playing.
Explicit ADSR constructors default to sustain level `.6` unless options or presets supply another level.
Changing `useADSR` later preserves the current sustain level.
For example, `bass.useADSR = true` retains an existing `bass.sustainLevel`.
Pitched envelope duration overrides use musical fractions or explicit `ms` and `samples`.
Native drum duration overrides use seconds.
For example, `Kick({useADSR:true,sustainTime:.1})` sustains for 100 milliseconds.
Native `sustain` aliases level without ADSR and duration with ADSR.
Upstream-mode `sustain` always aliases duration.
For example, `Synth({useADSR:true,sustain:1/8,sustainLevel:.5})` supports both duration and level.
Avoid ambiguous pairs: native level `sustain` with `sustainLevel`, or duration `sustain` with `sustainTime`.

| Filter model | Native approximation | Example |
| --- | --- | --- |
| `0` | Explicit bypass; parameter automation cannot enable filtering | `bass.filterModel = 0` |
| `1` | Four-stage nonlinear ladder | `Synth({filterModel:1,cutoff:.3}).note(0)` |
| `2` | Three-stage nonlinear filter with different drive | `Synth({filterModel:2,cutoff:.3}).note(0)` |
| `3` | Existing state-variable filter | `Synth({filterModel:3,filterMode:1,cutoff:.3}).note(0)` |
| `4` | Coefficient-based biquad with bounded internal state | `Synth({filterModel:4,filterMode:2,cutoff:.3}).note(0)` |

All native models support lowpass, highpass, bandpass, and notch modes.
Model changes clear filter state.
For example, `bass.filterModel = 4` starts the new filter without stale ladder state.
Explicit `filter: false` also preserves bypass during parameter automation.
For example, `Synth({filter:false,cutoff:.2})` remains unfiltered.
Cutoff uses native logarithmic mapping from 20 to 20000 Hz, limited below the sample rate's halfway point.
`filterMult` multiplies normalized cutoff by `1 + filterMult * envelopeStrength`, then clamps it to `0..1`.
For example, cutoff `.2`, multiplier `2`, and envelope strength `1` produce normalized cutoff `.6`.
Envelope-driven filtering uses separate state for each voice.

Loudness scales output before filtering and saturation, and scales FM index and feedback.
It also scales envelope-driven cutoff when `filterMult` is positive.
Gain scales the final instrument output without changing these stages.
For example, compare `FM({gain:.1,loudness:2})` with `FM({gain:.2,loudness:1})`.
The models retain native envelope curves, harmonic Pluck synthesis, and approximate filters.
They do not reproduce upstream Moog or TB303 circuitry.
For example, model `2` selects the documented native approximation, not upstream TB303 synthesis code.
Extended controls use a fixed heap-backed pool created before audio rendering.
Rendering, automation, and resets do not allocate additional control storage.

### Retained defaults

The comparison below uses the pinned upstream `Synth` defaults.
Both compatibility modes retain Ribber's native defaults.
Presets retain their existing native approximations.

| Setting | Ribber default | Pinned upstream default |
| --- | --- | --- |
| Theory root | C3, MIDI 48 | A4, 440 Hz |
| Waveform | Sine | Saw |
| Gain | `.15` | `.5` |
| Pan | Center | Center |
| Filter | Disabled | Model `1`, lowpass |
| Cutoff / resonance | `1` / `0` | `.5` / `.25` |
| Attack / decay / release | `.01` / `0` / `.15` seconds | Approximately `.001` / `.5` / `.5` seconds |
| Sustain level | `0` | `.6` |
| Hold / sustain duration | `.2` seconds | `1` second |
| Voices | `1`, maximum `8` | Single voice; larger families exist |

Upstream stores its envelope durations in samples at 44100 Hz.
Ribber does not silently switch root, envelopes, waveform, or filtering when compatibility changes.
For example, select `Theory.root = "A4"` and `Synth({waveform: "saw", gain: .5})` explicitly.
Select `filterModel: 1` explicitly for a native ladder approximation, not an exact upstream sound.

## Native tutorial guidance

Treat upstream tutorials as interactive sections, not single programs.
Pinned files retain their original bytes, comments, source defects, and asset references.
[`compatibility/gibber/manifest.json`](compatibility/gibber/manifest.json) uses schema version two to separate original validation from explicit native adaptations.
Each adaptation declares prerequisites, ordered line edits, and supported execution boundaries.
Edits apply only to selected source in the test harness.
Ribber does not automatically rewrite imported scripts.
For example, copy the declared Timpani correction into your own script rather than editing the pinned fixture.

### Source defects versus native limitations

| Source | Finding | Native treatment |
| --- | --- | --- |
| `soundfont.js:62` | Missing closing options brace | Add `}` before `)`; still require a licensed bank |
| `soundfont.js:60` | `s4,decay` assigns global `decay`, not the instrument property | Replace the comma with a period |
| `soundfont.js:46,60,63` | Historical decay values count 44,100 samples per second | Convert sample counts to seconds separately |
| `patternfilters.js:121` | The example deliberately captures inaccessible local `phase` | Keep the expected error; do not silently repair it |
| `patternfilters.js:137` | The comment incorrectly calls the shared-global filter failing | The native numeric-global version works |

The comma defect parses successfully but leaves the instrument's decay unchanged.
Correcting that comma alone still leaves an out-of-range sample-count assignment.
For example, use `s4.decay = 10`, not `s4.decay = 44100 * 10`.
The Timpani correction needs both valid syntax and native units:

```javascript
var verb = Reverb('space').bus();
var s5 = Soundfont('Timpani', {bank:3}).connect(verb,.1);
s5.decay = 4;
s5.note.tidal('<[-14 -14*3] [-12 -12*3]>');
```

Provide a licensed local SF2 bank with program 47 in catalog entry three.
See [native sound banks](#native-sound-banks) for the required catalog and license files.
The syntax correction alone proves neither bank availability nor faithful upstream synthesis.
The unchanged whole Soundfont tutorial still reports its original line-62 syntax error.
For example, checking that pinned file remains an intentional negative check.

### Declared adaptations

The manifest records these native selections:

| Case identifier | Prerequisites | Changes and boundaries |
| --- | --- | --- |
| `native-adapted-soundfont-strings` | Fresh session; licensed program 48 in bank three | Fix property assignment and decay units; run lines 25 and 56-60 |
| `native-adapted-soundfont-timpani` | Fresh session; licensed program 47 in bank three | Fix brace and decay units; run lines 25 and 62-64 |
| `native-adapted-sampler-local` | Fresh session; permitted `sample.wav` beside the script | Replace only the URL placeholder; load, list, and trigger |
| `native-adapted-pattern-delay` | Fresh session; retain the same synth | Replace console guidance; install the filter after hearing setup |
| `native-adapted-pattern-shared-phase` | Fresh session; initialize numeric global state | Correct the misleading comment; run only the final shared-global block |
| `native-adapted-intro-line` | Fresh session; native editor for keyboard interaction | Keep the Box statement unchanged; headless checks verify geometry only |

Ranges use inclusive, one-based upstream line numbers.
The harness checks every edit's exact preceding text before applying it.
Multiple edits to one line run in their declared order.
For example, the strings adaptation first fixes the comma, then converts the resulting assignment to seconds.
Original whole-file checks never apply these edits.

Run the adaptation checks without downloading assets:

```sh
cargo test --test upstream native_tutorial_adaptations --locked -- --nocapture
```

Tests create their own synthetic WAV and SF2 data in temporary directories.
They do not supply or redistribute the tutorial's commercial or third-party sample banks.
Your own scripts still require their declared local assets.
For example, supplying a test bank inside the harness does not make `JCLive` available in the editor.

### Placeholders, stages, and independent blocks

| Tutorial | Execution boundary |
| --- | --- |
| `sampler.js` | Replace the line-36 file placeholder; supply local files and directories explicitly |
| `patternfilters.js` | Run lines 16-18 first; later install lines 23-27 in the same session |
| `intro.tutorial.js` | Try Box at line 18 separately from the graphics block at lines 31-37 |
| `intro.tutorial.js` audio | Run drums at lines 59-61; later add bass at 64-65 and hat at 77-78 |
| `effects.js`, `steps.js`, `arp.js` | Try independent sections in fresh sessions instead of accumulating every instrument or effect |
| `temporalrecursion.js` | Later notes depend on the existing piano and loaded assets; twenty voices remain unsupported |

- Use the clear shortcut between independent demonstrations.
- Keep the same session between setup and a dependent later stage.

For example, clearing after `syn.note.seq(...)` retires the `ptrn` handle needed by the later filter.
Native tests verify delayed filter installation without resetting the running sequence's phase.
The final `global.phase` filter works because native callbacks share numeric state.
The earlier local `phase` capture remains an intentional failure.
For example, run the final block independently instead of including the preceding negative example.

Whitespace-only lines can join neighboring statements into one execution block.
For example, the space-only line between graphics setup and `onframe` keeps them together.
Do not treat a whole-file pass as proof that every interactive stage or shortcut behaves correctly.
For example, `keymappings.js` contains reference comments, not executable shortcut tests.

### Replace browser instructions

Use Ribber's native console instead of browser developer tools.
For example, `console.log(Clock.bpm)` appears in the native console; `Console.clear()` clears its history.
Native callback logs capture the latest event at display refresh, rather than printing every audio callback.
See [native console and object inspection](#native-console-and-object-inspection).

Local WAV playback needs no web server or browser cross-origin configuration.
CORS means Cross-Origin Resource Sharing, a browser access rule.
Replace the tutorial's loopback HTTP placeholder with an explicit local file:

```javascript
var s = Sampler('sample.wav');
Sampler.list();
s.note(1);
```

Keep `sample.wav` beside your script and ensure you may use its audio.
`Sampler.list()` lists local assets through Ribber's console.
Named server directories, remote listings, and the ninety-file kit are not bundled.
For example, supply your own bounded `kicks` directory instead of expecting Gibber's server collection.
Optional HTTPS and Freesound preparation use [native remote sample guidance](#optional-remote-samples).
They require their documented consent, license metadata, cache limits, and service prerequisites.

Use [native execution and navigation shortcuts](#execution-display-and-navigation-shortcuts), not browser console key combinations.
For example, Shift+Enter runs the current line immediately, while Ctrl/Cmd+Enter schedules it for the next bar.
Alt+Enter selects a blank-line block; Shift+Alt+Enter executes that block immediately.
For example, select only `Box().render()` to avoid also executing an unrelated audio section.
**Run** executes the whole document immediately.
Ctrl/Cmd+Period clears audiovisuals and pending execution; Ctrl/Cmd+H hides or reveals code and the native console.
For example, Ctrl/Cmd+Backslash clears only console history without clearing audio.
On macOS, Option replaces Alt.
Native font, camera, and preload controls retain their documented focus and consent rules.
For example, loading a registered preload into the editor does not automatically execute it.
Reference-only keyboard documents never count as implemented features merely because their comments parse.
Native editor and session-control tests supply the separate interaction evidence.

## Upstream example coverage

[`compatibility/gibber/manifest.json`](compatibility/gibber/manifest.json) records all 37 pinned examples and their Git blob identifiers.
[`compatibility/gibber/examples`](compatibility/gibber/examples) preserves the original source bytes.
Their [upstream MIT license](compatibility/gibber/LICENSE) accompanies the fixtures.
No remote audio or sound banks are included.

Run the offline corpus and native behavior checks:

```sh
cargo test --test upstream --test features --locked -- --nocapture
```

Executable whole-file checks use a fresh, bounded native runtime for each file.
Their recorded diagnostics do not depend on the interactive worker's two-second deadline.
Run `cargo test --test cli --test worker --locked` to check isolation and deadlines.
Reference-only documents remain a separate outcome and do not enter executable validation.
The manifest defines isolated tutorial cases through inclusive, one-based line ranges.
For example, `graphics-sphere` selects line 26 from `graphics.intro.js`.
Native checks cover audio, musical onsets, geometry sequences, frame callbacks, and the full acid harmony cycle.
T07 adds unchanged FM, Conga, Pluck, Bleep, and Earshred tutorial selections with native audio checks.
T08 adds unchanged PWM, ADSR, exponential envelope, filter multiplier, biquad, and three-oscillator Monosynth selections.
T09 adds nine unchanged scale, tuning, Roman-suffix, and pitch-entry selections.
T11 adds nine selections for mutable arpeggios, waveform-first LFOs, additive modulation, noise, and sample-and-hold.
T12 adds eleven selections for weighted patterns, immediate sampling, random generators, chords, and envelope controls.
Random checks use seed `42` without changing the pinned source.
For example, the seeded whole `random.js` check rejects its fifty-sample Freesound request at line `76`.
The whole Monosynth and envelope tutorials now validate.
For example, `arpeggio-native-degree-limit` records the preserved 28-degree bound.
The cases distinguish supported behavior, known gaps, and blocked sections.
For example, `mutable-octave` confirms that assigning `-2` lowers the native pitch by two octaves.
Known gaps and reference-only documents must not count as supported features.

On a machine with a native graphics processing unit, also run the rendered tutorial check:

```sh
cargo test --lib upstream_tutorial_renders_carved_geometry_and_frame_motion --locked -- --ignored
```

This check verifies a carved center and visible movement in rendered pixels.
Default test runs omit it because it needs graphics hardware.
When implementing a feature, review its manifest disposition and update the native behavior checks.
Do not remove blockers without checking the later calls and documented caveats.
[`TASKS.md`](TASKS.md) lists the remaining compatibility work.

## Architecture and limits

Rust handles the desktop user interface (UI) through egui.
The Cross-Platform Audio Library (CPAL) handles audio output.
It provides fixed-capacity digital signal processing (DSP), scheduling, and wgpu CSG ray marching.
Boa runs JavaScript in a separate Ribber subprocess using a bounded JavaScript Object Notation (JSON) protocol.
JavaScript uses a dedicated thread with an eight-mebibyte stack inside that process.
This avoids the smaller main-thread stack on Windows.
A background reader validates commands and loads WAV data.
The UI never waits for JavaScript execution.
Ribber combines scene mutations targeting the same rendered root into one snapshot per evaluation or callback.
It preserves root changes and `Gibber.clear()` ordering.
For example, repeated `shape.radius` assignments in one evaluation produce one final scene snapshot.
Idle UI refresh is reduced.
Ribber reuses paused, unchanged previews.

Worker polling checks a two-second execution deadline.
Stop kills the subprocess and collects its exit status.
Audio reset uses a generation counter, bypassing a full queue.
Audio receives immutable, reference-counted command batches.
The UI retains their roots.
This prevents large batches from overflowing the audio stack or freeing storage in the callback.
The UI reclaims sample roots after audio acknowledges reset.
Effect buffers are preallocated, with constant-time tail reset.

This is **process isolation, not an operating-system security sandbox**.
Only run trusted scripts.
Local WAV reads are intentionally available.

| Resource | Limit |
| --- | --- |
| Active synths | 16 |
| Voices per synth | 8 |
| Buses and effects, sharing one pool | 8 |
| Pattern entries | 64 |
| Shared signal graphs | 64 |
| Nodes per signal, including generated outputs | 32 |
| Signal parameter sequences | 64 |
| Signal connections per output engine | 64 |
| Audio analysis sources | 16 instruments and 8 effects |
| Audio-to-graphics mappings | 64 |
| FFT bands | 8 |
| Analysis window samples | Powers of two, 64–8192 |
| Emitted commands per evaluation | 64 |
| Queued audio batches | 4 |
| Retained sample buffers per session | 64 |
| Script text | 64 kibibytes (KiB) |
| Protocol response | 2 MiB |
| Unique geometry nodes | 32 |
| Expanded geometry nodes | 64 |
| Geometry depth | 16 |

Reset reclaims retained sample assets.
Complex loops, repeated scene snapshots, and deeply expanded patterns can hit these limits.
For example, creating 17 active synths exceeds the synth limit.

Ribber does not implement:

- Arbitrary Gibber compatibility.
- Full genish graphs and arbitrary signal-expression translation.
- MIDI, live audio input, collaboration, or browser services.
- Full Tidal, arbitrary meshes, or upstream DSP/rendering equivalence.

## Checks and distribution

```sh
cargo fmt --all -- --check
cargo test --all-targets --locked --quiet
cargo clippy --all-targets --all-features --locked --quiet -- -D warnings
```

The build workflow enables full Rust panic backtraces and runs tests serially with visible names.
Small-stack audio threads also have names, which identify failures inside those threads.
For example, reproduce these diagnostics in Windows PowerShell:

```powershell
$env:RUST_BACKTRACE = "full"
cargo test --all-targets --locked -- --test-threads=1
```

Stack overflows and native memory faults can abort without a Rust backtrace.
No Rust environment variable guarantees traces for these crashes.
Use a native debugger, such as Windows Debugger (WinDbg), when a backtrace is unavailable.

On a machine with a native GPU and audio device:

```sh
cargo test --all-targets --quiet -- --include-ignored
cargo run --quiet -- --smoke-test
```

The ignored GPU checks cover geometry, distance evaluation, and cached preview rendering.
The native smoke test runs the acid bass example with muted output and renders CSG frames.
It closes automatically without modifying editor recovery data.

Generate notices, then build packages with Python 3:

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli
cargo build --release --locked
cargo about generate --all-features --locked --fail packaging/licenses.hbs \
  -o target/THIRD_PARTY_LICENSES.html
python3 scripts/package.py
```

Use `--offline` with cargo-about when the dependency sources are cached.
Packages appear in fresh directories under `target/dist`, with Secure Hash Algorithm 256-bit (SHA-256) checksums.

| Platform | Packages | Additional tool |
| --- | --- | --- |
| macOS | `.app` inside a disk image (`.dmg`), plus portable ZIP archive | Native packaging tools |
| Linux | Portable tar archive and `.deb` | `dpkg-deb` |
| Windows | Portable ZIP archive and per-user installer | Nullsoft Scriptable Install System (NSIS) |

Packages include the README, documentation, examples, pinned reference, and MIT license.
They also include dependency notices in Hypertext Markup Language (HTML) and embedded-font copyright and license files.
The Windows binary currently uses the console subsystem.

[`Native builds`](.github/workflows/build.yml) configures Linux/macOS/Windows checks and release artifacts.
Actual Windows/Linux builds remain unverified until that workflow runs in a configured GitHub repository.
The macOS bundle is **ad-hoc signed, not Developer ID signed or notarized**.
Gatekeeper may block downloaded distributions.
Public signed releases still require signing credentials and platform verification.
Windows installers are also unsigned and may trigger SmartScreen warnings.

## License

Ribber's original code is [MIT licensed](LICENSE).
Dependencies and embedded fonts retain their own licenses.
This does not relicense upstream projects or third-party assets under MIT.
Ribber is not affiliated with Gibber.
