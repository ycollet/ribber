// Prepare this exact query through the samples command, or approve it in the editor.
// Use Sampler("kick.wav") instead when you already have a licensed local WAV.
var drums = Freesound[2]({ query: "kick", count: 2, max: 1, single: false });
drums.pick.seq([0, 1], 1 / 4);
drums.note.seq([1, 0.75], 1 / 4);
