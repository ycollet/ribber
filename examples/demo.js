// Run the whole script with Ctrl+Enter (Cmd+Enter on macOS).
// Notes are C minor scale degrees; durations are whole-note fractions.
Gibber.clear();
Clock.bpm = 110;

var bass = Synth({ waveform: "triangle", gain: 0.2, release: 0.2 });
bass.note.seq([0, 2, 4, 7, null, 4, 2, -1], 1/8);

var lead = Synth({ waveform: "sine", gain: 0.12, release: 0.3 });
lead.note.seq([7, 9, 11, 14], [1/4, 1/8, 1/8, 1/2]);

var sphere = Sphere(0.9).color(0.3, 0.7, 1).render();
