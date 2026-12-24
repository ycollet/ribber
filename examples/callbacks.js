Gibber.compatibility = 'upstream'

run(() => { global.offset = 0 })

var bass = Synth('bass.hollow')
bass.note.seq([0, 3, 7, 10], 1/8)
bass.note[0].values.addFilter(args => {
  args[0] += global.offset
  args[1] = .5
  return args
})

var transpose = Seq({
  values: fn(() => { global.offset = (global.offset + 1) % 5 }),
  timings: 1
}).start()

var kick = Kick()
var drums = tr(() => {
  kick.trigger(.4 + Math.abs(Math.sin(time)) * .4)
  return 1/4
}, 'drums', { kick })
