# Upstream example compatibility tasks

## Scope and method

Audit date: **2026-12-19**. Ribber baseline: **`62ddcf0`**.

Reference: **Gibber 2.1.0**, commit
[`f4ec1cce11134ca793eb82b2d73d600b5834f4b2`](https://github.com/gibber-cc/gibber/tree/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples).
The directory is `playground/examples`, not the repository's root `examples`.
The committed application bundles remain the behavioral reference.

- Downloaded and read all **37 JavaScript files**.
- Verified every downloaded file against its upstream Git blob identifier.
- Ran each complete file through `target/release/ribber check` in a fresh process.
- Compared later calls and assignments against Ribber's implementation.
- Probed shared failures and silently ignored settings through the script worker.

**Results:** `acid.js` validates and produces 40 audio commands.
`keymappings.js` validates because it contains only comments.
The other **35 files fail whole-file validation**, including one upstream syntax error.
These counts do not measure complete behavioral compatibility.

Validation does not prove matching sound, graphics, asynchronous loading, or later frame behavior.
Tutorials often require separate selections, clearing between sections, or running later lines after earlier ones.
For example, `patternfilters.js` deliberately demonstrates a failing callback.
The inventory records the first failure, not every missing feature.
The task groups also cover later failures and silent differences.
The inventory preserves the original audit; the manifest tracks current validation.

Ribber must remain standalone and Rust-backed.
Native sound and graphics approximations are acceptable.
Do not introduce a browser runtime or silently enable network access.
Keep bounded resources, worker isolation, and allocation-free audio callbacks.
Check licenses before distributing external samples, sound banks, or copied fixtures.
FM means frequency modulation.
LFO means low-frequency oscillator.
WAV means Waveform Audio File Format.

## Complete file inventory

**Pass** means whole-file validation succeeded.
**Fail** means validation stopped at the listed first blocker.
**Source error** means the upstream file itself contains invalid JavaScript.

| Upstream file | Result | First blocker or qualification | Related tasks |
| --- | --- | --- | --- |
| [acid.js] | Pass | Native approximation; signal timing still needs review | T01, T02 |
| [arp.js] | Fail | Unsupported calls inside `gen` | T02, T04, T07, T11, T13 |
| [console.js] | Fail | Non-callable inspection method | T03, T23 |
| [creating.objects.js] | Fail | Missing `bleep` preset | T06-T09, T24 |
| [effects.js] | Fail | Missing `bleep` preset | T05, T07, T10 |
| [fractal_fun.js] | Fail | Missing `Blur` | T07, T12, T15, T18-T22, T28 |
| [freesound.js] | Fail | Missing `Freesound` | T10, T12, T16, T28 |
| [graphics.intro.js] | Fail | Missing `Twist` | T17, T18 |
| [graphics.lighting.js] | Fail | String material rejected | T17-T20 |
| [hydra.js] | Fail | Missing `use` | T03, T06, T15, T22, T27 |
| [intro.js] | Fail | Non-callable method in chained setup | T03, T04, T06, T13-T15 |
| [intro.tutorial.js] | Fail | Missing `Julia` | T07, T15, T18-T20, T24, T30 |
| [keymappings.js] | Pass | Comments only; passing does not validate shortcuts | T23, T24, T30 |
| [make.js] | Fail | Missing `Make` | T10, T11, T25 |
| [mapping.js] | Fail | Audio object rejected as sphere radius | T04, T07, T18-T22 |
| [meld.js] | Fail | Missing `Torus82` | T17-T20 |
| [modulation.js] | Fail | Upstream LFO argument order rejected | T02, T07, T11 |
| [monosynth.js] | Fail | Missing `btof` | T02, T04, T05, T07, T08, T12, T14 |
| [multithreaded.js] | Fail | Missing `run` | T07, T13, T26 |
| [newintro.js] | Fail | `Theory.mode = null` rejected | T02-T04, T07, T13-T15 |
| [p5.js] | Fail | Missing `use` | T07, T22, T27 |
| [pattern.js] | Pass | Native live patterns; worker snapshots exclude scheduled progress | T03, T07, T13, T14 |
| [patternfilters.js] | Fail | Missing `addFilter` | T13, T26, T30 |
| [picksomesamples.js] | Fail | Missing `bass.stab` preset | T02-T04, T07, T10, T13-T16 |
| [polyphony.js] | Fail | Undefined constructor/property | T02-T07, T14 |
| [random.js] | Fail | Unsupported calls inside `gen` | T04, T07, T08, T11, T12, T28 |
| [sampler.js] | Fail | Unsupported sampler/list operation | T04, T12, T14, T16, T28, T30 |
| [scales.tunings.js] | Fail | Missing theory mode | T02, T07, T09 |
| [sequencing.js] | Fail | Missing `bleep` preset | T03, T04, T07, T14, T15, T18, T20 |
| [sounddesign_envelopes.js] | Fail | Missing `Rndi` | T02, T06, T08, T10, T12 |
| [sounddesign_filters.js] | Fail | Undefined sequenced property | T04, T06, T08 |
| [sounddesign_oscillators.js] | Fail | Missing `bleep.echo` preset | T06-T08, T11, T24 |
| [soundfont.js] | Source error | Missing `}` at line 62 | T12, T14, T29, T30 |
| [steps.js] | Fail | Missing `EDrums` | T05, T07, T13, T15 |
| [temporalrecursion.js] | Fail | Missing `tr` | T02, T06, T12, T15, T16, T26, T28-T30 |
| [texture.js] | Fail | Missing callable texture method | T11, T17, T19, T20, T22 |
| [tidal.js] | Fail | Undefined constructor/property after earlier drum patterns | T06, T07, T15, T19-T21 |

## Priority 0: shared compatibility foundations

Complete these before expanding the number of constructors.

### T01: Build repeatable example coverage

- [x] Create a manifest containing all 37 paths, the pinned commit, and individual blob identifiers.
- [x] Add whole-file checks and separate executable tutorial cases.
- [x] Record expected source errors, deliberate failures, external assets, and unsupported integrations separately.
- [x] Add native timing, audio, and rendered-scene assertions for supported cases.

**Example:** preserve `acid.js` unchanged as a regression fixture.
**Acceptance:** every upstream file has a recorded disposition.
Passing checks must not hide ignored arguments or properties.
**Evidence:** [acid.js], [patternfilters.js], [soundfont.js].
**Dependencies:** T30 defines tutorial boundaries and source corrections.

**Implemented:** [manifest](compatibility/gibber/manifest.json), [original fixtures](compatibility/gibber/examples), and [coverage tests](tests/upstream.rs).
The manifest records 22 independent tutorial cases without changing upstream source.
Octave and sequence identifiers now work; unsupported graphics animation produces an explicit error.
The existing [acid regression](tests/features.rs) now uses the original fixture.
The [rendered tutorial test](src/graphics.rs) checks carved geometry and frame movement.
See [coverage commands](DOCUMENTATION.md#upstream-example-coverage) for offline and hardware-dependent checks.
T30's source defects and prerequisites are recorded, but its tutorial rewrites remain pending.
T02's signal-timing correction is now implemented below.

### T02: Correct musical time and signal timing

- [x] Resolve the `beats(period)` mismatch against the committed upstream implementation.
- [x] Separate a beat-driven ramp from beat-to-frequency conversion through `btof`.
- [x] Add `Clock.btos`, global `btos`, and the required sample-time conversions.
- [x] Verify envelope, delay, fade, and callback units individually.
- [x] Preserve phase across tempo changes and define pause/reset behavior.

**Example:** upstream uses `gen((1 - beats(4)) * 16)` as an arpeggio ramp.
Ribber now implements this ramp and corrects the already-valid acid example's modulation.
**Acceptance:** time traces match upstream semantics at two tempos and across a tempo change.
Document any intentional native approximation separately.
**Evidence:** [arp.js], lines 69-100; [polyphony.js], voice decay; [sounddesign_envelopes.js].

**Implemented:** [native signals](src/signals.rs), [timing helpers](src/bootstrap.js), and [native timing tests](src/engine.rs).
The pinned bundle defines `beats` through a unipolar `phasor(btof(period))`.
Both helpers capture tempo when created; existing signals retain their phase and speed after tempo changes.
Time-property sequences instead convert numeric values at each musical event.
Clock conversions use the actual device sample rate through the [isolated worker](tests/worker.rs).
Tests cover two tempos, tempo changes, envelope stages, delay taps, fades, callbacks, pause, and reset.
The [manifest](compatibility/gibber/manifest.json) now records `monosynth.js` reaching its next unsupported preset.
See [musical time and conversions](DOCUMENTATION.md#musical-time-and-conversions) for native differences and migration examples.
Full generated note patterns, drum envelope equivalence, and upstream ADSR controls remain separate tasks.

### T03: Complete sequence identity, delays, and lifecycle

- [x] Support `.seq(values, timings, sequenceId, startDelay)` without ignoring later arguments.
- [x] Replace only matching sequence identifiers; preserve concurrent sequences on the same target.
- [x] Expose sequence objects through entries such as `.note[0]`.
- [x] Add upstream-style `.stop()` that preserves reusable instruments.
- [x] Keep disposal explicit and cancel all relevant sequences during clear/reset.

**Example:** `syn.note.seq(0, 1/4, 0)` and `syn.note.seq(7, 1/8, 1)` must coexist.
**Completed:** native audio and graphics retain independent, bounded sequence entries.
Delays capture seconds, respect quantization, and survive tempo changes.
Sequence handles stop, restart, and clear independently.
Instruments and effect buses remain reusable after stopping.
Use `.dispose()` instead of old destructive `.stop()` calls.
The [manifest](compatibility/gibber/manifest.json) now checks concurrent identifiers as supported native behavior.
See [sequence identities and lifecycle](DOCUMENTATION.md#sequence-identities-and-lifecycle) for limits and migration examples.
**Evidence:** [sequencing.js], lines 29 and 77-104; [picksomesamples.js]; [console.js].
**Dependencies:** T02.

### T04: Sample generated patterns and per-note controls

- [x] Accept `gen(...)`, `sine(...)`, and callable generators as sequence values where upstream permits them.
- [x] Support omitted/null timings as note-triggered sampling where required.
- [x] Support generated chord arrays and sample-selection values.
- [x] Add the upstream `_` rest marker and define rests separately from zero-valued notes.
- [x] Define event ordering when note and control sequences fire together.

**Example:** `perc.cutoffV.seq(gen(.5 + cycle(6) * .45))`.
**Completed:** native graphs generate notes, chord arrays, properties, and sample choices without audio-thread JavaScript.
Pure zero-argument callable generators compile into the same bounded graphs.
Omitted/null synth-property timings sample once per played note, without advancing on rests.
Allocated voices retain their sampled loudness, filter controls, envelopes, and selected sample buffers.
Timed control events run first; simultaneous notes sample controls in registration order.
Local sample banks support eight WAV files; named catalogs remain T16 work.
Native note/chord timing defaults and unsupported generator operations remain explicit.
Compact scalar controls preserve the existing small-audio-stack limit.
See [generated patterns and per-note controls](DOCUMENTATION.md#generated-patterns-and-per-note-controls) for examples and limits.
**Evidence:** [arp.js], [polyphony.js], [newintro.js], [picksomesamples.js].
**Dependencies:** T02, T03, T11.

### T05: Finish effect chains and general buses

- [x] Support variadic `.fx.add(effect1, effect2)` and return the owning instrument for chaining.
- [x] Add `Bus2`, bus gain/pan, bus presets, and bus effect collections.
- [x] Support effect constructor `input` and instrument/kit `.disconnect()`.
- [x] Preserve multiple sends, shared ownership, route validation, and cleanup.

**Example:** `Synth().fx.add(Delay(), Reverb()).note(0)`.
**Completed:** variadic insertions validate their entire routing plan before changing the graph.
Collections return their owning synth, kit, or stereo bus.
General buses support native gain/pan automation and the pinned delay/reverb preset names.
Constructor inputs and disconnection work through existing effect chains.
Shared effects survive other owners and manual input connections.
Disposal reclaims unshared chains while preserving other sends and surviving effects.
General buses and effects share eight native slots.
Bus pan retains Ribber's existing convention; T06 covers upstream pan compatibility.
Reverb presets use documented native approximations; T10 retains the remaining effect controls.
See [effect chains and stereo buses](DOCUMENTATION.md#effect-chains-and-stereo-buses) for examples and limits.
**Acceptance:** chained calls retain their owner and every supplied effect reaches the native graph.
**Evidence:** [effects.js], lines 25-107; [monosynth.js]; [polyphony.js].
**Dependencies:** T03, T06.

### T06: Eliminate silent differences and define compatibility settings

- [x] Reject unsupported native properties and extra arguments instead of accepting ineffective assignments.
- [x] Audit constructor options and mutable properties separately.
- [x] Provide upstream pan semantics while preserving Ribber's existing native convention through an explicit setting.
- [x] Review default root, waveform, filtering, envelope, and voice settings against upstream.
- [x] Review safe limits that reject ordinary upstream examples.

**Completion:** unsupported constructor options, assignments, and extra arguments now fail explicitly.
Constructor validation precedes slot reservation.
Octave, waveform, filter selection, and filter modes now emit native updates.
Sustain level and direct-note hold support per-note control snapshots.
`Gibber.compatibility = "upstream"` selects upstream pan and wider bounded numeric ranges.
Objects capture their compatibility mode when created.
Native mode and native defaults remain unchanged.
The default audit documents root, oscillator, filter, envelope, and voice differences.
T08 extends the remaining filter models and envelope shapes.
Larger constructor families and storage limits remain T07 and T14 work.
See [compatibility settings](DOCUMENTATION.md#compatibility-settings) for supported controls, defaults, and limits.
**Examples:** `s.octave = -2` transposes new notes by two octaves.
Upstream pan uses `0` for left, `.5` for center, and `1` for right.
Ribber uses `-1`, `0`, and `1`.
Examples also use trigger strengths above `1`, saturation `150`, and notes beyond degree `28`.
**Acceptance:** every supported setting changes native behavior.
Unsupported settings report actionable errors.
Wider limits must preserve finite output, bounded storage, and existing native-mode behavior.
**Evidence:** [creating.objects.js], [polyphony.js], [hydra.js], [sounddesign_filters.js], [arp.js].

## Priority 1: native musical coverage

### T07: Add constructor families and missing preset catalogs

- [x] Add the used `Sine`, `FM`, `PolyFM`, `PolySynth`, `PolyMono`, `Pluck`, and `Conga` families.
- [x] Review documented families such as `PolyConga` and `PolyComplex` before advertising them.
- [x] Add constructor voice-count shorthand and static preset accessors such as `Reverb.space`.
- [x] Add `Synth.list()`, `FM.list()`, and inspectable preset metadata.
- [x] Implement native approximations for the missing named presets below.

| Family | Presets covered by this task |
| --- | --- |
| Synth | `bleep`, `bleep.echo`, `blank`, `bass.hollow`, `pwm.squeak` |
| Monosynth | `shinybass`, `bass`, `easyfx`, `bass.stab`, `lead`, `pluckEcho` |
| FM | `gong`, `perc`, `deepbass`, `bass`, `bass.electro` |
| Drums | Kick `deep`, `long`, `tight`; Snare `snappy` |
| Effects/buses | Distortion `earshred`; Bus2 `spaceverb`; `Freeverb` |

**Completion:** native Sine, FM, Pluck, and Conga now provide distinct sound models.
Polyphonic families default to four voices and retain the eight-voice native limit.
PolyConga uses the native membrane model.
PolyComplex remains unadvertised because its complex oscillator requires separate work.
Constructor shorthand, `maxVoices`, and stereo `spread` work through the native protocol.
Named accessors create fresh instruments or effects.
Preset lists and read-only metadata expose supported controls and effect ownership.
Every advertised catalog preset has a focused native audio regression.
Owned preset effects survive sharing and reclaim their slots after their last owner disappears.
Preset constructors reject insufficient effect or command capacity before reserving instrument slots.
Five unchanged tutorial selections now cover FM, Conga, Pluck, Bleep, and Earshred audio.
Original whole-file blockers remain explicit and their source bytes remain unchanged.
Native models, drum envelopes, distortion, and Freeverb retain documented approximations.
T08 expands Monosynth, PWM, envelopes, filters, and mutable FM controls.
Larger voice pools and per-voice object arrays remain T14 work.
See [constructor families and presets](DOCUMENTATION.md#constructor-families-and-presets) for controls, ownership, and limits.

**Example:** `FM[3]('perc').spread(.975)`.
Existing `acidBass2`, `rhodes`, `bassPad`, `cry`, and `square.perc` are not new tasks.
**Acceptance:** each advertised preset has documented controls, effect ownership, and a focused audible regression.
Do not replace missing presets with silent defaults.
**Evidence:** [arp.js], [effects.js], [monosynth.js], [newintro.js], [random.js].
**Dependencies:** T05, T06, T08, T14.

### T08: Expand oscillator, envelope, and filter controls

- [x] Add mutable waveform, pulse-width modulation, `pulsewidth`, and the `antialias` option.
- [x] Implement Monosynth's three oscillators and `detune2`/`detune3`.
- [x] Add FM feedback/index controls and Pluck's `blend`.
- [x] Add mutable attack, release, sustain time/level, `useADSR`, and envelope `shape`.
- [x] Add filter model/mode selection, bypass, and envelope-driven `filterMult`.
- [x] Separate loudness-driven envelope/timbre changes from final output gain.

**Example:** `Synth({useADSR:true, shape:'exponential'})`.
**Completion:** PWM, optional edge correction, and three-oscillator Monosynth now run through the native protocol.
FM ratio, index, feedback, and Pluck blend support assignments, sequences, generated signals, and fades.
Finite ADSR and linear/exponential envelopes capture settings for each note.
Sustain aliases follow captured compatibility mode and explicit ADSR selection.
Four distinct native filter models support modes, explicit bypass, and envelope-driven cutoff.
Loudness scales envelope and timbre stages independently of final gain.
Extended automation uses fixed heap-backed storage without expanding inline callback state.
Native default envelopes, gain, filtering, and storage limits remain unchanged.
Six unchanged tutorial selections cover oscillator, envelope, filter, and Monosynth behavior.
Creating objects and oscillator tutorials now validate as whole files.
Remaining whole-file blockers stay explicit without changing upstream source bytes.
Filters, envelope curves, and Pluck remain documented native approximations.
See [synthesis controls](DOCUMENTATION.md#synthesis-controls) for ranges, aliases, and approximations.
**Acceptance:** controls alter the intended synthesis stage and remain stable at supported extremes.
**Evidence:** [sounddesign_oscillators.js], [sounddesign_envelopes.js], [sounddesign_filters.js], [monosynth.js].
**Dependencies:** T02, T06.

### T09: Complete scales, tuning, and pitch entry

- [x] Add lydian, phrygian, mixolydian, locrian, and the required degree suffixes.
- [x] Support `Theory.mode = null` and `Theory.tuning`.
- [x] Implement the demonstrated `ji_12`, `pyth_12`, `bach2`, and `slendro` tunings.
- [x] Add constructor and mutable octave controls through T06.
- [x] Add direct-frequency `notef` and interpolated-degree `notec`.
- [x] Verify Roman-degree changes against the current scale rather than assuming minor-key offsets.

**Example:** `Theory.degree = 'IV7'` or `Synth().notec.seq([0, .25, .5], 1/8)`.
**Completion:** native modes now include lydian, phrygian, mixolydian, locrian, and pinned melodicminor.
Roman suffixes select minor, major, dorian, mixolydian, locrian, or pinned melodicminor.
Roman progressions retain the selected base mode and resolve later degrees against explicit mode changes.
Direct degree assignments apply immediately without creating implicit repeating sequences.
Octave prefixes preserve octave shifts in twelve-step and five-step tunings.
Four fixed tuning tables preserve ratios from the pinned upstream files without network access.
Null mode exposes tuning steps directly, including all five Slendro steps.
Direct-frequency and continuous-degree methods support native patterns, generators, rests, delays, and independent lifecycle handles.
Frequency notes bypass theory and instrument pitch overrides.
Native frequency regressions cover reference ratios, interpolation boundaries, and chord transitions.
Fixed heap-backed event storage and in-place instrument resets preserve small-stack callback safety.
Nine unchanged tutorial selections cover scales, tunings, suffixes, and pitch entry.
The whole scales and tunings tutorial now validates without changes.
Remaining newintro blockers remain explicit.
Native integer-note rules, root defaults, and storage limits remain unchanged.
See [scales, tuning, and pitch entry](DOCUMENTATION.md#scales-tuning-and-pitch-entry) for controls and reference data.
**Acceptance:** expected frequencies and chord transitions match reference calculations.
**Evidence:** [scales.tunings.js], [newintro.js], [creating.objects.js].
**Dependencies:** T02, T04, T06.

### T10: Add fades and the remaining effect controls

- [x] Add `.fade(start, end, measures)`, including null endpoints referencing the current value.
- [x] Support gain and loudness fades without conflating their synthesis effects.
- [x] Add `BitCrusher` with sequenced `sampleRate` and `bitDepth`.
- [x] Review mutable delay/reverb/distortion controls required by presets and tutorials.

**Example:** `bass.gain.fade(0, null, 8)`.
**Completion:** fades start when native commands commit and finish at their exact captured-duration boundary.
Null endpoints use the last JavaScript property value, including a previous fade's destination.
Fades stop competing property sequences while preserving restartable handles.
Gain scales final output; loudness also changes synthesis and filter strength.
BitCrusher uses bounded stereo sample holding and the pinned normalized quantization formula.
Sample rate and bit depth accept assignments, sequences, generators, and fades.
Delay exposes `wetdry` as a shared alias for `mix`.
Distortion exposes mutable drive, pregain, and postgain.
Reverb adds room size, damping, and independent dry and stereo wet controls.
Native reverb and distortion remain documented approximations.
Four unchanged tutorial selections cover bus effects and gain/loudness fades.
Whole-file execution reaches the eight-effect limit; independent tutorial sections run within the existing bounds.
The Make constructor, Clave, random generators, and external samples remain separate tasks.
Eight-effect callback tests preserve the 128 KiB stack limit.
See [fades and effect controls](DOCUMENTATION.md#fades-and-effect-controls) for timing, limits, and native differences.
**Acceptance:** ramps finish at exact musical boundaries without clicks or unbounded work.
**Evidence:** [effects.js], [make.js], [picksomesamples.js], [sounddesign_envelopes.js].
**Dependencies:** T02, T05, T08.

### T11: Expand bounded signal graphs and modulation routing

- [x] Add `accum`, `phasor`, `noise`, `sah`, and required arithmetic graph operations.
- [x] Add mutable/sequenced signal parameters such as `.p0`, `.p1`, and `.p3`.
- [x] Accept upstream's waveform-first LFO signature and its noise waveform.
- [x] Support `.connect(parameter)` for additive modulation of sequenced base values.
- [x] Support shared signals across audio and graphics with explicit sampling rules.

**Example:** `lfo('sine', 4, 40, 0).connect(syn.frequency)`.
**Acceptance:** graph bounds remain enforceable after parameter changes.
Tempo changes, random state, and shared graph phase have deterministic tests.
**Evidence:** [arp.js], [modulation.js], [random.js], [texture.js].
**Dependencies:** T02, T06.

Native graphs preserve phase and reject parameter updates outside consumer bounds.
Audio snapshots share values with graphics; graphics-only sessions use frame sampling.
Noise LFOs use deterministic, frequency-driven sample holding.
The manifest records unchanged tutorial selections and the remaining native arpeggio degree limit.
See [shared signals and additive modulation](DOCUMENTATION.md#shared-signals-and-additive-modulation).

### T12: Add random value and pattern generators

- [x] Add `rndf`, `rndi`, `Rndf`, and `Rndi`.
- [x] Support count, uniqueness, repeat allowance, and generated chord arrays.
- [x] Add array `.rnd()` for weighted random values and timings.
- [x] Keep one-time shuffling distinct from choosing a fresh value for each event.

**Example:** `Synth[4]('cry').chord.seq(Rndi(0, 10, 4), 2)`.
**Acceptance:** seeded cases reproduce sequences and impossible uniqueness requests report errors.
**Evidence:** [random.js], [sounddesign_envelopes.js], [freesound.js], [soundfont.js].
**Dependencies:** T04, T11.

Native events sample captured random streams without JavaScript calls or callback allocations.
Seeded checks cover notes, weighted timings, chords, properties, graphics, and shared signal parameters.
Stopping preserves random state; clearing reclaims sequence slots.
Fixed storage preserves the 128 KiB callback stack at 64-sequence capacity.
Lowercase helpers preserve pinned repeat defaults; impossible uniqueness requests fail explicitly.
Eleven unchanged selections extend the native compatibility corpus.
The whole Monosynth and envelope tutorials now validate.
The seeded random tutorial reaches its external Freesound dependency.
Sound bank assets and the unchanged Soundfont source defect remain separate blockers.
See [random values and patterns](DOCUMENTATION.md#random-values-and-patterns).

### T13: Make patterns live and sequence their transformations

- [x] Preserve pattern identity when arrays or Euclidean rhythms enter sequences.
- [x] Add range, invert, reverse, rotate, transpose, scale, set, store, switch, and reset.
- [x] Sequence transformations through `.rotate.seq(...)` and similar methods.
- [x] Expose sequence `.values` and `.timings` patterns.
- [x] Define how edits update already-running native sequences.

**Example:** `notes.transpose.seq(1, 1)` after `syn.note.seq(notes = [0, 1, 4, 5], 1/4)`.
**Acceptance:** transformations preserve phase, restore stored data, and affect only their intended sequences.
**Evidence:** [pattern.js], [newintro.js], [steps.js], [multithreaded.js].
**Dependencies:** T03, T04.

**Implemented:** [live pattern bank](src/live_patterns.rs), [array helpers](src/bootstrap.js), and native audio and graphics scheduling.
Transforms preserve absolute event phase and update every bound consumer without changing unrelated sequences.
Native schedules process due transformations in chronological order before consumer events.
Storage restores native data without resetting phase; numeric replacements reset the active range.
The unchanged pattern tutorial now validates, with five independent native audio cases.
The [manifest](compatibility/gibber/manifest.json) records 71 cases.
Tests cover identity, snapshots, ranges, Euclidean gates, generated sources, time units, and graphics.
A 128 KiB callback test exercises 64 consumers, 64 transformations, and maximum replacement storage.
Shared signal parameters retain their registered bounds until parameter updates or sequence registration expand them.
Steps, arbitrary callbacks, and missing constructors remain separate tasks.
See [live patterns](DOCUMENTATION.md#live-patterns) for worker snapshots, lifecycle rules, and limits.

### T14: Expose polyphonic voices and per-note controls

- [x] Add `maxVoices`, `.voices`, `.spread()`, and per-voice pan/control updates.
- [x] Add `loudnessV`, `cutoffV`, and `QV` with actual per-note behavior.
- [x] Distinguish bus controls from individual voice controls and their time units.
- [x] Review capacity limits for examples requesting more than eight voices.

**Example:** `perc.voices.forEach((voice, i) => voice.pan = i * .25)`.
Basic bounded polyphony and chord sequencing already work.
T04 now captures `loudnessV`, `cutoffV`, and `QV` separately for each new voice.
T14 adds stable voice controls, sample-based envelopes, timed sequences, signals, and fades.
Spread restores individual pans and stops their pan sequences.
Native instruments still reject counts above eight, including the twenty-voice Soundfont request.
The unchanged polyphony tutorial selections now cover voice controls, spread resets, and constructor-only counts.
**Acceptance:** per-note changes affect allocated voices without changing unrelated active notes.
**Evidence:** [polyphony.js], [intro.js], [temporalrecursion.js].
**Dependencies:** T02-T06, T08.

### T15: Complete drum kits, hexadecimal rhythms, and Steps

- [x] Add open/closed hats, clap, clave, conga, and the used drum presets.
- [x] Add `EDrums`, `.play(nameOrIndex)`, and addressable kit instruments.
- [x] Implement `Hex` rhythm masks and live transformations.
- [x] Add `Steps` for independent drum/note patterns with accents and hexadecimal strengths.
- [x] Support individual and whole-Steps transformations.

**Example:** `Steps({kd:'xX..', ch:'..xX'}, drums)`.
Native kits expose four or six instruments and share their existing effect chains.
Step strings capture independent hit strengths, including accents at 1.5 and hexadecimal fractions.
Native fixed-note targets preserve each track's pitch and velocity without worker callbacks.
Individual and group transformations reuse live pattern commands and snapshots.
Shared patterns transform once per group operation.
The unchanged polyphony tutorial now validates.
Steps tutorial sections validate independently; the whole file exceeds sixty-four commands.
Fractional trigger Tidal remains T21 work and blocks the whole intro example.
**Acceptance:** different pattern lengths produce the expected polyrhythms and accent strengths.
**Evidence:** [steps.js], [intro.js], [newintro.js], [tidal.js], [hydra.js].
**Dependencies:** T03, T06-T08, T13.

### T16: Complete local sampler and multisampler behavior

- [x] Treat sampler `.note(rate)` as playback speed, not a scale degree.
- [x] Add reverse playback, looping, rate signals/sequences, and normalized start/end controls.
- [x] Add file collections, directory loading, `.length`, `.pick`, and `.pickplay`.
- [x] Add sampler voice shorthand, `.spread`, and sample listing.
- [x] Define missing-file errors and decode/load limits before publishing a sampler.

**Example:** `s.note(-1)` plays the selected sample backward.
Native sampler notes capture per-voice speed; the parent's live rate multiplies it.
Regions, reverse playback, loops, and sample selection run without audio-thread loading.
Local collections preserve supplied order; directory banks sort immediate WAV files.
Banks support eight files and eight voices, with explicit decode and directory limits.
Missing or malformed files fail before publishing handles.
Tests use generated local WAV files and verify overlapping voices, boundaries, loops, and tuning-independent playback.
The callback-capacity test uses sixteen banks and sixty-four sequences on a 128 KiB stack.
Upstream remote URLs and unbundled named directories remain unsupported assets, not claimed compatibility.
**Acceptance:** local, licensed fixtures exercise selection, reverse, boundaries, and overlapping voices.
Loading and decoding must remain outside audio callbacks.
**Evidence:** [sampler.js], [freesound.js], [picksomesamples.js].
**Dependencies:** T04, T12, T14.

## Priority 2: native graphics and interaction

### T17: Complete materials, lighting, and scene settings

- [x] Accept string materials and add normal/yellow and other referenced presets.
- [x] Add `Vec3`, `Light`, custom Phong materials, multiple lights, and Fresnel controls.
- [x] Add `Background` and `Fog` with their demonstrated argument forms.
- [x] Add bounded `Blur` and `Invert` postprocessing.
- [x] Implement `Graphics.animate`, camera rotation, and graphics-only clear/stop.
- [x] Honor or explicitly reject render quality arguments and presets.

**Example:** `Sphere().material('white').render()`.
Native materials approximate Gibber lighting, with up to eight point lights and bounded Fresnel controls.
Blur and depth-threshold inversion process the cached preview.
Animation controls freeze graphics independently from audio.
Basic quality accepts low/med/high or integers one through three; T18 adds bounded fractal presets.
**Acceptance:** settings visibly affect the scene and do not silently ignore render arguments.
**Verification:** native uniform checks, animation/audio lifecycle tests, unchanged tutorial selections, and GPU pixel comparisons.
Plane and fractal geometry remain T18 work; postprocessing sequencing remains T20 work.
**Evidence:** [graphics.lighting.js], [meld.js], [sequencing.js].
**Dependencies:** T06.

### T18: Add missing geometry and deformation families

- [x] Add `Plane`, `Torus82`, `Twist`, and `Repeat`.
- [x] Add `RoundUnion`, `RoundIntersection`, and `StairsUnion2`.
- [x] Add Julia/Mandelbulb fractals and bounded fractal render settings.
- [x] Expose `.amount`, `.distance.x/y/z`, `.fold`, `.c`, and referenced child handles.

**Example:** `Repeat(Sphere(.1), .25).render()`.
Basic sphere/box/torus shapes, transforms, and constructive solid geometry already exist.
Native domain links preserve nested Repeat/Twist transformations without expanding geometry into repeated copies.
Fractals use bounded native distance estimates and explicit low/med/high fractal presets.
Child handles, direct edits, signals, and property sequences preserve live geometry identity.
**Acceptance:** each new distance function has geometric tests and a bounded native rendering case.
**Verification:** GPU distance samples and images cover every new family, including nested deformations.
Unchanged graphics introduction and lighting tutorials validate completely.
Texture-dependent scripts remain T19 work; remote samples remain T28 work.
**Evidence:** [graphics.intro.js], [fractal_fun.js], [mapping.js], [meld.js].
**Dependencies:** T17, T20.

### T19: Add procedural textures and bump mapping

- [x] Add `.texture()` and `Texture()` with inspectable mutable properties.
- [x] Implement truchet, dots, checkers, zigzag, stripes, cellular, and noise approximations.
- [x] Support scale, radius, strength, and animated time.
- [x] Add bounded bump mapping.

**Example:** `Sphere().texture('truchet').render()`.
**Acceptance:** texture properties accept supported sequences/signals and change native output.
Shared handles reuse native graphics controls and retire during graphics clear.
Native patterns remain approximations; bump sampling uses bounded displacement and rendering budgets.
**Verification:** CPU lifecycle tests, unchanged tutorial selections, native distance samples, and GPU pixel comparisons.
The unchanged meld, introduction, and sequencing tutorials now validate completely.
Arbitrary shader code, render quality ten, and instrument mapping remain unsupported.
**Evidence:** [texture.js], [mapping.js], [sequencing.js], [tidal.js].
**Dependencies:** T11, T17, T20.

### T20: Extend graphics sequencing and lifecycle

- [x] Sequence new geometry, texture, and scene controls without stale scene copies.
- [x] Support graphics `.stop()` and `Graphics.clear()` independently from audio.
- [x] Implement camera rotation and review numeric render-distance/quality arguments.
- [x] Preserve interactive editing, cached previews, and coalesced scene updates.

**Example:** `fractal.texture.scale.seq([2, 20, 50, 100], 1/4)`.
**Acceptance:** animation and sequencing remain responsive in split and overlay modes.
Clearing graphics must leave sound running.
Native camera, fog, blur, and inversion controls share geometry and texture sequencing machinery.
Scene snapshots preserve owned native values, including while graphics animation remains disabled.
Subtree stop includes attached shared textures without stopping sibling or scene sequences.
Postprocessing-only edits reuse cached geometry; repeated geometry edits remain coalesced.
Numeric quality accepts one through three; unsupported values fail explicitly.
**Verification:** native lifecycle tests, editable split/overlay tests, unchanged tutorial selections, and GPU cache/pixel comparisons.
**Evidence:** [sequencing.js], [texture.js], [graphics.lighting.js], [meld.js].
**Dependencies:** T03, T04, T17.

### T21: Expand the Tidal-style pattern language

- [x] Add `/` slowing, embedded Euclidean rhythms, random `|` branches, and `?` probability.
- [x] Support repetition counts used by examples, including `24`.
- [x] Add fractional property/trigger patterns; T15 supplies the missing drum tokens.
- [x] Preserve nested alternation, subdivision, repetition, rests, and parallel drum branches.
- [x] Report out-of-range controls explicitly, including the tutorial's cutoff value `1.5`.

**Example:** `drums.tidal('[kd, ch(3,8)] [sd, kd(5,9)]')`.
**Acceptance:** event traces match musical positions without unbounded pattern expansion.
Do not claim complete TidalCycles compatibility.
**Evidence:** [tidal.js], [intro.js], [soundfont.js].
**Dependencies:** T03, T06, T12, T15, T20.

#### Investigate reusable JavaScript pattern engines

Prefer [Gibber's tidal.pegjs](https://github.com/gibber-cc/tidal.pegjs) for Gibber compatibility.
It provides pattern parsing and time-based event queries.
[TidalJS](https://github.com/hexplus/tidaljs) is a separate implementation with a browser Web Audio layer.
Neither library currently loads directly into Ribber.
This proposal requires investigation, not immediate replacement of the native parser.

- [x] Compare extending Rust's parser with bundling `tidal.pegjs` inside the existing JavaScript worker.
- [x] Identify the parser version used by the pinned Gibber bundle before choosing a dependency revision.
- [x] Test the generated parser and its dependencies under Boa without browser globals or Node.js.
- [x] Define an adapter from queried pattern events to bounded native audio commands.
- [x] Preserve rational event times until conversion into native sample positions.
- [x] Define bounded query windows, event limits, look-ahead scheduling, and explicit overload errors.
- [x] Test tempo changes, pause/resume, pattern replacement, and clear/reset without duplicate or missed events.
- [x] Preserve existing `.tidal(...)` calls and avoid colliding with Ribber's `Pattern(values)` helper.
- [x] Compare upstream example event traces against both implementations before selecting a default.
- [x] Evaluate TidalJS's pattern-only layer separately if broader transformations are needed.
- [x] Keep Rust responsible for sound generation and final scheduling; do not run JavaScript in audio callbacks.
- [x] Bundle any accepted library locally; do not add automatic downloads or arbitrary library loading.
- [x] Verify licenses for the selected revisions, generated bundles, and dependencies; include required notices.

**Proposed example:** `TidalPattern('[0 [1 2]*4 <5 6 7> 8]').query(0, 1)`.
`TidalPattern` would be a new binding, not an existing Ribber function.
Both projects declare MIT licensing; verify the complete selected dependency set before distribution.
**Acceptance:** supported patterns produce correct native event traces offline, without browser audio or a Node.js runtime.
Integration must preserve worker deadlines, resource bounds, and existing native-pattern behavior.
**Decision:** use the independent, bounded MIT-licensed Rust compiler and native cycle queries.
Pinned Gibber module 265 contains Strudel code without a recoverable semantic version or independent license record.
The legacy JavaScript bundle needs a utility repair.
TidalJS's pattern-only layer works under Boa.
Neither reference engine ships with Ribber.
See [the documented comparison](DOCUMENTATION.md#javascript-engine-investigation) for revisions, traces, limits, and license findings.
**Verification:** native sample traces, shared stochastic drum choices, lifecycle tests, and unchanged tutorial selections.
All 64 sequences fit the existing 128 KiB audio-thread stack.
The complete introduction validates; the Tidal tutorial explicitly rejects cutoff 1.5 at line 83.

### T22: Add audio analysis and audiovisual mapping

FFT means fast Fourier transform, a method for measuring frequency content.

- [x] Add per-instrument/effect `.out(multiplier, offset, windowSize)` and required `__out` behavior.
- [x] Add `FFT.start`, configurable windows, bands, and low/mid/high analysis.
- [x] Allow supported graphics properties to receive audio sources directly.
- [x] Add `.map(source, multiplier, offset)` and mutable mapping controls.
- [x] Define analysis latency, smoothing, bounds, and effect-bus sampling.

**Example:** `sphere.radius.map(kick, 4, 1)`.
**Acceptance:** analyzed native audio drives geometry predictably without blocking either engine.
**Evidence:** [mapping.js], [fractal_fun.js], [hydra.js], [p5.js], [texture.js].
**Dependencies:** T06, T17-T20.

**Verification:** native source/effect taps, FFT traces, worker snapshots, clipping, replacement, stopping, and slot reuse.
All 24 source taps and eight FFT bands fit the existing 128 KiB audio-thread stack.
Allocation tracking confirms rendering and reset allocate and reclaim no analysis storage.
FFT processing uses at most 128 work steps per audio sample.
The complete unchanged mapping tutorial validates.
Thirteen unchanged selections verify native mappings, textures, FFT windows/bands, and numeric outputs.
Hydra, p5, and remote Freesound integrations remain separate tasks.
See [analysis timing and sampling](DOCUMENTATION.md#analysis-timing-and-sampling) for bounds, smoothing, latency, and tap positions.

### T23: Improve the native console and object inspection

- [x] Add instrument `.inspect()`, `Console.clear()`, and `Console.detail`.
- [x] Display grouped/collapsible messages and current supported properties.
- [x] Add the upstream console-clear shortcut without relying on browser developer tools.
- [x] Distinguish live native values from JavaScript getters retaining assignment-time values.

**Example:** `synth.inspect()` followed by `Console.clear()`.
Native inspections compare processed controls with JavaScript snapshots and show their capture time.
Automatic groups, bounded history, and Ctrl/Cmd+Backslash work without browser developer tools.
**Acceptance:** inspection exposes meaningful current state without unbounded messages or worker stalls.
**Evidence:** [console.js], [keymappings.js], [multithreaded.js].
**Dependencies:** T03, T06.

### T24: Adapt editor execution and keyboard controls

- [x] Add current-line and blank-line-block execution.
- [x] Distinguish immediate execution from whole-evaluation bar quantization.
- [x] Add emergency-clear, code visibility/background, font-size, and camera-control shortcuts.
- [x] Add property-aware completion after a period and keyboard navigation through suggestions.
- [x] Decide how native preload files work, with explicit consent before automatic execution.
- [x] Preserve existing Run behavior through documented controls or a compatibility setting.

**Example:** upstream `Ctrl+Enter` executes the current line when nothing is selected.
Ribber supports selection, current-line, and blank-line-block execution with native bar timing.
The Run button still evaluates the whole document immediately.
Registered preloads require approval each startup; saving and loading never execute them.
**Acceptance:** platform-specific shortcut tests cover selection, line, block, timing, and focused help/editor behavior.
**Evidence:** [intro.tutorial.js], [keymappings.js], [creating.objects.js], [sounddesign_oscillators.js].
**Dependencies:** T02, T03, T17, T23.

## Priority 3: advanced features and explicit decisions

These tasks need design decisions before implementation.
They must not compromise the standalone architecture or real-time audio safety.

### T25: Design bounded custom synth definitions

- [x] Define a native-supported subset of `Make` and `Gibberish.genish`.
- [x] Add named inputs and the demonstrated cycle/add/multiply graph operations.
- [x] Expose custom properties through sequences, fades, and connections.
- [x] Reject arbitrary unsupported graph construction explicitly.

**Example:** `Make({name:'Sine', type:'Ugen', properties:{frequency:220, gain:.25}, constructor: ...})`.
**Acceptance:** a vibrato sine graph renders natively with bounded memory and operation counts.
Ribber compiles constructor syntax without invoking JavaScript constructors.
Native graphs support eight named inputs, 32 nodes, and 16 nesting levels.
Tests cover the unchanged tutorial, vibrato samples, controls, connections, disposal, worker isolation, and audio-thread stack limits.
**Evidence:** [make.js].
**Dependencies:** T04, T10, T11.

### T26: Design callback sequences and temporal recursion

- [x] Define safe native alternatives for `run`, `global.main`, `fn`, `Seq`, and `tr`.
- [x] Add pattern filters with value, phase increment, and annotation phase.
- [x] Define serialized state, captured instruments, musical time, and callback replacement by name.
- [x] Add required math helpers and note loudness/duration arguments.
- [x] Define scheduling precision, execution budgets, cancellation, and worker failure behavior.

**Example:** `tr(() => { k.trigger(.5); return 1/4 }, 'test', {k})`.
Upstream executes arbitrary callbacks in its audio worklet.
Ribber must not reproduce this by running Boa inside the native audio callback.
**Acceptance:** timing guarantees are explicit and overloads report errors without audio-thread blocking.
Ribber compiles numeric callbacks into bounded native programs; Boa never runs during audio rendering.
Recurring deadlines follow musical time within one sample, including tempo changes.
Serialized captures, ordered filters, named replacement, and cancellation use fixed capacities.
Worker failures reset the native session; runtime errors cancel only the affected callback.
Tests cover pinned tutorials, rendered audio, worker isolation, execution budgets, and 128 KiB audio stacks.
Release builds, native startup, and graphics checks pass.
Browser callbacks and deliberately inaccessible captures remain documented negative cases.
**Evidence:** [multithreaded.js], [patternfilters.js], [temporalrecursion.js].
**Dependencies:** T02-T04, T13, T23.

### T27: Decide native alternatives for p5 and Hydra

- [x] Decide which 2D drawing and video-synthesis operations Ribber will support.
- [x] Define explicit supported `use(...)` extensions and loading/error behavior.
- [x] Consider native equivalents for p5 drawing callbacks and Hydra oscillator/noise/modulation chains.
- [x] Document browser-only features that remain excluded.

**Examples:** `draw = () => rect(100, 100, 50, 50)` and `osc().kaleid(4).out()`.
Do not download and execute arbitrary browser libraries as a shortcut.
**Acceptance:** supported examples run without a browser or external JavaScript runtime.
Unsupported integrations fail clearly.
Ribber supports native colors, rectangles, translation, and compiled drawing callbacks on a fixed canvas.
Native video supports oscillators, noise, kaleidoscopes, modulation, signals, and versioned audio analysis.
Only bundled p5 and Hydra alternatives load; browser libraries and arbitrary integrations remain excluded.
Drawing supports 32 rectangles; video supports sixteen stored nodes and 32 expanded visits.
Callbacks reuse the bounded native interpreter without executing JavaScript during rendering.
Coalesced video errors preserve the last valid frame and do not reset healthy audio.
Tests cover unchanged selections, rendered pixels, worker isolation, limits, name conflicts, and runtime failures.
Strict linting, full regressions, native graphics checks, release builds, and startup verification pass.
**Evidence:** [p5.js], [hydra.js].
**Dependencies:** T20, T22, T24.

### T28: Decide optional remote sample support

- [x] Decide whether URL samples and Freesound belong in the supported scope.
- [x] If accepted, define consent, authentication, query limits, progress, errors, and offline caching.
- [x] Review sample attribution, redistribution licenses, and supported audio codecs.
- [x] Support ID/text/options/raw-query forms and voice-count shorthand only after those decisions.
- [x] Provide local alternatives for browser/server-dependent tutorial instructions.

**Implemented:** optional native HTTPS downloads with per-request editor approval and a shared preparation command.
ID, text, options, raw queries, and one-to-eight voice shorthand reuse native sampler controls.
Banks contain one to eight sounds; larger requests fail without clipping.
Freesound credentials stay outside scripts; previews avoid original-download authentication.
Licensed, integrity-checked cache entries load offline; pending samples stay silent.
Native limits bound decoding, network work, cache size, and pending requests.
Cancellation and instrument tickets reject stale completions without resetting healthy audio.
Documentation explains codecs, attribution, API terms, and local WAV replacements.

**Example:** `Freesound({query:'beat', count:50})`.
No external credentials or network dependency should enter the default offline workflow.
**Acceptance:** denied access, missing assets, and unavailable services produce explicit errors.
Previously cached, licensed samples can work offline.
**Evidence:** [freesound.js], [sampler.js], [fractal_fun.js], [temporalrecursion.js].
**Dependencies:** T12, T16.

### T29: Decide native sound bank support

- [x] Decide supported sound bank formats and a native playback strategy.
- [x] Review bank licenses and distribution/download sizes.
- [x] Add instrument/bank selection, loading, listing, decay units, and polyphonic playback if accepted.
- [x] Review the twenty-voice piano request without silently clipping voice counts.

**Example:** `Soundfont('Acoustic Grand Piano', {bank:4})`.
The tutorial names Asprin, Chaos, FluidR3, GeneralUserGS, and JCLive banks.
These assets are not automatically covered by Ribber's MIT license.
**Acceptance:** licensed local banks play offline and expose bounded loading and voice behavior.
**Evidence:** [soundfont.js], [temporalrecursion.js].
**Dependencies:** T02, T07, T14, T16, T30.

**Completed:** Licensed local 16-bit SF2 banks use shared immutable data and Ribber's existing native voices.
Catalog selection, direct files, preset listing, loading, seconds-based decay, and one through eight voices work offline.
Twenty-voice requests fail before loading; banks remain separately licensed and unbundled.
Documentation records bank sizes, license findings, resource bounds, and incomplete SF2 synthesis features.
Synthetic-bank tests cover native playback, worker isolation, offline rendering, and allocation-free rendering on a 128 KiB stack.
Unchanged tutorial selections pass with local test banks; original source defects remain separately recorded.

### T30: Separate source defects and update native tutorial guidance

- [x] Record the missing closing brace in `soundfont.js`, line 62.
- [x] Record `s4,decay` at line 60 separately from the intended `s4.decay`.
- [x] Keep upstream source unchanged in audit fixtures; store corrections as explicit adaptations.
- [x] Identify placeholders, delayed sections, independent blocks, and deliberately failing examples.
- [x] Replace browser-console, server/CORS, and browser-shortcut instructions with native guidance.
- [x] Update `DOCUMENTATION.md` as tasks land, preserving the concise README.

**Example:** `Soundfont('Timpani', {bank:3})` corrects the syntax error without proving sound bank support.
CORS means Cross-Origin Resource Sharing, a browser access rule.
Native local-file examples do not need those browser-server instructions.
**Acceptance:** every adapted tutorial declares its prerequisites, changes, and supported execution boundaries.
`keymappings.js` must not count as implemented merely because its comments parse.
**Evidence:** [soundfont.js], [sampler.js], [keymappings.js], [patternfilters.js], [intro.tutorial.js].

**Completed:** Manifest schema two separates reference-only documents from executable validation.
Six native adaptations declare prerequisites, ordered source edits, and execution boundaries.
Tests distinguish syntax correction, licensed assets, property assignment, decay conversion, and delayed filter installation.
The corpus verifies all 37 original source hashes without modifying pinned files.
Native guidance replaces browser instructions and preserves deliberate failures and independent tutorial stages.
Offline help exposes the new guidance; the README remains unchanged at forty lines.

## Existing foundations to retain

- [x] Native validation of the unchanged acid example.
- [x] Bounded JavaScript worker process with explicit stack sizing.
- [x] Basic synths, integer note sequences, chords, and fractional drum triggers.
- [x] Multiple effect sends, acyclic routing, and shared effect ownership.
- [x] Local WAV decoding outside the audio callback.
- [x] Basic geometry, constructive solid geometry, and `onframe` animation.
- [x] Cached graphics previews and responsive background highlighting.
- [x] Editable code overlay, offline Markdown help, and native packaging.

These foundations do not imply full upstream compatibility.
For example, acid validation must remain separate from its native signal-timing assertions.

[acid.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/acid.js
[arp.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/arp.js#L24
[console.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/console.js#L41
[creating.objects.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/creating.objects.js
[effects.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/effects.js#L24
[fractal_fun.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/fractal_fun.js#L9
[freesound.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/freesound.js
[graphics.intro.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/graphics.intro.js
[graphics.lighting.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/graphics.lighting.js#L26
[hydra.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/hydra.js
[intro.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/intro.js
[intro.tutorial.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/intro.tutorial.js#L41
[keymappings.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/keymappings.js
[make.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/make.js
[mapping.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/mapping.js#L20
[meld.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/meld.js
[modulation.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/modulation.js#L30
[monosynth.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/monosynth.js
[multithreaded.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/multithreaded.js
[newintro.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/newintro.js
[p5.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/p5.js
[pattern.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/pattern.js
[patternfilters.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/patternfilters.js
[picksomesamples.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/picksomesamples.js
[polyphony.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/polyphony.js#L56
[random.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/random.js
[sampler.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/sampler.js
[scales.tunings.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/scales.tunings.js
[sequencing.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/sequencing.js#L29
[sounddesign_envelopes.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/sounddesign_envelopes.js
[sounddesign_filters.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/sounddesign_filters.js
[sounddesign_oscillators.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/sounddesign_oscillators.js
[soundfont.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/soundfont.js#L60-L62
[steps.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/steps.js
[temporalrecursion.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/temporalrecursion.js#L38
[texture.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/texture.js
[tidal.js]: https://github.com/gibber-cc/gibber/blob/f4ec1cce11134ca793eb82b2d73d600b5834f4b2/playground/examples/tidal.js
