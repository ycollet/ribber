use('hydra');
FFT.start();
var kick = Kick().trigger.seq(.5, 1/4);
osc(() => 20 + Math.sin(time) * 5, .1, 1)
  .kaleid(kick.follow(25, 2))
  .modulate(noise(FFT.follow(2, 500)), .1)
  .out();
