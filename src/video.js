const __ribberVideoLoaded=new Set();
const __ribberVideoGraphs=new WeakMap();
const __ribberSignalNoise=noise;
let __ribberVideoGeneration=0;
let __ribberVideoRects=0;
let __ribberDraw=null;
let __ribberVideoDimensions=null;
function __ribberResetVideo() {
  if(__ribberVideoDimensions) {
    for(const [name,descriptor] of Object.entries(__ribberVideoDimensions)) {
      if(descriptor)Object.defineProperty(globalThis,name,descriptor);else delete globalThis[name];
    }
    __ribberVideoDimensions=null;
  }
  __ribberVideoLoaded.clear();__ribberVideoGeneration++;__ribberVideoRects=0;__ribberDraw=null;
}
function __ribberVideoRequire(name) {
  if(!__ribberVideoLoaded.has(name))throw new Error("Call use('"+name+"') before native video commands");
}
function use(name) {
  if(arguments.length!==1 || (name!=="p5" && name!=="hydra"))
    throw new TypeError("Native use supports only 'p5' and 'hydra'; external libraries are excluded");
  if(name==="p5" && !__ribberVideoDimensions) {
    const dimensions={width:Object.getOwnPropertyDescriptor(globalThis,"width"),height:Object.getOwnPropertyDescriptor(globalThis,"height")};
    if(typeof width!=="undefined" || typeof height!=="undefined" ||
      Object.values(dimensions).some(descriptor=>descriptor && !descriptor.configurable))
      throw new TypeError("Native p5 requires free width and height names; existing variables are preserved");
    Object.defineProperties(globalThis,{
      width:{configurable:true,get:()=>800},height:{configurable:true,get:()=>600},
    });
    __ribberVideoDimensions=dimensions;
  }
  __ribberVideoLoaded.add(name);
  return Object.freeze({then(callback){
    if(typeof callback!=="function")throw new TypeError("Native use.then requires a function");
    callback(()=>{});return this;
  }});
}
function __ribberVideoDraw(kind,args) {
  __ribberVideoRequire("p5");
  const color=kind==="fill" || kind==="background";
  if(color ? args.length!==1 && args.length!==3 : args.length!==(kind==="rect"?4:2))
    throw new TypeError("Invalid native drawing arity");
  const values=Array.from(args,value=>__ribberNumber(value,"drawing value",color?0:-16384,color?255:16384));
  if(kind==="rect" && (values[2]<0 || values[3]<0))throw new RangeError("Rectangle sizes must be nonnegative");
  if(kind==="rect" && __ribberVideoRects===32)throw new RangeError("Native drawing supports at most 32 rectangles");
  __ribberCheckCommands(1);
  __ribberCommands.push({op:"videodraw",draw:{kind,values:values.concat(Array(4-values.length).fill(0)),count:values.length}});
  if(kind==="background")__ribberVideoRects=0;
  if(kind==="rect")__ribberVideoRects++;
}
function background(...args){__ribberVideoDraw("background",args);}
function fill(...args){__ribberVideoDraw("fill",args);}
function rect(...args){__ribberVideoDraw("rect",args);}
function translate(...args){__ribberVideoDraw("translate",args);}
const P5=Object.freeze({
  draw(callback,captures={}) {
    if(arguments.length<1 || arguments.length>2)throw new TypeError("P5.draw requires a callback and optional numeric captures");
    __ribberVideoRequire("p5");
    const program=callback===null?null:__ribberCompileNative(callback,captures,false,"drawing");
    if(program && program.captures.length)throw new TypeError("Native drawing captures numeric state, not instruments");
    __ribberCheckCommands(1);
    __ribberCommands.push({op:"videodrawing",program});__ribberDraw=callback;return P5;
  },
});
Object.defineProperty(globalThis,"draw",{get:()=>__ribberDraw,set:callback=>P5.draw(callback)});
function __ribberVideoInput(value,min,max) {
  const band=value && (typeof value==="object" || typeof value==="function")?__ribberAnalysisBands.get(value):null;
  if(band)return {kind:"band",mapping:band};
  if(__ribberIsAnalysisSource(value)) {
    const mapping=__ribberAnalysisMapping(value);
    return {kind:"analysis",source:mapping.source,multiplier:mapping.multiplier,offset:mapping.offset};
  }
  if(typeof value==="function")return {kind:"callback",program:__ribberCompileNative(value,{},false,"scalar")};
  return {kind:"control",control:__ribberControl(value,min,max)};
}
function __ribberVideoGraph(nodes,signalNoise=false) {
  if(nodes.length>16)throw new RangeError("Native video supports at most 16 graph nodes");
  const generation=__ribberVideoGeneration;
  const check=()=>{__ribberVideoRequire("hydra");if(generation!==__ribberVideoGeneration)throw new Error("This video graph was cleared");};
  const graph={
    kaleid(segments=4){
      check();if(arguments.length>1)throw new TypeError("kaleid accepts one argument");
      return __ribberVideoGraph(nodes.concat({kind:"kaleid",inputs:[__ribberVideoInput(segments,1,64)],children:[nodes.length-1]}));
    },
    modulate(other,amount=.1) {
      check();if(arguments.length<1 || arguments.length>2)throw new TypeError("modulate requires a graph and optional amount");
      const source=__ribberVideoGraphs.get(__ribberTarget(other));
      if(!source || source.generation!==generation)throw new TypeError("modulate requires a live native video graph");
      const offset=nodes.length;
      const right=source.nodes.map(node=>({...node,children:node.children.map(child=>child+offset)}));
      return __ribberVideoGraph(nodes.concat(right,{kind:"modulate",inputs:[__ribberVideoInput(amount,0,10)],
        children:[nodes.length-1,nodes.length+right.length-1]}));
    },
    out(){
      check();if(arguments.length)throw new TypeError("Native video supports one output; out takes no arguments");
      __ribberCheckCommands(1);__ribberCommands.push({op:"videograph",graph:{nodes}});return graph;
    },
  };
  if(signalNoise){graph.__signal=true;graph.expression={op:"noise"};}
  __ribberVideoGraphs.set(graph,{nodes,generation});
  return __ribberGuard(graph,"native video graph");
}
function osc(frequency=60,speed=.1,offset=0) {
  __ribberVideoRequire("hydra");if(arguments.length>3)throw new TypeError("osc accepts at most three arguments");
  return __ribberVideoGraph([{kind:"osc",children:[],inputs:[
    __ribberVideoInput(frequency,-1000,1000),__ribberVideoInput(speed,-16,16),__ribberVideoInput(offset,-16,16)]}]);
}
noise=function(scale=10,speed=.1) {
  if(!__ribberVideoLoaded.has("hydra"))return __ribberSignalNoise(...arguments);
  if(arguments.length>2)throw new TypeError("Video noise accepts at most two arguments");
  return __ribberVideoGraph([{kind:"noise",children:[],inputs:[
    __ribberVideoInput(scale,.01,1000),__ribberVideoInput(speed,-16,16)]}],arguments.length===0);
};
function hush() {
  __ribberVideoRequire("hydra");if(arguments.length)throw new TypeError("hush takes no arguments");
  __ribberCheckCommands(1);__ribberCommands.push({op:"videoclear"});__ribberDraw=null;__ribberVideoRects=0;
}
