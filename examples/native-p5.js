use('p5');
P5.draw((x) => {
  background(0);
  fill(255, 0, 0);
  rect(x += 5, height / 2 - 25, 50, 50);
  if (x > width) x = 0;
}, { x: 0 });
