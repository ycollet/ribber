# Ribber

A standalone native Rust audiovisual live-coding application, with an embedded
JavaScript editor and a deliberately limited Gibber-style API. No browser,
Node.js, Web Audio, WebGL, or upstream JavaScript libraries are required at runtime.

**Version 0.2.0** expands the initial playground with isolated script execution,
polyphony, drums, local WAV samples, effects, pattern tools, CSG graphics,
animation, editor recovery, and native release packaging.

## Compatibility baseline

The behavioral reference is **Gibber 2.1.0**, application commit
[`f4ec1cce11134ca793eb82b2d73d600b5834f4b2`](https://github.com/gibber-cc/gibber/tree/f4ec1cce11134ca793eb82b2d73d600b5834f4b2),
dated September 17, 2024. Exact reference files and historical dependency versions
are recorded in [`compatibility/upstream.toml`](compatibility/upstream.toml).
The committed application bundles, not current library branches, are the reference.

Ribber is an independent, incremental reimplementation, not an upstream release
or a drop-in replacement. Its presets, envelopes, effects, and renderer are native
approximations: neither sound nor pixels are guaranteed to match Gibber.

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

macOS requires the Xcode command-line tools. Windows requires the MSVC Rust
toolchain and Visual Studio C++ build tools. The native editor needs a working
desktop and GPU driver; live sound uses the default audio output device. If audio
is unavailable, graphics-only scripts still work, and **Retry audio** reconnects.
Linux file dialogs require a working XDG desktop portal.

After building, the executable is `target/release/ribber` (`ribber.exe` on Windows).
The binary includes the JavaScript bootstrap and the example menu.

## Editor and live session

- **Run** evaluates the whole editor. **Ctrl/Cmd+Enter** evaluates selected text,
  or the whole editor when nothing is selected.
- **Ctrl+Space** opens basic API completion. **Escape** dismisses it.
- **F1** or **Help (F1)** opens the offline help viewer and focuses its search bar.
  Search matches topic titles and contents; choose a matching topic to read it.
  Documentation renders as Markdown, including tables, links, lists, emphasis,
  and syntax-highlighted code blocks. Links to the bundled license, upstream
  reference, and build workflow open inside the viewer.
- **Open**, **Save**, and **Save as** import/export local JavaScript. Saving replaces
  the file atomically and preserves existing file permissions.
- **Examples** loads bundled demonstrations without executing them.
- **Overlay code on graphics** switches to a single canvas with editable code
  over the graphics, like Gibber. Uncheck it to restore the split view.
  The setting is remembered with the recovered session.
- Syntax highlighting runs in the background. Text remains editable while colors
  refresh; obsolete highlighting jobs are replaced by the latest edit.
- **Pause/Resume** freezes/restarts musical time. **Volume** adjusts stereo output.
- **Stop** cancels JavaScript immediately and resets the entire live session.
  **Reset** also creates a fresh session. Neither changes editor text.

JavaScript variables persist between successful evaluations. Errors, deadlines,
or native commit failures reset both JavaScript and native engines to prevent
partially updated or stale state. A failed evaluation is not rolled back into
the previous session.

`console.log` and `console.error` appear in the console. Reported source locations
are clickable; completion and diagnostics are basic, not a language server or
debugger. Editor text, file path, and volume are recovered between launches,
with ten-second autosaving and a final save on normal exit. Recovery never
executes code automatically. Explicit `--file` overrides recovered editor text.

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

Notes are integer scale degrees, not MIDI numbers; `null` is a rest. Rhythm
durations are whole-note fractions: `1/4` is a quarter note, or 0.5 seconds at
120 BPM. Note and rhythm patterns cycle independently.

| Area | Supported API |
| --- | --- |
| Synths | `Synth(options)`, `Synth("preset", options)`, `Synth[1]` through `Synth[8]`, `Monosynth` |
| Oscillators | `sine`, `saw`, `square`, `triangle` |
| Constructor options | `gain`, `pan`, `attack`, `decay`, `sustain`, `release`, `hold`, `voices`, `waveform` |
| Approximate presets | `sine`, `square.perc`, `bassPad`, `cry`, `short` |
| Playing | `.note(degree)`, `.chord(degrees)`, `.note.seq(values, durations)`, `.note.tidal(text, duration)` |
| Controls | Mutable/sequenced/modulated `gain`, `pan`, `frequency`; `loudness` and `loudnessV` alias gain |
| Drums | `Kick()`, `Snare()`, `Hat()`, each with `.trigger(value)` and `.trigger.seq(values, durations)` |
| Samples | `Sampler("local.wav", options)`, with the same trigger interface |
| Effects | `Delay`, `Reverb`, `Filter`, `Distortion`; `.bus()`, `.connect(bus, gain)` |
| Effect controls | `mix`; filter `cutoff`; delay/reverb `feedback`, including `.seq` and LFO assignment |
| Theory | `Theory.root`: note name or MIDI root; `Theory.mode`: minor, major, dorian, pentatonic, chromatic, aeolian, ionian |
| Pattern tools | `Pattern(values).reverse().rotate(n).transpose(n).shuffle()`, `Euclid(pulses, steps, rotation)` |
| Modulation | `lfo(frequencyHz, amplitude, offset, waveform)`; `sine(frequencyHz, amplitude, offset)` for note patterns |
| Transport | `Clock.bpm`, `.time` in seconds, `.position` in whole notes, `.pause()`, `.resume()`, `.quantize`; `Out.gain` |

`Clock.quantize = 1/4` aligns new notes and note-sequence starts to a quarter-note
boundary; `1` aligns them to a whole-note boundary. It does **not** defer the
entire JavaScript evaluation, effect changes, or scene replacement.

Envelopes have a finite hold/gate; this version does not expose arbitrary
note-on/note-off control. Polyphony uses bounded voice stealing.

```javascript
var echo = Delay({ time: 0.3, feedback: 0.4, mix: 0.35 }).bus();
var pad = Synth[4]("bassPad", { gain: 0.1 }).connect(echo);
pad.chord([0, 2, 4, 7]);
Kick().trigger.seq(1, Euclid(4, 16));
```

Drum/sample triggers support `1` (play), `0` and `null` (rest), not fractional
velocity. Samples are decoded off the UI/audio threads from regular local WAV
files, up to 8 MiB, with validated mono/stereo PCM or float data. Relative sample
paths resolve beside the opened script, or against the working directory for
unsaved/bundled scripts. Other codecs and browser URLs are unsupported.

Effects are simple native implementations, not upstream equivalents. Synths
connect to one destination; effect chains must connect to a later-created live
effect or `Out`, preventing feedback routing cycles.

`synth.note.seq.stop()` stops sequencing but preserves the object.
`synth.stop()` / `.dispose()` retires it and frees its slot: create a new synth
instead of using the retired handle. `effect.stop()` retires its bus.
`Gibber.clear()` clears sound, effects, displayed geometry, and `onframe`, and
retires synth/effect handles, but does not reset JavaScript variables or tempo.

The Tidal-style parser supports integer notes, `~` rests, `[]` subdivisions,
`<>` alternation, and `*` repetition, with bounded expansion. It is not full
TidalCycles or Gibber's complete pattern language.

## Graphics and animation

```javascript
Gibber.clear();
var shape = Difference(Box(0.7), Sphere(0.85));
shape.material(Material("metal", [0.25, 0.55, 1])).render();
shape.rotation.seq([0, 45, 90, 135], 1/4);
Graphics.camera.pos.z = 6;
Graphics.camera.fov = 55;
Graphics.quality = "med";
```

Supported geometry is `Sphere(radius)`, `Box(x, y, z)` (half-sizes),
`Torus(radius, thickness)`, `Union`, `Difference`, `Intersection`,
`SmoothUnion(a, b, smoothing)`, and `Union2(...shapes)`.
Transforms are hierarchical: `.translate(x,y,z)`, uniform `.scale(n)`, and
`.rotate(degrees,x,y,z)`. `.color(r,g,b)` and `.material(Material(...))`
apply to the geometry subtree. Material names include plastic, metal, matte,
glow, red, blue, green, white, and gold.

Radius/size, `position.x/y/z`, and Y-axis `rotation` support native property
sequencing and LFOs. Camera control uses `Graphics.camera.pos.x/y/z`,
`.lookAt(x,y,z)`, `.fov`, and `Graphics.fog`.
`Graphics.quality` accepts `low`, `med`, or `high` (48/96/192 marching steps,
with preview edges capped at 384/640/960 physical pixels respectively).
The preview preserves aspect ratio and is cached between updates, rendering at
most approximately 30 times per second except when resized or shown/hidden.
Editor input redraws the cached image rather than rerunning the ray marcher.

`onframe = t => shape.rotate(t * 30, 0, 1, 0)` runs in the JavaScript worker
approximately 30 times per second. `t` is native transport seconds, not browser
wall time. Native graphics property sequencing uses the same musical clock as
audio, but display and subprocess latency mean graphics are not sample-accurate.
Pause freezes callbacks and musical animation.

## Headless validation and recording

```sh
./target/release/ribber check examples/demo.js
./target/release/ribber render examples/polyphony.js --seconds 10 --output demo.wav
```

These commands use the isolated worker and need no window, GPU, or audio device.
Recording produces stereo 48 kHz float32 WAV and refuses to overwrite an existing
file. Recording evaluates the script once; it does not execute `onframe` or
record graphics. Validation checks the supported script/command representation,
not compatibility with the complete upstream runtime.

## Architecture and limits

Rust handles the egui desktop UI, CPAL audio, fixed-capacity DSP/scheduling, and
wgpu CSG ray marching. Boa runs JavaScript in a separate Ribber subprocess using
a bounded JSON protocol. A background reader validates commands and loads WAV
data. The UI never waits for JavaScript execution.
Scene mutations targeting the same rendered root are combined into one snapshot
per evaluation or callback, preserving root changes and `Gibber.clear()` ordering.
Idle UI refresh is reduced; paused, unchanged previews are reused.

Execution has a two-second deadline checked by worker polling; Stop kills and
reaps the subprocess. Audio reset uses a generation counter, bypassing a full
queue. Audio receives immutable, reference-counted command batches; the UI
retains their roots so large batches do not overflow the audio stack or free
their storage in the callback. Sample roots are reclaimed on the UI after audio
acknowledges reset. Effect buffers are preallocated, with constant-time tail reset.

This is **process isolation, not an operating-system security sandbox**.
Only run trusted scripts: local WAV reads are intentionally available.

Limits include 16 active synths, eight voices per synth, eight effect buses,
64 pattern entries, 64 emitted commands per evaluation, four queued audio
batches, 64 retained sample buffers per session, 64 KiB script text, and a 2 MiB
protocol response. Geometry allows 32 unique nodes, 64 expanded nodes, and depth
16. Reset reclaims retained sample assets. Complex loops, repeated scene snapshots,
and deeply expanded patterns can hit these limits.

Not implemented: arbitrary Gibber compatibility, general signal-expression
transpilation/genish, MIDI, live audio input, collaboration, browser services,
full Tidal, arbitrary meshes, or upstream DSP/rendering equivalence.

## Checks and distribution

```sh
cargo fmt --all -- --check
cargo test --all-targets --locked --quiet
cargo clippy --all-targets --all-features --locked --quiet -- -D warnings
```

On a machine with a native GPU and audio device:

```sh
cargo test --all-targets --quiet -- --include-ignored
cargo run --quiet -- --smoke-test
```

The ignored GPU check verifies both a lit sphere and a CSG cut. The native smoke
test starts a silent sequenced synth, executes JavaScript, renders CSG frames,
and closes automatically without modifying editor recovery data.

Generate notices, then build packages with Python 3:

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli
cargo build --release --locked
cargo about generate --all-features --locked --fail packaging/licenses.hbs \
  -o target/THIRD_PARTY_LICENSES.html
python3 scripts/package.py
```

Use `--offline` with cargo-about when the dependency sources are cached.
Packages appear in fresh directories under `target/dist`, with SHA-256 checksums:
macOS `.app` inside a DMG plus portable ZIP; Linux portable tarball and `.deb`;
Windows portable ZIP and a per-user NSIS installer. Linux packaging needs
`dpkg-deb`; Windows packaging needs NSIS. Packages include examples, the pinned
reference, MIT license, dependency HTML notices, and embedded-font copyright and
license files. The Windows binary currently uses the console subsystem.

[`Native builds`](.github/workflows/build.yml) configures Linux/macOS/Windows
checks and release artifacts. Actual Windows/Linux builds remain unverified
until that workflow runs in a configured GitHub repository.
The macOS bundle is **ad-hoc signed, not Developer ID signed or notarized**;
downloaded distributions may be blocked by Gatekeeper. Public signed releases
still require signing credentials and platform verification. Windows installers
are also unsigned and may trigger SmartScreen warnings.

## License

Ribber's original code is [MIT licensed](LICENSE). Dependencies and embedded
fonts retain their own licenses; this is not an MIT relicensing of upstream
projects or third-party assets. Ribber is not affiliated with Gibber.
