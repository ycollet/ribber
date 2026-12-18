Gibber.clear();

var left = Torus(0.7, 0.18).material(Material("gold")).translate(-1.1, 0, 0);
var right = Difference(Box(0.7), Sphere(0.85))
  .material(Material("metal", [0.25, 0.55, 1]))
  .translate(1.1, 0, 0);
Union(left, right).render();

Graphics.camera.pos.z = 6;
Graphics.camera.fov = 55;
Graphics.fog = 0.01;
right.rotation.seq([0, 45, 90, 135], 1/4);
onframe = t => left.rotate(t * 30, 1, 1, 0);
console.log("Native CSG, musical property sequencing, and onframe");
