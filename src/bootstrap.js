"use strict";

var __ribberCommands = [];
var __ribberSynths = Array(16).fill(null);
var __ribberEffects = Array(8).fill(null);
var __ribberShapeId = 0;
var __ribberRoot = null;
var __ribberPendingScene = null;
var onframe = null;

function __ribberBegin() {
  __ribberCommands = [];
  __ribberPendingScene = null;
}
function __ribberNumber(value, name, min, max) {
  if (typeof value !== "number" || !Number.isFinite(value) || value < min || value > max) {
    throw new RangeError(name + " must be a finite number in [" + min + ", " + max + "]");
  }
  return value;
}
function __ribberObject(value, name) {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new TypeError(name + " expects an options object");
  }
}
function __ribberArray(value, name) {
  if (value && Array.isArray(value.values)) value = value.values;
  if (!Array.isArray(value)) value = [value];
  if (!value.length || value.length > 64) throw new RangeError(name + " patterns must contain 1 to 64 entries");
  return value.slice();
}
function __ribberRhythm(value) {
  if (value && value.__euclid) {
    return {durations: value.durations.slice(), gates: value.gates.slice()};
  }
  const durations = __ribberArray(value, "duration");
  durations.forEach(n => __ribberNumber(n, "duration (whole-note fraction)", 1/1024, 16));
  return {durations, gates: durations.map(() => true)};
}
function __ribberDegree(n) {
  __ribberNumber(n, "scale degree", -28, 28);
  if (!Number.isInteger(n)) throw new RangeError("notes must be integer scale degrees");
  return n;
}
function __ribberControl(value, min, max) {
  if (value && value.__lfo) {
    __ribberNumber(value.frequency, "LFO frequency", 0, 100);
    __ribberNumber(value.offset - Math.abs(value.amplitude), "LFO minimum", min, max);
    __ribberNumber(value.offset + Math.abs(value.amplitude), "LFO maximum", min, max);
    return {kind:"lfo", modulation:{frequency:value.frequency, amplitude:value.amplitude, offset:value.offset, waveform:value.waveform}};
  }
  return {kind:"value", value:__ribberNumber(Number(value), "property", min, max)};
}
function __ribberProperty(object, name, initial, min, max, send) {
  let current = initial;
  const number = new Number(initial);
  number.valueOf = () => current;
  number.toJSON = () => current;
  number.toString = () => String(current);
  number.seq = (values, durations = 1/4) => {
    values = __ribberArray(values, name).map(value => __ribberNumber(Number(value), name, min, max));
    send({kind:"pattern", values, durations:__ribberRhythm(durations).durations});
    return object;
  };
  Object.defineProperty(object, name, {
    enumerable: true,
    get: () => number,
    set: value => {
      const control = __ribberControl(value, min, max);
      if (control.kind === "value") current = control.value;
      send(control);
    }
  });
}

var console = {
  log(...values) {
    const message = values.map(value => typeof value === "object" ? JSON.stringify(value) : String(value)).join(" ");
    if (message.length > 4096) throw new RangeError("Console messages must be at most 4096 characters");
    __ribberCommands.push({op:"log", message, error:false});
  },
  error(...values) {
    const message = values.map(String).join(" ");
    if (message.length > 4096) throw new RangeError("Console messages must be at most 4096 characters");
    __ribberCommands.push({op:"log", message, error:true});
  }
};

var Clock = {
  __bpm: 120, __time: 0, __position: 0, __running: true, __quantize: 0,
  get bpm() { return this.__bpm; },
  set bpm(value) { this.__bpm = __ribberNumber(value,"Clock.bpm",20,400); __ribberCommands.push({op:"tempo",bpm:value}); },
  get time() { return this.__time; },
  get position() { return this.__position; },
  get running() { return this.__running; },
  get quantize() { return this.__quantize; },
  set quantize(value) {
    __ribberNumber(value,"Clock.quantize",0,4);
    if (value !== 0 && value < 1/1024) throw new RangeError("quantize must be zero or at least 1/1024");
    this.__quantize = value;
    __ribberCommands.push({op:"quantize",value});
  },
  pause() { this.__running=false; __ribberCommands.push({op:"transport",running:false}); },
  resume() { this.__running=true; __ribberCommands.push({op:"transport",running:true}); }
};
var Theory = {
  __root:"C3", __mode:"minor",
  get root() { return this.__root; },
  set root(value) {
    if (typeof value !== "string" && !(Number.isInteger(value) && value >= 0 && value <= 127)) {
      throw new RangeError("Theory.root must be a note name or MIDI number");
    }
    this.__root=value; __ribberCommands.push({op:"root",value});
  },
  get mode() { return this.__mode; },
  set mode(value) {
    if (!["minor","major","aeolian","ionian","dorian","pentatonic","chromatic"].includes(value)) {
      throw new RangeError("Unsupported Theory.mode");
    }
    this.__mode=value; __ribberCommands.push({op:"scale",value});
  }
};
var Out = {
  __effect: null, __gain: 0.8,
  get gain() { return this.__gain; },
  set gain(value) { this.__gain=__ribberNumber(value,"Out.gain",0,1); __ribberCommands.push({op:"volume",value}); }
};

function lfo(frequency = 1, amplitude = 1, offset = 0, waveform = "sine") {
  __ribberNumber(frequency,"LFO frequency",0,100);
  __ribberNumber(amplitude,"LFO amplitude",-20000,20000);
  __ribberNumber(offset,"LFO offset",-20000,20000);
  if (!["sine","triangle","saw","square"].includes(waveform)) throw new RangeError("Unsupported LFO waveform");
  return {__lfo:true,frequency,amplitude,offset,waveform};
}
function sine(frequency = 1, amplitude = 7, offset = 0) {
  const modulation = lfo(frequency, amplitude, offset);
  __ribberNumber(offset-Math.abs(amplitude),"sine minimum",-28,28);
  __ribberNumber(offset+Math.abs(amplitude),"sine maximum",-28,28);
  return {__sine:true, modulation:{frequency,amplitude,offset,waveform:"sine"}};
}
function Pattern(values) {
  values = __ribberArray(values, "Pattern");
  const pattern = {
    values,
    reverse() { this.values.reverse(); return this; },
    rotate(amount = 1) {
      if (!Number.isInteger(amount)) throw new RangeError("rotation must be an integer");
      const offset=((amount % this.values.length)+this.values.length)%this.values.length;
      this.values=this.values.slice(offset).concat(this.values.slice(0,offset)); return this;
    },
    transpose(amount) {
      __ribberDegree(amount);
      this.values=this.values.map(value => value === null ? null : __ribberDegree(value+amount)); return this;
    },
    shuffle() {
      for (let i=this.values.length-1;i>0;i--) {
        const j=Math.floor(Math.random()*(i+1));
        [this.values[i],this.values[j]]=[this.values[j],this.values[i]];
      }
      return this;
    }
  };
  return pattern;
}
function Euclid(pulses, steps = 16, rotation = 0) {
  if (!Number.isInteger(pulses) || !Number.isInteger(steps) || !Number.isInteger(rotation) ||
      steps<1 || steps>64 || pulses<0 || pulses>steps) {
    throw new RangeError("Euclid requires integer pulses <= steps, with 1 to 64 steps");
  }
  const gates=Array.from({length:steps},(_,i)=>((i*pulses)%steps)<pulses);
  const offset=((rotation%steps)+steps)%steps;
  return {__euclid:true, durations:Array(steps).fill(1/steps), gates:gates.slice(offset).concat(gates.slice(0,offset))};
}

var __ribberPresets = {
  "sine": {waveform:"sine"},
  "square.perc": {waveform:"square",attack:0.002,release:0.1},
  "bassPad": {waveform:"saw",gain:0.1,attack:0.02,decay:0.1,sustain:0.65,release:0.35},
  "cry": {waveform:"sine",gain:0.12,decay:0.1,sustain:0.4,release:0.25},
  "short": {attack:0.002,release:0.05}
};
function Synth(preset = {}, options) {
  if (typeof preset === "string") {
    if (!Object.prototype.hasOwnProperty.call(__ribberPresets,preset)) throw new RangeError("Unsupported synth preset: "+preset);
    options=Object.assign({},__ribberPresets[preset],options || {});
  } else {
    if (options !== undefined) throw new TypeError("Second options argument is only supported with a preset name");
    options=preset;
  }
  __ribberObject(options,"Synth");
  const config=Object.assign({
    waveform:"sine",instrument:"synth",gain:0.15,pan:0,attack:0.01,decay:0,sustain:0,release:0.15,hold:0.2,voices:1
  },options);
  if (!["sine","saw","square","triangle"].includes(config.waveform)) throw new RangeError("Unsupported waveform");
  if (!Number.isInteger(config.voices) || config.voices<1 || config.voices>8) throw new RangeError("voices must be from 1 to 8");
  const id=__ribberSynths.findIndex(value=>value===null);
  if (id<0) throw new RangeError("At most 16 active synths; call synth.stop() to reclaim one");
  let alive=true;
  const check=()=>{ if (!alive) throw new Error("This synth was disposed; create a new synth"); };
  __ribberCommands.push({op:"create",id,config});
  function note(value) { check(); __ribberCommands.push({op:"note",id,value:__ribberDegree(value)}); return synth; }
  note.seq=function(values,durations=1/4) {
    check();
    let modulation=null;
    if (values && values.__sine) { modulation=values.modulation; values=[0]; }
    else values=__ribberArray(values,"note").map(value=>value===null ? null : __ribberDegree(value));
    const rhythm=__ribberRhythm(durations);
    __ribberCommands.push({op:"sequence",id,values,durations:rhythm.durations,gates:rhythm.gates,modulation});
    return synth;
  };
  note.seq.stop=()=>{check();__ribberCommands.push({op:"stop",id});return synth;};
  note.tidal=(pattern,duration=1)=>{check();__ribberCommands.push({op:"tidal",id,pattern,duration});return synth;};
  const synth={
    __id:id,
    note,
    chord(values) {
      check(); values=__ribberArray(values,"chord").map(__ribberDegree);
      if (values.length>config.voices) throw new RangeError("Chord exceeds the synth's configured voices");
      __ribberCommands.push({op:"chord",id,values}); return synth;
    },
    connect(destination=Out,gain=1) {
      check();
      if (!destination || (destination!==Out && (!destination.__alive() || destination.__effect===undefined))) {
        throw new TypeError("connect expects a live effect bus or Out");
      }
      __ribberCommands.push({op:"connect",id,effect:false,destination:destination.__effect,gain:__ribberNumber(gain,"connection gain",0,1)});
      return synth;
    },
    stop() {
      check(); alive=false; __ribberSynths[id]=null;
      __ribberCommands.push({op:"dispose",id}); return synth;
    },
    __retire() { alive=false; },
  };
  synth.dispose=synth.stop;
  for (const [property,min,max] of [["gain",0,1],["pan",-1,1],["frequency",20,10000]]) {
    __ribberProperty(synth,property,property==="frequency" ? 130.8128 : config[property],min,max,control=>{
      check(); __ribberCommands.push({op:"param",id,effect:false,parameter:property,control});
    });
  }
  Object.defineProperty(synth,"loudness",{get:()=>synth.gain,set:value=>{synth.gain=value;}});
  Object.defineProperty(synth,"loudnessV",{get:()=>synth.gain,set:value=>{synth.gain=value;}});
  __ribberSynths[id]=synth;
  return synth;
}
for (let voices=1;voices<=8;voices++) {
  Synth[voices]=(preset={},options)=>typeof preset==="string" ?
    Synth(preset,Object.assign({},options || {},{voices})) : Synth(Object.assign({},preset,{voices}));
}
function Monosynth(preset={},options) { return Synth(preset,options); }
function __ribberDrum(instrument,options) {
  const synth=Synth(Object.assign({instrument,attack:0.001,decay:0.02,release:instrument==="kick"?0.2:0.08,gain:0.2},options || {}));
  return __ribberTrigger(synth);
}
function __ribberTrigger(synth) {
  function trigger(value=1) {
    __ribberNumber(value,"trigger",0,1);
    if (value!==0 && value!==1) throw new RangeError("This release supports trigger values 0 (rest) or 1");
    if (value===1) synth.note(0); return synth;
  }
  trigger.seq=(values=1,durations=1/4)=>{
    const notes=__ribberArray(values,"trigger").map(value=>{
      if (value===null || value===0) return null;
      if (value!==1) throw new RangeError("Trigger patterns currently support 0, 1, and null");
      return 0;
    });
    return synth.note.seq(notes,durations);
  };
  trigger.seq.stop=synth.note.seq.stop;
  synth.trigger=trigger;
  return synth;
}
function Kick(options={}) { return __ribberDrum("kick",options); }
function Snare(options={}) { return __ribberDrum("snare",options); }
function Hat(options={}) { return __ribberDrum("hat",options); }
function Sampler(path,options={}) {
  if (typeof path!=="string" || !path.length || path.length>4096) throw new TypeError("Sampler expects a local WAV path");
  const synth=Synth(Object.assign({attack:0.001,decay:0,sustain:1,hold:10,release:0.02},options));
  __ribberCommands.push({op:"sample",id:synth.__id,path});
  return __ribberTrigger(synth);
}

function __ribberEffect(kind,options={}) {
  if (typeof options==="string") {
    if (options==="space" && kind==="reverb") options={feedback:0.85,mix:0.75};
    else if (options==="short" && kind==="delay") options={time:0.125,feedback:0.3,mix:0.35};
    else throw new RangeError("Unsupported effect preset");
  }
  __ribberObject(options,kind);
  const id=__ribberEffects.findIndex(value=>value===null);
  if (id<0) throw new RangeError("At most 8 active effect buses");
  const config=Object.assign({kind,time:0.25,feedback:0.35,mix:0.5,cutoff:1200,drive:2},options);
  let alive=true;
  const check=()=>{if(!alive)throw new Error("This effect was disposed");};
  const effect={
    __effect:id,__alive:()=>alive,__retire:()=>{alive=false;},
    bus(){check();return effect;},
    connect(destination=Out,gain=1){
      check();
      if (!destination || (destination!==Out && (!destination.__alive() || destination.__effect<=id))) {
        throw new RangeError("Effect chains must connect to a later-created live bus or Out");
      }
      __ribberCommands.push({op:"connect",id,effect:true,destination:destination.__effect,gain:__ribberNumber(gain,"connection gain",0,1)});
      return effect;
    },
    stop(){check();alive=false;__ribberEffects[id]=null;__ribberCommands.push({op:"effectstop",id});return effect;}
  };
  const properties=[["mix",0,1]];
  if(kind==="filter")properties.push(["cutoff",20,20000]);
  if(kind==="delay"||kind==="reverb")properties.push(["feedback",0,0.95]);
  for(const [property,min,max] of properties) {
    __ribberProperty(effect,property,config[property],min,max,control=>{
      check();__ribberCommands.push({op:"param",id,effect:true,parameter:property,control});
    });
  }
  __ribberEffects[id]=effect;
  __ribberCommands.push({op:"effect",id,config});
  return effect;
}
function Delay(options={}) {return __ribberEffect("delay",options);}
function Reverb(options={}) {return __ribberEffect("reverb",options);}
function Filter(options={}) {return __ribberEffect("filter",options);}
function Distortion(options={}) {return __ribberEffect("distortion",options);}

function Material(name="plastic",color) {
  const colors={red:[1,0.2,0.15],blue:[0.2,0.4,1],green:[0.2,0.8,0.3],white:[0.9,0.9,0.9],gold:[1,0.7,0.2]};
  if (!["plastic","metal","matte","glow",...Object.keys(colors)].includes(name)) throw new RangeError("Unsupported material");
  color=color || colors[name] || [0.3,0.7,1];
  if (!Array.isArray(color)||color.length!==3) throw new TypeError("Material color must contain three channels");
  color.forEach(value=>__ribberNumber(value,"color",0,1));
  return {color:color.slice(),roughness:name==="metal"?0.15:name==="matte"?0.9:0.4,emission:name==="glow"?0.7:0};
}
function __ribberCommitScene() {
  if (!__ribberRoot) return;
  if (__ribberPendingScene && __ribberPendingScene.root !== __ribberRoot) __ribberFlushScene();
  if (!__ribberPendingScene) {
    __ribberPendingScene = {root:__ribberRoot,index:__ribberCommands.length};
    __ribberCommands.push(null);
  }
}
function __ribberFlushScene() {
  if (!__ribberPendingScene) return;
  const pending=__ribberPendingScene;
  const nodes=[];
  const visited=new Set();
  function visit(shape) {
    if(visited.has(shape.__node.id))return;
    visited.add(shape.__node.id);
    if(visited.size>32)throw new RangeError("Scenes support at most 32 unique geometry nodes");
    shape.__children.forEach(visit);
    nodes.push({...shape.__node,position:shape.__node.position.slice(),rotation:shape.__node.rotation.slice(),
      parameters:shape.__node.parameters.slice(),color:shape.__node.color.slice(),children:shape.__children.map(child=>child.__node.id)});
  }
  visit(pending.root);
  __ribberCommands[pending.index]={op:"scene",root:pending.root.__node.id,nodes};
  __ribberPendingScene=null;
}
function __ribberShape(kind,parameters,children=[]) {
  const node={id:__ribberShapeId++,kind,parameters,position:[0,0,0],rotation:[0,0,0,1],scale:1,
    color:[0.3,0.7,1],roughness:0.4,emission:0};
  const shape={
    __node:node,__children:children,
    render(){__ribberRoot=shape;__ribberCommitScene();return shape;},
    translate(x=0,y=0,z=0){node.position=[x,y,z].map(n=>__ribberNumber(n,"position",-10,10));__ribberCommitScene();return shape;},
    scale(n){node.scale=__ribberNumber(n,"scale",0.05,4);__ribberCommitScene();return shape;},
    rotate(degrees=0,x=0,y=1,z=0){
      __ribberNumber(degrees,"rotation",-36000,36000);
      const length=Math.hypot(x,y,z);
      if(!Number.isFinite(length)||length<1e-6)throw new RangeError("Rotation axis must be finite and non-zero");
      const angle=degrees*Math.PI/360;
      node.rotation=[x/length*Math.sin(angle),y/length*Math.sin(angle),z/length*Math.sin(angle),Math.cos(angle)];
      __ribberCommitScene();return shape;
    },
    color(r,g,b){
      const color=[r,g,b].map(n=>__ribberNumber(n,"color",0,1));
      function apply(geometry){geometry.__node.color=color.slice();geometry.__children.forEach(apply);}
      apply(shape);__ribberCommitScene();return shape;
    },
    material(material){
      __ribberObject(material,"material");
      function apply(geometry){geometry.__node.color=material.color.slice();geometry.__node.roughness=material.roughness;geometry.__node.emission=material.emission;geometry.__children.forEach(apply);}
      apply(shape);__ribberCommitScene();return shape;
    }
  };
  function property(object,name,initial,min,max,change) {
    __ribberProperty(object,name,initial,min,max,control=>{
      if(control.kind==="value"){change(control.value);__ribberCommitScene();}
      __ribberCommands.push({op:"graphicparam",id:node.id,property:name,control});
    });
  }
  if(kind==="sphere"||kind==="torus")property(shape,"radius",parameters[0],0.05,2,n=>{node.parameters[0]=n;});
  if(kind==="box")property(shape,"size",parameters[0],0.05,2,n=>{node.parameters=[n,n,n];});
  shape.position={};
  for(const [index,name] of ["x","y","z"].entries())property(shape.position,name,0,-10,10,n=>{node.position[index]=n;});
  property(shape,"rotation",0,-36000,36000,()=>{});
  return shape;
}
function Sphere(radius=1){__ribberNumber(radius,"radius",0.05,2);return __ribberShape("sphere",[radius,0,0]);}
function Box(x=1,y=x,z=x){[x,y,z].forEach(n=>__ribberNumber(n,"box half-size",0.05,2));return __ribberShape("box",[x,y,z]);}
function Torus(radius=0.8,thickness=0.2){__ribberNumber(radius,"radius",0.05,2);__ribberNumber(thickness,"thickness",0.02,1);return __ribberShape("torus",[radius,thickness,0]);}
function __ribberCombine(kind,a,b,smoothing=0.2){
  if(!a||!a.__node||!b||!b.__node)throw new TypeError("CSG operations require two geometries");
  __ribberNumber(smoothing,"smoothing",0.01,2);
  return __ribberShape(kind,[smoothing,0,0],[a,b]);
}
function Union(a,b){return __ribberCombine("union",a,b);}
function Difference(a,b){return __ribberCombine("difference",a,b);}
function Intersection(a,b){return __ribberCombine("intersection",a,b);}
function SmoothUnion(a,b,smoothing=0.2){return __ribberCombine("smoothunion",a,b,smoothing);}
function Union2(...shapes) {
  if(shapes.length<2||shapes.length>16)throw new RangeError("Union2 requires 2 to 16 geometries");
  return shapes.slice(1).reduce((a,b)=>Union(a,b),shapes[0]);
}

var __ribberCamera={position:[0,0,5],target:[0,0,0],fov:50,fog:0.025,quality:2};
function __ribberCommitCamera(){__ribberCommands.push({op:"camera",camera:{...__ribberCamera,position:__ribberCamera.position.slice(),target:__ribberCamera.target.slice()}});}
var Graphics={camera:{pos:{},lookAt(x=0,y=0,z=0){__ribberCamera.target=[x,y,z].map(n=>__ribberNumber(n,"camera target",-20,20));__ribberCommitCamera();}}};
for(const [index,name] of ["x","y","z"].entries()){
  Object.defineProperty(Graphics.camera.pos,name,{get:()=>__ribberCamera.position[index],set:value=>{
    __ribberCamera.position[index]=__ribberNumber(value,"camera position",-20,20);__ribberCommitCamera();
  }});
}
Object.defineProperty(Graphics.camera,"fov",{get:()=>__ribberCamera.fov,set:value=>{__ribberCamera.fov=__ribberNumber(value,"field of view",10,120);__ribberCommitCamera();}});
Object.defineProperty(Graphics,"fog",{get:()=>__ribberCamera.fog,set:value=>{__ribberCamera.fog=__ribberNumber(value,"fog",0,0.2);__ribberCommitCamera();}});
Object.defineProperty(Graphics,"quality",{get:()=>["low","med","high"][__ribberCamera.quality-1],set:value=>{
  const index=["low","med","high"].indexOf(value);
  if(index<0)throw new RangeError("Graphics.quality must be low, med, or high");
  __ribberCamera.quality=index+1;__ribberCommitCamera();
}});

var Gibber={
  clear(){
    __ribberFlushScene();
    __ribberSynths.forEach(synth=>{if(synth)synth.__retire();});
    __ribberEffects.forEach(effect=>{if(effect)effect.__retire();});
    __ribberSynths.fill(null);__ribberEffects.fill(null);
    __ribberRoot=null;onframe=null;
    __ribberCommands.push({op:"clear"});
  }
};
