Gibber.clear();
Clock.bpm = 120;

var kick = Kick();
kick.trigger.seq(1, Euclid(3, 8));
var snare = Snare({ pan: -0.2 });
snare.trigger.seq([0, 1], 1/4);
var hat = Hat({ gain: 0.1, pan: 0.4 });
hat.trigger.seq([1, 0, 1, 1], 1/8);

var bass = Synth("square.perc", { gain: 0.1 });
bass.note.seq(Pattern([0, 2, 4, 7]).reverse().rotate(1), 1/8);
var melody = Synth({ gain: 0.08 });
melody.note.tidal("0 [2 4] ~ <7 9>");
console.log("Euclidean drums and Tidal-style melody");

var box = Box().render();
box.size.seq([0.5, 0.8, 1], 1/4);
box.rotation = lfo(0.1, 180, 0);
