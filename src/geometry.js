function __ribberGeometry(value) {
  if(!value||!value.__node)throw new TypeError("Expected geometry");
  return value;
}
function Plane(normal=Vec3(0,1,0),distance=1) {
  const direction=__ribberChannels(normal,"plane normal",-1,1);
  const length=Math.hypot(...direction);
  if(length<1e-6)throw new RangeError("Plane normal must be non-zero");
  const shape=__ribberShape("plane",direction.map(value=>value/length));
  shape.__node.offset=__ribberNumber(distance,"plane distance",-20,20);
  return shape;
}
function Torus82(radius=.5,thickness=.1) {
  if(Array.isArray(radius)) {
    if(radius.length!==2||arguments.length>1)throw new TypeError("Torus82 expects two radii");
    [radius,thickness]=radius;
  }
  __ribberNumber(radius,"torus radius",.05,2);
  __ribberNumber(thickness,"torus thickness",.02,1);
  return __ribberShape("torus82",[radius,thickness,0]);
}
function Twist(child,amount=1) {
  __ribberGeometry(child);__ribberNumber(amount,"twist amount",-8,8);
  return __ribberShape("twist",[amount,0,0],[child]);
}
function Repeat(child,distance=Vec3(1)) {
  __ribberGeometry(child);
  if(typeof distance==="number")distance=Vec3(distance);
  const channels=__ribberChannels(distance,"repeat distance",.05,4);
  return __ribberShape("repeat",channels,[child]);
}
function Julia(fold=2) {
  __ribberNumber(fold,"Julia fold",0,16);
  return __ribberShape("julia",[fold,0,0]);
}
function Mandelbulb(fold=8) {
  __ribberNumber(fold,"Mandelbulb fold",1,16);
  return __ribberShape("mandelbulb",[fold,0,0]);
}
function RoundUnion(a,b,c=.2) {
  __ribberGeometry(a);__ribberGeometry(b);__ribberNumber(c,"rounding",0,2);
  return __ribberShape("roundunion",[c,0,0],[a,b]);
}
function RoundIntersection(a,b,c=.2) {
  __ribberGeometry(a);__ribberGeometry(b);__ribberNumber(c,"rounding",0,2);
  return __ribberShape("roundintersection",[c,0,0],[a,b]);
}
function StairsUnion2(...arguments_) {
  if(arguments_.length<4||arguments_.length>18)throw new RangeError("StairsUnion2 expects geometries, rounding, and stair count");
  const count=arguments_.pop(),rounding=arguments_.pop();
  __ribberNumber(rounding,"rounding",0,2);__ribberNumber(count,"stair count",1,32);
  if(!Number.isInteger(count))throw new RangeError("Stair count must be an integer");
  arguments_.forEach(__ribberGeometry);
  return arguments_.slice(1).reduce((a,b)=>__ribberShape("stairsunion",[rounding,count,0],[a,b]),arguments_[0]);
}
