Gibber.clear();
Clock.bpm = 100;
Clock.quantize = 1/4;
Theory.root = "C3";
Theory.mode = "dorian";

var echo = Delay({ time: 0.3, feedback: 0.4, mix: 0.4 }).bus();
var pad = Synth[4]("bassPad", { gain: 0.1 });
pad.connect(echo).chord([0, 2, 4, 7]);
pad.pan = lfo(0.15, 0.8, 0);
pad.gain.seq([0.08, 0.12, 0.15, 0.1], 1/4);

var lead = Synth("cry", { pan: 0.5 });
lead.note.seq([7, 9, 11, 14], [1/4, 1/8, 1/8, 1/2]);
console.log("Dorian pad and melody");

Sphere(0.9).material(Material("metal", [0.4, 0.7, 1])).render();
