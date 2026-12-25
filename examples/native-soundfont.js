// Keep soundfonts.json and the bank's original license beside this script.
const piano = Soundfont('Acoustic Grand Piano', { bank: 4, decay: 2 })
  .spread(.15);
piano.chord.seq([0, 2, 4, 6], 1/4);
