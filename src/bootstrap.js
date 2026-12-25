"use strict";

var __ribberCommands = [];
var __ribberSynths = Array(16).fill(null);
var __ribberEffects = Array(8).fill(null);
var __ribberShapeId = 0;
var __ribberRoot = null;
var __ribberPendingScene = null;
var onframe = null;
var __ribberSequences = [];
var __ribberSignals = [];
var __ribberSeed = Math.floor(Math.random()*4294967296);
var __ribberRandomState = __ribberSeed;
const _ = -987654321;
var __ribberCompatibility="native";
const __ribberTargets=new WeakMap();
const __ribberPublicTargets=new WeakMap();
const __ribberRandomSources=new WeakMap();
const __ribberLivePatterns=new WeakMap();
var __ribberPatternSlots=Array(256).fill(null);
function __ribberTarget(object){return __ribberTargets.get(object)||object;}
function __ribberPublic(object){return __ribberPublicTargets.get(object)||object;}
function __ribberArity(fn,name,maximum) {
  const check=args=>{if(args.length>maximum)throw new TypeError(name+" accepts at most "+maximum+" arguments");};
  return new Proxy(fn,{
    apply(target,receiver,args){check(args);return Reflect.apply(target,receiver,args);},
    construct(target,args,newTarget){check(args);return Reflect.construct(target,args,newTarget);}
  });
}
function __ribberMethod(fn,name,maximum) {
  if(__ribberTargets.has(fn))return fn;
  const guarded=__ribberGuard(fn,name);
  const method=maximum===undefined ? guarded : __ribberArity(guarded,name,maximum);
  __ribberTargets.set(method,fn);
  __ribberPublicTargets.set(fn,method);
  return method;
}
function __ribberGuard(object,name) {
  if(__ribberTargets.has(object))return object;
  if(__ribberPublicTargets.has(object))return __ribberPublicTargets.get(object);
  const limits={note:3,notef:3,notec:3,chord:3,trigger:1,tidal:2,connect:object.__gen?1:2,disconnect:object.__gen?1:0,stop:0,dispose:0,
    bus:0,render:2,texture:2,bump:2,translate:3,scale:1,rotate:4,color:3,material:1,lookAt:3,clear:0,
    pause:0,resume:0,start:1,play:1,btos:1,stob:1,mstos:1,btoms:1,toSamples:1,ms:1,samples:1,
    reverse:0,transpose:1,shuffle:0,spread:1,out:4,follow:3,map:3,inspect:0};
  for(const key of Object.keys(object)) {
    const descriptor=Object.getOwnPropertyDescriptor(object,key);
    if(typeof descriptor.value==="function" && !key.startsWith("__"))
      object[key]=__ribberMethod(descriptor.value,name+"."+key,limits[key]);
  }
  const proxy=new Proxy(object,{
    set(target,key,value){
      const descriptor=Object.getOwnPropertyDescriptor(target,key);
      if(typeof key==="string" && key.startsWith("__"))return Reflect.set(target,key,value,target);
      if(!descriptor)throw new TypeError("Unsupported "+name+" property: "+String(key)+". See DOCUMENTATION.md");
      if(!descriptor.set)throw new TypeError(name+"."+String(key)+" is read-only; use its supported methods");
      descriptor.set.call(proxy,value);return true;
    },
    defineProperty(target,key,descriptor){
      if(typeof key==="string" && key.startsWith("__"))return Reflect.defineProperty(target,key,descriptor);
      throw new TypeError("Cannot redefine "+name+"."+String(key));
    },
    deleteProperty(target,key){
      if(typeof key==="string" && key.startsWith("__"))return Reflect.deleteProperty(target,key);
      throw new TypeError("Cannot delete "+name+"."+String(key));
    }
  });
  __ribberTargets.set(proxy,object);
  __ribberPublicTargets.set(object,proxy);
  return proxy;
}
function __ribberOptions(options,name,allowed) {
  __ribberObject(options,name);
  for(const key of Object.keys(options)) {
    if(!allowed.includes(key))throw new TypeError("Unsupported "+name+" option: "+key+". See DOCUMENTATION.md");
  }
}
function __ribberLimits(compatibility) {
  return compatibility==="upstream" ? {degree:128,trigger:16,saturation:1000} : {degree:28,trigger:1,saturation:100};
}
function __ribberPan(control) {
  const signal=expression=>({op:"sub",left:{op:"mul",left:expression,right:{op:"constant",value:2}},
    right:{op:"constant",value:1}});
  switch(control.kind) {
    case "tidal":return {...control,scale:(control.scale??1)*2,bias:(control.bias??0)*2-1};
    case "value": return {...control,value:control.value*2-1};
    case "lfo": return {...control,modulation:{...control.modulation,
      amplitude:control.modulation.amplitude*2,offset:control.modulation.offset*2-1}};
    case "signal": return {...control,expression:signal(control.expression)};
    case "fade": return {...control,from:control.from*2-1,to:control.to*2-1};
    case "pattern": return {...control,values:control.values.map(value=>value===null?null:value*2-1),
      signal:control.signal?signal(control.signal):null,signals:control.signals.map(signal),
      binding:control.binding?{...control.binding,scale:control.binding.scale*2,bias:control.binding.bias*2-1}:null,
      random:{...control.random,generators:control.random.generators.map(generator=>
        ({...generator,scale:generator.scale*2,bias:generator.bias*2-1}))}};
    default: throw new TypeError("Unsupported pan control");
  }
}
function __ribberSetting(object,name,initial,validate,send) {
  let current=initial;
  Object.defineProperty(__ribberTarget(object),name,{
    enumerable:true,get:()=>current,set:value=>{validate(value);object.__check();send(value);current=value;}
  });
}
function __ribberScaleControl(control,scale) {
  const signal=expression=>({op:"mul",left:expression,right:{op:"constant",value:scale}});
  switch(control.kind) {
    case "tidal":return {...control,scale:(control.scale??1)*scale,bias:(control.bias??0)*scale};
    case "value":return {...control,value:control.value*scale};
    case "lfo":return {...control,modulation:{...control.modulation,
      amplitude:control.modulation.amplitude*scale,offset:control.modulation.offset*scale}};
    case "signal":return {...control,expression:signal(control.expression)};
    case "fade":return {...control,from:control.from*scale,to:control.to*scale};
    case "pattern":return {...control,values:control.values.map(value=>value===null?null:value*scale),
      signal:control.signal?signal(control.signal):null,signals:control.signals.map(signal),
      binding:control.binding?{...control.binding,scale:control.binding.scale*scale,bias:control.binding.bias*scale}:null,
      random:{...control.random,generators:control.random.generators.map(generator=>
        ({...generator,scale:generator.scale*scale,bias:generator.bias*scale}))}};
    default:throw new TypeError("Unsupported voice time control");
  }
}

function __ribberCallable(fn,build) {
  Object.defineProperty(fn,"__ribberBuild",{value:build});
  return fn;
}
function __ribberNextSeed() {
  __ribberRandomState=(Math.imul(__ribberRandomState,1664525)+1013904223)>>>0;
  return __ribberRandomState;
}
function __ribberRandomDescriptor(min,max,count,integer,can_repeat,seed) {
  if(typeof can_repeat!=="boolean")throw new TypeError("Random repeat allowance must be a boolean");
  const descriptor={min,max,count,integer,can_repeat,seed,scale:1,bias:0};
  __ribberRandom(JSON.stringify(descriptor),false);
  return descriptor;
}
function __ribberImmediateRandom(min,max,count,integer,canRepeat,array) {
  const descriptor=__ribberRandomDescriptor(min,max,count,integer,canRepeat,__ribberRandomState);
  const [values,state]=JSON.parse(__ribberRandom(JSON.stringify(descriptor),true));
  __ribberRandomState=state;
  return array?values:values[0];
}
function rndf(min=0,max=1,count,canRepeat=true) {
  return __ribberImmediateRandom(min,max,count===undefined?1:count,false,canRepeat,count!==undefined);
}
function rndi(min=0,max=1,count,canRepeat=true) {
  return __ribberImmediateRandom(min,max,count===undefined?1:count,true,canRepeat,count!==undefined);
}
function __ribberRandomCallable(min,max,count,integer,canRepeat) {
  const descriptor=__ribberRandomDescriptor(min,max,count,integer,canRepeat,__ribberNextSeed());
  return __ribberCallable(__ribberArity(function(){
    const [values,state]=JSON.parse(__ribberRandom(JSON.stringify(descriptor),true));
    descriptor.seed=state;
    return count===1?values[0]:values;
  },"random generator",0),()=>({__random:{...descriptor},__randomSource:descriptor}));
}
function Rndf(min=0,max=1,count=1,canRepeat=true) {
  return __ribberRandomCallable(min,max,count,false,canRepeat);
}
function Rndi(min=0,max=1,count=1,canRepeat=false) {
  return __ribberRandomCallable(min,max,count,true,canRepeat);
}
Object.defineProperty(Array.prototype,"rnd",{value:__ribberArity(function(){
  if(!Array.isArray(this) || !this.length || this.length>64)
    throw new RangeError("Random arrays require one to 64 entries");
  Object.defineProperty(this,"__ribberRandomSeed",{value:__ribberNextSeed(),writable:true,configurable:true});
  return this;
},"array.rnd",0)});
function __ribberRandomPattern(values) {
  if(values && Array.isArray(values.values))values=values.values;
  const random={generators:[],indices:[],values_seed:values && values.__ribberRandomSeed};
  __ribberRandomSources.set(random,[]);
  return random;
}
function __ribberRandomEntry(value,random,count=1,min=-1000000,max=1000000) {
  if(!value || !value.__random) {random.indices.push(null);return null;}
  if(value.__random.count>count)throw new RangeError("Random generator exceeds this sequence's value count");
  __ribberRandom(JSON.stringify(value.__random),false,min,max);
  const sources=__ribberRandomSources.get(random);
  const existing=value.__randomSource?sources.indexOf(value.__randomSource):-1;
  if(existing!==-1){random.indices.push(existing);return value.__random;}
  if(random.generators.length===8)throw new RangeError("Sequences support at most eight random generators");
  random.indices.push(random.generators.length);
  random.generators.push(value.__random);
  sources.push(value.__randomSource);
  return value.__random;
}
function __ribberRandomRhythm(random,rhythm) {
  return {...random,durations_seed:rhythm.random.durations_seed,duration_generator:rhythm.random.duration_generator};
}
function __ribberGeneratorValue(value) {
  if(typeof value!=="function")return value;
  if(!value.__ribberBuild)throw new TypeError("Sequence generators require a pure, zero-argument return expression");
  return value.__ribberBuild();
}
function __ribberGeneratedExpression(value) {
  if(value===null || value===_ || value && (value.__gen || value.__signal || value.__sine))return value;
  if(Array.isArray(value))return value.map(__ribberGeneratedExpression);
  return __ribberSignal("add",value,0);
}
function __ribberGenerated(value,min=-1000000,max=1000000) {
  value=__ribberGeneratorValue(value);
  if(value && value.__sine) {
    const m=value.modulation;
    value=__ribberSignal("add",m.offset,__ribberSignal("mul",cycle(m.frequency),m.amplitude));
  }
  if(value && value.__gen) { value.__bind(min,max);return value.__shared(); }
  if(value && value.__signal) return value.expression;
  return null;
}
function __ribberGeneratedValues(values,min=-1000000,max=1000000,musicalTime=false) {
  if(values && values.__callback!==undefined) {
    values.__check();
    const lower=musicalTime?min*(min>=0?400:20)/240:min;
    const upper=musicalTime?max*(max>=0?20:400)/240:max;
    const random=__ribberRandomPattern([0]);
    random.indices=[null];
    return {values:[Math.max(lower,Math.min(upper,musicalTime?1/4:0))],signal:null,signals:[],signal_indices:[null],
      random};
  }
  values=__ribberGeneratorValue(values);
  const random=__ribberRandomPattern(values);
  const signal=__ribberGenerated(values,min,max);
  if(signal)return {values:[0],signal,signals:[],signal_indices:[0],random};
  const signals=[],signal_indices=[];
  values=__ribberArray(values,"sequence").map(value=>{
    value=__ribberGeneratorValue(value);
    if(__ribberRandomEntry(value,random,1,
        musicalTime?min*(min>=0?400:20)/240:min,
        musicalTime?max*(max>=0?20:400)/240:max)) {signal_indices.push(null);return 0;}
    const generated=__ribberGenerated(value,min,max);
    signal_indices.push(generated ? signals.length : null);
    if(generated){signals.push(generated);return 0;}
    return value;
  });
  if(signals.length>8)throw new RangeError("Sequences support at most eight generated entries");
  return {values,signal:null,signals,signal_indices,random};
}

function __ribberSchedule(number=0,delay=0,extra=[]) {
  if(extra.length) throw new TypeError("seq expects values, timings, sequenceId, and startDelay");
  if(!Number.isInteger(number) || number<0 || number>7) {
    throw new RangeError("Sequence identifiers must be integers from 0 to 7");
  }
  return {number,delay:__ribberSeconds(delay,"sequence delay",0,120)};
}
function __ribberMatchesSequence(target,other) {
  if(target.kind==="synth") return target.id===other.id &&
    ["note","notef","notec","trigger","chord","tidal","param","voice","step","rate","pickplay"].includes(other.kind) && !other.effect;
  if(target.kind==="effect") return other.kind==="param" && other.effect && target.id===other.id;
  if(target.kind==="shape") return other.kind==="graphic" && target.id===other.id;
  return JSON.stringify(target)===JSON.stringify(other);
}
function __ribberRetireSequence(entry,release=true) {
  if(!__ribberSequences.includes(entry))return;
  if(entry.__patterns)for(const meta of entry.__patterns) {
    const oldAudio=meta.links.some(link=>link.audio),oldGraphics=meta.links.some(link=>link.graphics);
    meta.links=meta.links.filter(link=>link.entry!==entry);
    const audio=meta.links.some(link=>link.audio),graphics=meta.links.some(link=>link.graphics);
    if(oldAudio && !audio || oldGraphics && !graphics) {
      const releaseAudio=oldAudio&&!audio,releaseGraphics=oldGraphics&&!graphics;
      if(release) {
        const previous=__ribberCommands.at(-1);
        if(previous&&previous.op==="patternrelease"&&previous.audio===releaseAudio&&previous.graphics===releaseGraphics)
          previous.ids.push(meta.id);
        else __ribberCommands.push({op:"patternrelease",ids:[meta.id],audio:releaseAudio,graphics:releaseGraphics});
      }
      if(!audio)meta.nativeAudio=false;if(!graphics)meta.nativeGraphics=false;
    }
    if(!meta.links.length) {
      for(const transform of __ribberSequences.slice())
        if(transform.target.kind==="pattern" && transform.target.id===meta.id)__ribberRetireSequence(transform,release);
      __ribberPatternSlots[meta.id]=null;meta.id=null;meta.base=null;meta.nativeStored.clear();
    }
  }
  entry.__retire();
  const method=__ribberTarget(entry.method);
  if(method[entry.number]===entry) delete method[entry.number];
  __ribberSequences.splice(__ribberSequences.indexOf(entry),1);
}
function __ribberRetireSequences(matches,release=true) {
  for(const entry of __ribberSequences.slice()) {
    if(!matches(entry.target)) continue;
    __ribberRetireSequence(entry,release);
  }
}
function __ribberStopSequences(target) {
  for(const entry of __ribberSequences) {
    if(__ribberMatchesSequence(target,entry.target)) entry.__stop();
  }
  __ribberSequenceCommand(target,null,"stop");
}
function __ribberSequenceCommand(target,number,action,delay=0) {
  const custom=target.kind==="signal" && __ribberSignals[target.id].__custom===true;
  __ribberCommands.push({op:"sequencecontrol",target,number,action,delay,custom});
}
function __ribberRegisterSequence(method,target,schedule,sourceValues,sourceTimings,limits=null) {
  method=__ribberTarget(method);
  const previous=__ribberSequences.find(entry=>entry.number===schedule.number &&
    __ribberMatchesSequence(target,entry.target));
  const graphics=target.kind==="graphic";
  if(target.kind==="pattern") {
    if(!previous && __ribberSequences.filter(entry=>entry.target.kind==="pattern" &&
        (target.audio&&entry.target.audio || target.graphics&&entry.target.graphics)).length>=64)
      throw new RangeError("At most 64 pattern transformation sequences per output");
  } else if(!previous && __ribberSequences.filter(entry=>entry.target.kind!=="pattern" &&
      (entry.target.kind==="graphic")===graphics).length>=64) {
    throw new RangeError("At most 64 audio sequences and 64 graphics sequences; clear a sequence to reclaim it");
  }
  let alive=true,running=true;
  const check=()=>{if(!alive)throw new Error("This sequence was cleared or replaced");};
  let entry={
    method:__ribberPublic(method),target:__ribberGuard(target,"Sequence target"),number:schedule.number,__check:check,
    get isRunning(){return alive && running;},
    __retire(){alive=false;running=false;},
    __stop(){running=false;},
    stop(...extra){
      check();if(extra.length)throw new TypeError("Sequence stop expects no arguments");
      running=false;
      __ribberSequenceCommand(target,schedule.number,"stop");
      return entry;
    },
    start(delay=0,...extra){
      check();const timing=__ribberSchedule(schedule.number,delay,extra);
      if(!running){
        running=true;
        __ribberSequenceCommand(target,schedule.number,"start",timing.delay);
      }
      return entry;
    },
    clear(...extra){
      check();if(extra.length)throw new TypeError("Sequence clear expects no arguments");
      __ribberRetireSequence(entry);
      __ribberSequenceCommand(target,schedule.number,"clear");
      return entry;
    }
  };
  entry=__ribberGuard(entry,"Sequence");
  if(previous&&!limits){
    __ribberRetireSequence(previous);
  }
  __ribberSequences.push(entry);
  method[schedule.number]=entry;
  if(limits) {
    const values=__ribberPattern(sourceValues),timings=__ribberPattern(sourceTimings);
    const metas=[__ribberLivePatterns.get(values),__ribberLivePatterns.get(timings)];
    Object.defineProperties(__ribberTarget(entry),{
      values:{get:()=>values,enumerable:true},timings:{get:()=>timings,enumerable:true},
      __patterns:{value:[...new Set(metas)]}
    });
    const ids=metas.map((meta,index)=>{
      if(meta.id===null) {
        const id=__ribberPatternSlots.indexOf(null);
        if(id<0)throw new RangeError("At most 256 live patterns; clear sequences to reclaim them");
        meta.id=id;meta.base=__ribberPatternCopy(meta.values);__ribberPatternSlots[id]=meta;
      }
      const bounds=index===1?[1/1024,16]:limits.musicalTime?
        [limits.min*(limits.min>=0?400:20)/240,limits.max*(limits.max>=0?20:400)/240]:[limits.min,limits.max];
      meta.links.push({entry,audio:!graphics,graphics:graphics||target.kind==="signal",min:bounds[0],max:bounds[1],count:index===1?1:limits.count,
        timing:index===1,seconds:index===0&&!!limits.musicalTime,secondsMin:limits.min,secondsMax:limits.max});
      if(meta.nativeAudio || meta.nativeGraphics)__ribberPatternActivate(meta);
      return meta.id;
    });
    if(previous)__ribberRetireSequence(previous);
    if(sourceValues && sourceValues.__callback!==undefined) {
      if(graphics)throw new TypeError("Native fn sequences support audio targets only");
      sourceValues.__check();
    }
    return {values:ids[0],timings:ids[1],scale:1,bias:0,musical_time:!!limits.musicalTime,
      callback:sourceValues&&sourceValues.__callback!==undefined?sourceValues.__callback:null};
  }
  return null;
}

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
  const copy=value.slice();
  if(value.__ribberRandomSeed!==undefined)
    Object.defineProperty(copy,"__ribberRandomSeed",{value:value.__ribberRandomSeed});
  return copy;
}
function __ribberRhythm(value) {
  value=__ribberGeneratorValue(value);
  if(value && value.__random) {
    if(value.__random.count!==1)throw new RangeError("Timing generators require one value");
    __ribberRandom(JSON.stringify(value.__random),false,1/1024,16);
    return {durations:[1/4],gates:[true],random:{duration_generator:value.__random}};
  }
  if (value && value.__euclid) {
    return {durations: value.durations.slice(), gates: value.gates.slice(),random:{}};
  }
  const durations = __ribberArray(value, "duration");
  durations.forEach(n => __ribberNumber(n, "duration (whole-note fraction)", 1/1024, 16));
  return {durations, gates: durations.map(() => true),random:{durations_seed:durations.__ribberRandomSeed}};
}
function __ribberDegree(n,limit=28) {
  __ribberNumber(n, "scale degree", -limit, limit);
  if (!Number.isInteger(n)) throw new RangeError("notes must be integer scale degrees");
  return n;
}
function __ribberControl(value, min, max) {
  if (value && value.__gen) {
  value.__bind(min,max);
  return {kind:"signal", expression:value.__shared()};
  }
  if (value && value.__lfo) {
    __ribberNumber(value.frequency, "LFO frequency", 0, 100);
    __ribberNumber(value.offset - Math.abs(value.amplitude), "LFO minimum", min, max);
    __ribberNumber(value.offset + Math.abs(value.amplitude), "LFO maximum", min, max);
    return {kind:"lfo", modulation:{frequency:value.frequency, amplitude:value.amplitude, offset:value.offset, waveform:value.waveform}};
  }
  return {kind:"value", value:__ribberNumber(Number(value), "property", min, max)};
}
function __ribberTimeControl(value,min,max) {
  if(value && value.__gen) {
    const scale=60/Clock.bpm;
    value.__bind(min/scale,max/scale);
    const scaled=__ribberSignal("mul",
      {__signal:true,expression:value.__shared()},scale);
    return __ribberControl(gen(scaled),min,max);
  }
  if(value && value.__lfo) {
    return __ribberControl(Object.assign({},value,{
      amplitude:value.amplitude*60/Clock.bpm,
      offset:value.offset*60/Clock.bpm
    }),min,max);
  }
  return {kind:"value",value:__ribberSeconds(value,"time property",min,max)};
}
function __ribberProperty(object, name, initial, min, max, send, musicalTime=false,target=null,callable=false,mapControl=value=>value) {
  let current = initial;
  const number = callable ? __ribberArity(function(value){object[name]=value;return __ribberPublic(object);},name,1) : new Number(initial);
  const mapping=target && target.kind==="graphic" ? __ribberMappingProperty(number,object,target,name,min,max) : null;
  number.valueOf = () => current;
  number.toJSON = number.valueOf;
  number.toString = () => String(number.valueOf());
  Object.defineProperty(number,"__setSnapshot",{value:value=>{current=value;}});
  if(target && ["param","graphic","signal"].includes(target.kind))
    Object.defineProperty(number,"__modulationTarget",{value:{target,min,max,check:()=>object.__check && object.__check(),
      prepare:object.__prepare ? (id,bounds,connect)=>object.__prepare(name,id,bounds,connect) : null,
      scale:name==="pan" && object.__compatibility==="upstream"?2:1}});
  number.seq = (values, durations = null,sequenceId=0,startDelay=0,...extra) => {
    const sourceValues=values,sourceTimings=durations===null?1/4:durations;
    const schedule=__ribberSchedule(sequenceId,startDelay,extra);
    const generated=__ribberGeneratedValues(values,min,max,musicalTime);
    const {signal,signals,signal_indices}=generated;
    values=generated.values;
    const whole_notes=[];
    values = values.map((value,index) => {
      if(value===_ || value===null){whole_notes.push(false);return null;}
      if(signal_indices[index]!==null || generated.random.indices[index]!==null){whole_notes.push(musicalTime);return 0;}
      const wholeNotes=musicalTime && typeof value==="number";
      whole_notes.push(wholeNotes);
      return wholeNotes ? __ribberNumber(value,name,0,10)
        : musicalTime ? __ribberSeconds(value,name,min,max)
        : __ribberNumber(Number(value),name,min,max);
    });
    const note_triggered=durations===null && target.kind==="param" && !target.effect;
    const rhythm=__ribberRhythm(durations===null?1/4:durations);
    const control={kind:"pattern", values, durations:rhythm.durations,
      whole_notes,schedule,signal,signals,signal_indices,note_triggered,
      random:__ribberRandomRhythm(generated.random,rhythm),gates:rhythm.gates};
    if(object.__check)object.__check();
    control.binding=__ribberRegisterSequence(number,target,schedule,sourceValues,sourceTimings,
      {min,max,count:1,musicalTime});
    send(mapControl(control));
    if(mapping)mapping.clear();
    return __ribberPublic(object);
  };
  number.seq.stop=__ribberArity(()=>{if(object.__check)object.__check();__ribberStopSequences(target);return __ribberPublic(object);},name+".seq.stop",0);
  // Build wrappers only when used to preserve worker deadlines for large kits.
  Object.defineProperty(number,"tidal",{configurable:true,get(){
    const tidal=__ribberArity((source,duration=1)=>{
      if(!target||!["param","graphic","voice"].includes(target.kind))throw new TypeError("Tidal requires an audio or graphics property");
      if(typeof source!=="string")throw new TypeError("Tidal expects a pattern string");
      if(object.__check)object.__check();
      duration=__ribberNumber(duration,"Tidal cycle duration",1/64,16);
      __ribberValidateTidal(source,musicalTime?min*400/240:min,musicalTime?max*20/240:max,duration);
      __ribberRegisterSequence(number,target,{number:0,delay:0});
      send(mapControl({kind:"tidal",source,duration,seed:__ribberNextSeed(),musical_time:musicalTime}));
      if(mapping)mapping.clear();
      return __ribberPublic(object);
    },name+".tidal",2);
    Object.defineProperty(number,"tidal",{value:tidal});
    return tidal;
  }});
  number.fade = (from=object.__compatibility==="upstream"?0:null,
    to=object.__compatibility==="upstream"?1:null,duration=object.__compatibility==="upstream"?4:1,...extra) => {
    if(extra.length && !(extra.length===1 && extra[0]===0)) {
      throw new RangeError("Delayed fades are not supported; use at most three arguments");
    }
    from=from===null ? current : musicalTime ? __ribberSeconds(from,name,min,max)
      : __ribberNumber(Number(from),name,min,max);
    to=to===null ? current : musicalTime ? __ribberSeconds(to,name,min,max)
      : __ribberNumber(Number(to),name,min,max);
    const seconds=__ribberSeconds(duration,"fade duration",1/384000,120);
    if(object.__check)object.__check();
    for(const entry of __ribberSequences)
      if(__ribberMatchesSequence(target,entry.target))entry.__stop();
    send(mapControl({kind:"fade",from,to,seconds}));
    if(mapping)mapping.clear();
    current=to;
    return __ribberPublic(object);
  };
  const publicNumber=__ribberGuard(number,name);
  Object.defineProperty(__ribberTarget(object), name, {
    enumerable: true,
    get: () => {if(object.__check)object.__check();return publicNumber;},
    set: value => {
      if(mapping && __ribberIsAnalysisSource(value))return mapping.set(value);
      const control = musicalTime
        ? __ribberTimeControl(value,min,max)
        : __ribberControl(value, min, max);
      const previous=current;
      if (control.kind === "value") current = control.value;
      try {send(mapControl(control));} catch(error) {current=previous;throw error;}
      if(mapping)mapping.clear();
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
  __bpm: 120, __time: 0, __position: 0, __running: true, __quantize: 0, __sampleRate:48000,
  get bpm() { return this.__bpm; },
  set bpm(value) { this.__bpm = __ribberNumber(value,"Clock.bpm",20,400); __ribberCommands.push({op:"tempo",bpm:value}); },
  get time() { return this.__time; },
  get position() { return this.__position; },
  get running() { return this.__running; },
  get sampleRate() { return this.__sampleRate; },
  btos(value) { return __ribberNumber(value,"quarter notes",0,1000000)*60/this.bpm*this.sampleRate; },
  stob(value) { return __ribberNumber(value,"samples",0,1e12)/this.sampleRate*this.bpm/240; },
  mstos(value) { return __ribberNumber(value,"milliseconds",0,1000000)/1000*this.sampleRate; },
  btoms(value) { return __ribberNumber(value,"quarter notes",0,1000000)*60000/this.bpm; },
  toSamples(value=0) { return time(value); },
  ms(value) { return ms(value); },
  samples(value) { return samples(value); },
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
function btos(value) { return Clock.btos(value); }
function stob(value) { return Clock.stob(value); }
function mstos(value) { return Clock.mstos(value); }
function btoms(value) { return Clock.btoms(value); }
function btof(period=1) {
  if(period instanceof Number) period=Number(period);
  return Clock.bpm/60/__ribberNumber(period,"beat period",1/64,1024);
}
function ms(value) { return {type:"ms",value:__ribberNumber(value,"milliseconds",0,1000000)}; }
function samples(value) { return {type:"samples",value:__ribberNumber(value,"samples",0,1e12)}; }
function time(value=0) {
  if(typeof value==="number") return Clock.btos(__ribberNumber(value,"whole notes",0,1000000)*4);
  if(value && value.type==="ms") return Clock.mstos(value.value);
  if(value && value.type==="samples") return __ribberNumber(value.value,"samples",0,1e12);
  throw new TypeError("Time expects a whole-note fraction, ms(value), or samples(value)");
}
function __ribberSeconds(value,name,min,max) {
  return __ribberNumber(time(value)/Clock.sampleRate,name,min,max);
}
var Theory = {
  __root:"C3", __mode:"minor", __tuning:"et",
  get root() { return this.__root; },
  set root(value) {
    if (typeof value !== "string" && !(Number.isInteger(value) && value >= 0 && value <= 127)) {
      throw new RangeError("Theory.root must be a note name or MIDI number");
    }
    this.__root=value; __ribberCommands.push({op:"root",value});
  },
  get mode() { return this.__mode; },
  set mode(value) {
    if (![null,"minor","major","aeolian","ionian","dorian","phrygian","lydian","mixolydian",
        "locrian","melodicminor","pentatonic","chromatic"].includes(value)) {
      throw new RangeError("Unsupported Theory.mode");
    }
    this.__mode=value; __ribberCommands.push({op:"scale",value});
  },
  get tuning() { return this.__tuning; },
  set tuning(value) {
    if(!["et","ji_12","pyth_12","bach2","slendro"].includes(value))
      throw new RangeError("Unsupported Theory.tuning; use et, ji_12, pyth_12, bach2, or slendro");
    this.__tuning=value;__ribberCommands.push({op:"tuning",value});
  }
};
var Out = {
  __effect: null, __gain: 0.8,
  get gain() { return this.__gain; },
  set gain(value) { this.__gain=__ribberNumber(value,"Out.gain",0,1); __ribberCommands.push({op:"volume",value}); }
};

function __ribberSignal(op, left, right) {
  const node = value => {
    if (value && (value.__signal || value.__gen)) return value.expression;
    return {op:"constant",value:__ribberNumber(Number(value),"signal constant",-1000000,1000000)};
  };
  const expression = ["add","sub","mul","div","min","max","greater"].includes(op)
    ? {op,left:node(left),right:node(right)} : {op,value:node(left)};
  return {__signal:true,expression,valueOf(){throw new TypeError("Use signal arithmetic inside gen(...)");}};
}
function gen(value) {
  if(value && value.__gen)return value;
  return __ribberBuildSignal(value);
}
function __ribberBuildSignal(value,owner=null,names=[]) {
  const custom=owner!==null;
  const expression = value && (value.__signal || value.__gen) ? value.expression
    : {op:"constant",value:__ribberNumber(Number(value),"gen constant",-1000000,1000000)};
  const tree=JSON.parse(JSON.stringify(expression)),nodes=[];
  function visit(node) {
    if(custom && node.op==="input") {
      (nodes[node.index]??=[]).push(node);return;
    }
    if(!custom && (node.op==="constant" || node.op==="parameter")) {
      node.op="parameter";node.min=node.min===undefined?node.value:node.min;
      node.max=node.max===undefined?node.value:node.max;
      nodes.push([node]);return;
    }
    for(const child of Object.values(node))if(child && typeof child==="object")visit(child);
  }
  visit(tree);
  __ribberSignalBounds(JSON.stringify(tree),custom?-1:-1000000,custom?1:1000000);
  const free=custom?__ribberSignals.findIndex(value=>value===undefined):-1;
  if(free<0 && __ribberSignals.length===64)throw new RangeError("At most 64 shared signals; clear the session to reclaim them");
  const id=free<0?__ribberSignals.length:free,bindings=custom?[[-1,1]]:[],routes=[];
  let alive=true;
  const signal={__gen:true,__custom:custom,__id:id,__check(){if(!alive)throw new Error("This signal was cleared");},
    __forget(target){for(let index=routes.length-1;index>=0;index--)
      if(target===null ? routes[index].target.kind==="graphic" :
        __ribberMatchesSequence(target,routes[index].target))routes.splice(index,1);},
    __retire(){alive=false;},__shared(){return {op:"shared",id,expression:JSON.parse(JSON.stringify(signal.expression))};},
    connect(parameter){
      signal.__check();
      const endpoint=parameter && parameter.__modulationTarget;
      if(!endpoint)throw new TypeError("Signal connect expects an audio or graphics property");
      endpoint.check();
      if(endpoint.target.kind==="signal" && !endpoint.prepare)
        throw new TypeError("Signal input connections require a Make property");
      if(endpoint.target.kind==="param" && (!["gain","pan","frequency"].includes(endpoint.target.parameter) ||
          endpoint.target.effect && endpoint.target.parameter==="frequency"))
        throw new TypeError("Audio signal connections support gain, pan, and synth frequency");
      signal.__bind(-1000000,1000000);
      if(!routes.some(route=>JSON.stringify(route.target)===JSON.stringify(endpoint.target))) {
        if(endpoint.prepare)endpoint.prepare(id,JSON.parse(__ribberSignalBounds(JSON.stringify(signal.expression),-1000000,1000000)),true);
        __ribberCommands.push({op:"modulate",id,target:endpoint.target,scale:endpoint.scale,connect:true});
        routes.push(endpoint);
      }
      return __ribberPublic(signal);
    },
    disconnect(parameter){
      signal.__check();
      const endpoint=parameter===undefined?null:parameter && parameter.__modulationTarget;
      if(parameter!==undefined && !endpoint)throw new TypeError("Signal disconnect expects an audio or graphics property");
      for(let index=routes.length-1;index>=0;index--)if(!endpoint || JSON.stringify(routes[index].target)===JSON.stringify(endpoint.target)) {
        if(routes[index].prepare)routes[index].prepare(id,null,false);
        __ribberCommands.push({op:"modulate",id,target:routes[index].target,scale:routes[index].scale,connect:false});
        routes.splice(index,1);
      }
      return __ribberPublic(signal);
    },
    __bind(min,max){
      signal.__check();__ribberSignalBounds(JSON.stringify(signal.expression),min,max);
      if(!bindings.some(bounds=>bounds[0]===min && bounds[1]===max))bindings.push([min,max]);
    }};
  Object.defineProperty(signal,"expression",{value:tree});
  Object.defineProperty(signal,"__parameterCount",{value:nodes.length});
  __ribberCommands.push({op:"signalcreate",id,expression:JSON.parse(JSON.stringify(tree)),custom});
  __ribberSignals[id]=signal;
  const baseBounds=nodes.map(group=>[group[0].min,group[0].max]);
  const connections=nodes.map(()=>new Map());
  function extend(index,low,high,current=nodes[index][0].value) {
    const group=nodes[index],previous=group.map(node=>({...node})),base=baseBounds[index].slice();
    baseBounds[index]=[Math.min(base[0],low),Math.max(base[1],high)];
    const ranges=Array.from(connections[index].values());
    low=baseBounds[index][0]+ranges.reduce((sum,range)=>sum+range[0],0);
    high=baseBounds[index][1]+ranges.reduce((sum,range)=>sum+range[1],0);
    for(const node of group) {
      node.value=current;node.min=Math.min(node.min,low);node.max=Math.max(node.max,high);
    }
    try {
      __ribberSignalBounds(JSON.stringify(tree),-1000000,1000000);
      for(const [min,max] of bindings)__ribberSignalBounds(JSON.stringify(tree),min,max);
    } catch(error) {
      group.forEach((node,index)=>Object.assign(node,previous[index]));
      baseBounds[index]=base;throw error;
    }
  }
  if(custom)owner.__prepare=(name,source,bounds,connect)=>{
    signal.__check();const index=names.indexOf(name),previous=connections[index].get(source);
    if(connect)connections[index].set(source,bounds);else connections[index].delete(source);
    try {
      extend(index,...baseBounds[index]);
      __ribberCommands.push({op:"signalbounds",id,expression:JSON.parse(JSON.stringify(tree))});
    } catch(error) {
      if(previous)connections[index].set(source,previous);else connections[index].delete(source);
      throw error;
    }
  };
  nodes.forEach((group,index)=>{
    const node=group[0];
    __ribberProperty(owner||signal,custom?names[index]:"p"+index,node.value,-1000000,1000000,control=>{
      signal.__check();
      let low,high,current=node.value;
      if(control.kind==="value"){low=high=current=control.value;}
      else if(control.kind==="pattern"){
        if(control.signal || control.signals.length)throw new TypeError("Signal parameters require numeric patterns");
        const values=control.values.filter((value,index)=>value!==null && control.random.indices[index]==null);
        const ranges=control.random.generators.map(generator=>
          [generator.min*generator.scale+generator.bias,generator.max*generator.scale+generator.bias]);
        low=Math.min(current,...values,...ranges.map(range=>range[0]));
        high=Math.max(current,...values,...ranges.map(range=>range[1]));
      } else if(control.kind==="fade"){low=Math.min(control.from,control.to);high=Math.max(control.from,control.to);current=control.from;}
      else if(control.kind==="lfo"){low=control.modulation.offset-Math.abs(control.modulation.amplitude);high=control.modulation.offset+Math.abs(control.modulation.amplitude);}
      else if(custom && control.kind==="signal"){[low,high]=JSON.parse(__ribberSignalBounds(JSON.stringify(control.expression),-1000000,1000000));}
      else throw new TypeError("Signal parameters require numbers, numeric patterns, LFOs, or fades");
      extend(index,low,high,current);
      for(const entry of __ribberSequences)if(entry.target.kind==="signal"&&entry.target.id===id&&entry.target.parameter===index)
        for(const meta of entry.__patterns||[])for(const link of meta.links)if(link.entry===entry&&!link.timing) {
          link.min=node.min;link.max=node.max;
        }
      __ribberCommands.push({op:"signalupdate",id,expression:JSON.parse(JSON.stringify(tree)),parameter:index,control,custom});
    },false,{kind:"signal",id,parameter:index});
  });
  return __ribberGuard(signal,"gen");
}
var Gibberish={genish:new Proxy(Object.freeze({}),{get(){
  throw new TypeError("Gibberish.genish operations are supported only inside Make constructors");
}})};
function Make(definition) {
  __ribberOptions(definition,"Make",["name","type","properties","constructor"]);
  if(typeof definition.name!=="string" || !/^[A-Za-z][A-Za-z0-9_]{0,31}$/.test(definition.name))
    throw new TypeError("Make name requires one to 32 letters, digits, or underscores");
  if(definition.type!=="Ugen")throw new TypeError("Make supports only type Ugen");
  if(typeof definition.constructor!=="function")throw new TypeError("Make requires a constructor function");
  const properties=definition.properties===undefined?{}:definition.properties;
  __ribberObject(properties,"Make properties");
  const source=Function.prototype.toString.call(definition.constructor);
  const compiled=JSON.parse(__ribberMakeGraph(source,JSON.stringify(properties)));
  const name=definition.name;
  return __ribberArity(function(options={}) {
    __ribberOptions(options,name,compiled.inputs);
    const graph=JSON.parse(JSON.stringify(compiled.graph));
    function inputs(node) {
      if(node.op==="input") {
        const key=compiled.inputs[node.index];
        if(options[key]!==undefined)node.value=node.min=node.max=__ribberNumber(options[key],key,-1000000,1000000);
      }
      for(const child of Object.values(node))if(child && typeof child==="object")inputs(child);
    }
    inputs(graph);
    __ribberSignalBounds(JSON.stringify(graph),-1,1);
    __ribberCheckCommands(2);
    if(!__ribberSynths.includes(null))throw new RangeError("At most 16 active synths; call synth.dispose() to reclaim one");
    let alive=true,signal,base;
    const check=()=>{
      if(!alive)throw new Error("This Make source was disposed or cleared");
      if(base)base.__check();if(signal)signal.__check();
    };
    const object={__check:check,__compatibility:__ribberCompatibility,
      connect(destination=Out,gain=1){check();base.connect(destination,gain);return __ribberPublic(object);},
      disconnect(){check();base.disconnect();return __ribberPublic(object);},
      stop(){
        check();
        for(let parameter=0;parameter<compiled.inputs.length;parameter++)
          __ribberStopSequences({kind:"signal",id:signal.__id,parameter});
        __ribberDisconnect(__ribberTarget(base),false);base.stop();return __ribberPublic(object);
      },
      dispose(){
        check();__ribberCheckCommands(2);
        for(let parameter=0;parameter<compiled.inputs.length;parameter++) {
          const target={kind:"signal",id:signal.__id,parameter};
          __ribberRetireSequences(entry=>__ribberMatchesSequence(target,entry));
          __ribberSignals.forEach(value=>value.__forget(target));
        }
        __ribberCommands.push({op:"signalrelease",id:signal.__id});
        delete __ribberSignals[signal.__id];signal.__retire();base.dispose();alive=false;
        return __ribberPublic(object);
      }
    };
    signal=__ribberBuildSignal({__signal:true,expression:graph},object,compiled.inputs);
    base=__ribberSynth({},undefined,false,name,{}, {instrument:"sine",custom_signal:signal.__id,gain:1});
    object.__id=base.__id;
    Object.defineProperty(object,"fx",{enumerable:true,get:()=>{check();return base.fx;}});
    return __ribberGuard(object,name);
  },name,1);
}
function cycle(frequency=1) { return __ribberSignal("cycle",frequency); }
function beats(period=1) { return phasor(btof(period),0,{min:0,max:1}); }
function phasor(frequency=1,reset=0,options={}) {
  __ribberOptions(options,"phasor",["min","max"]);
  const min=options.min===undefined?-1:__ribberNumber(options.min,"phasor min",-1000000,1000000);
  const max=options.max===undefined?1:__ribberNumber(options.max,"phasor max",-1000000,1000000);
  if(min>=max)throw new RangeError("phasor max must exceed min");
  const node=value=>__ribberSignal("add",value,0).expression.left;
  return {__signal:true,expression:{op:"oscillator",value:node(frequency),reset:node(reset),min,max}};
}
function accum(increment=1/48000,reset=0,options={}) {
  __ribberOptions(options,"accum",[]);
  const node=value=>__ribberSignal("add",value,0).expression.left;
  return {__signal:true,expression:{op:"accum",value:node(increment),reset:node(reset)}};
}
function noise(){return {__signal:true,expression:{op:"noise"}};}
function sah(value,trigger,threshold=0) {
  const node=value=>__ribberSignal("add",value,0).expression.left;
  return {__signal:true,expression:{op:"sah",value:node(value),trigger:node(trigger),threshold:node(threshold)}};
}

function __ribberHarmony(value) {
  if (typeof value!=="string") throw new TypeError("Theory.degree expects a Roman numeral");
  const match=/^(\+{0,2}|-{1,2})([ivIV]+)(M7|7|o)?$/.exec(value);
  if (!match) throw new RangeError("Unsupported Theory.degree: "+value);
  const roman=match[2], index=["i","ii","iii","iv","v","vi","vii"].indexOf(roman.toLowerCase());
  if (index<0 || (roman!==roman.toLowerCase() && roman!==roman.toUpperCase())) {
    throw new RangeError("Unsupported Theory.degree: "+value);
  }
  const octave=match[1].length*(match[1].startsWith("-") ? -12 : 12);
  const minor=roman===roman.toLowerCase(),suffix=match[3];
  if(!minor && ["o","M7"].includes(suffix))throw new RangeError("Unsupported Theory.degree: "+value);
  return {offset:octave,degree:index,scale:suffix==="o"?"locrian":suffix==="M7"?"melodicminor":
    suffix==="7"?(minor?"dorian":"mixolydian"):minor?"minor":"major"};
}
Theory.__degree="i";
const __ribberDegreeProperty = {
  toString(){return Theory.__degree;},
  seq(values,durations=1,sequenceId=0,startDelay=0,...extra) {
    const schedule=__ribberSchedule(sequenceId,startDelay,extra);
    values=__ribberArray(values,"Theory.degree");
    const harmony=values.map(__ribberHarmony);
    const rhythm=__ribberRhythm(durations);
    Theory.__degree=String(values[0]);
    Theory.__mode=harmony[0].scale;
    __ribberRegisterSequence(__ribberDegreeProperty,{kind:"harmony"},schedule);
    __ribberCommands.push({op:"harmony",values:harmony,durations:rhythm.durations,schedule});
    return Theory;
  }
};
__ribberDegreeProperty.seq.stop=()=>{__ribberStopSequences({kind:"harmony"});return Theory;};
Object.defineProperty(Theory,"degree",{
  get(){return __ribberDegreeProperty;},
  set(value){
    const harmony=__ribberHarmony(value);
    Theory.__degree=value;Theory.__mode=harmony.scale;
    __ribberCommands.push({op:"degree",value:harmony});
  }
});

function __ribberConnect(source,effect,destination=Out,gain=1) {
  source.__check();
  if (!destination || (destination!==Out &&
      (!Number.isInteger(destination.__effect) || typeof destination.__alive!=="function" || !destination.__alive()))) {
    throw new TypeError("connect expects a live bus, effect, or Out");
  }
  gain=__ribberNumber(gain,"connection gain",0,1);
  const reaches=(bus,target,seen)=>{
    if (bus===Out) return false;
    if (bus===target) return true;
    if (seen.includes(bus)) return false;
    seen.push(bus);
    return bus.__routes.some(route=>reaches(route.destination,target,seen));
  };
  if (effect && reaches(destination,source,[])) {
    throw new RangeError("Effect routes must not contain cycles");
  }
  if (!source.__connected) {
    source.__routes=[];
    source.__connected=true;
  }
  const previous=source.__routes.find(route=>route.destination===destination);
  if (previous) previous.gain=gain;
  else source.__routes.push({destination,gain});
  __ribberCommands.push({op:"connect",id:effect ? source.__effect : source.__id,
    effect,destination:destination.__effect,gain});
  return source;
}
function __ribberDisconnect(source,effect) {
  source.__check();
  source.__routes=[];
  source.__connected=true;
  __ribberCommands.push({op:"disconnect",id:effect ? source.__effect : source.__id,effect});
  return source;
}
function __ribberSources() {
  return [...__ribberSynths,...__ribberEffects].filter(source=>source!==null);
}
function __ribberCheckCommands(count) {
  if(__ribberCommands.length+count>64)throw new RangeError("At most 64 commands per evaluation");
}
function __ribberReleaseFxOwners(owners) {
  for(const effect of __ribberEffects) {
    if(!effect)continue;
    effect.__fxOwners=effect.__fxOwners.filter(owner=>!owners.includes(owner));
    for(let index=effect.__fxCollections.length-1;index>=0;index--) {
      if(!effect.__fxCollections[index].__alive())effect.__fxCollections.splice(index,1);
    }
  }
  let orphan;
  while((orphan=__ribberEffects.find(effect=>effect && effect.__attachedFx &&
      !effect.__fxOwners.length && !__ribberSources().some(source=>
        source.__routes.some(route=>route.destination===effect)))))orphan.dispose();
}
function __ribberFx(owners,owner) {
  const collection=[];
  Object.defineProperty(collection,"__alive",{value:()=>owners.some(source=>source.__alive())});
  collection.add=function(...effects) {
    owners.forEach(source=>source.__check());
    if(!effects.length)throw new TypeError("fx.add expects at least one live effect");
    const seen=new Set(this);
    for(const effect of effects) {
      if(!effect || !__ribberEffects.includes(effect) || !effect.__alive() || effect.__kind==="bus")
        throw new TypeError("fx.add expects live effects, not buses");
      if(seen.has(effect))throw new RangeError("This effect is already in the chain");
      seen.add(effect);
    }
    const states=new Map(__ribberSources().map(source=>[source,{
      routes:source.__routes.map(route=>({...route})),connected:source.__connected
    }]));
    const plan=[];
    const sameRoutes=(left,right)=>left.length===right.length &&
      left.every(route=>right.some(other=>route.destination===other.destination && route.gain===other.gain));
    const externalInput=(target,allowed)=>[...states].some(([source,state])=>
      !allowed.includes(source) && state.routes.some(route=>route.destination===target));
    const reaches=(source,target,visited=new Set())=>{
      if(source===Out)return false;
      if(source===target)return true;
      if(visited.has(source))return false;
      visited.add(source);
      return states.get(source).routes.some(route=>reaches(route.destination,target,visited));
    };
    const disconnect=source=>{
      states.set(source,{routes:[],connected:true});plan.push({source,disconnect:true});
    };
    const connect=(source,destination,gain)=>{
      if(source.__effect!==undefined && reaches(destination,source))
        throw new RangeError("Effect routes must not contain cycles");
      const state=states.get(source);
      if(!state.connected){state.routes=[];state.connected=true;}
      const previous=state.routes.find(route=>route.destination===destination);
      if(previous)previous.gain=gain;
      else state.routes.push({destination,gain});
      plan.push({source,destination,gain});
    };
    let endpoints=this.length ? [this[this.length-1]] : owners;
    for(const effect of effects) {
      const routes=states.get(endpoints[0]).routes.slice();
      if(endpoints.some(endpoint=>!sameRoutes(states.get(endpoint).routes,routes)))
        throw new RangeError("Shared effects require matching source routes");
      const attached=endpoints.every(endpoint=>states.get(endpoint).routes.some(route=>route.destination===effect));
      if(!attached) {
        if(endpoints.some(endpoint=>endpoint.__kind!=="bus" && endpoint.__fxOwners &&
            (endpoint.__fxOwners.some(other=>!owners.includes(other)) ||
             externalInput(endpoint,[...owners,...this,...effects]))))
          throw new RangeError("Cannot reroute a shared effect chain");
        if(endpoints.some(endpoint=>states.get(endpoint).connected)) {
          if(!sameRoutes(states.get(effect).routes,routes) &&
              (effect.__fxOwners.some(other=>!owners.includes(other)) || externalInput(effect,endpoints)))
            throw new RangeError("Cannot change another owner's effect routes");
          disconnect(effect);
          routes.forEach(route=>connect(effect,route.destination,route.gain));
        }
        endpoints.forEach(endpoint=>{disconnect(endpoint);connect(endpoint,effect,1);});
      }
      endpoints=[effect];
    }
    __ribberCheckCommands(plan.length);
    for(const step of plan) {
      const effect=step.source.__effect!==undefined;
      if(step.disconnect)__ribberDisconnect(step.source,effect);
      else __ribberConnect(step.source,effect,step.destination,step.gain);
    }
    for(const effect of effects) {
      this.push(effect);effect.__attachedFx=true;effect.__fxCollections.push(this);
      owners.forEach(source=>{
        if(!effect.__fxOwners.includes(source))effect.__fxOwners.push(source);
      });
    }
    return owner;
  };
  Object.defineProperty(collection,"__predecessors",{value:effect=>{
    const index=collection.indexOf(effect);
    return index<0 ? [] : index ? [collection[index-1]] : owners;
  }});
  Object.defineProperty(collection,"__retire",{value:effect=>{
    const index=collection.indexOf(effect);
    if(index>=0)collection.splice(index,1);
  }});
  return collection;
}

function lfo(frequency = 1, amplitude = 1, offset = 0, waveform = "sine") {
  if(typeof frequency==="string") {
    const type=frequency,f=arguments[1]===undefined?2:arguments[1],
      a=arguments[2]===undefined?.5:arguments[2],b=arguments[3]===undefined?.5:arguments[3];
    __ribberNumber(f,"LFO frequency",0,100);__ribberNumber(a,"LFO amplitude",-20000,20000);__ribberNumber(b,"LFO offset",-20000,20000);
    if(!["sine","triangle","tri","saw","square","noise"].includes(type))throw new RangeError("Unsupported LFO waveform");
    const oscillator={__signal:true,expression:{op:"wave",value:{op:"constant",value:f},waveform:type==="tri"?"triangle":type}};
    let expression=__ribberSignal("add",b,__ribberSignal("mul",oscillator,a));
    const shouldRound=arguments[4]===undefined?false:arguments[4];
    if(typeof shouldRound!=="boolean")throw new TypeError("LFO rounding expects a boolean");
    if(shouldRound)expression=__ribberSignal("round",expression);
    const signal=gen(expression);
    Object.defineProperties(__ribberTarget(signal),{
      bias:{get:()=>signal.p0,set:value=>{signal.p0=value;}},
      frequency:{get:()=>signal.p1,set:value=>{signal.p1=value;}},
      gain:{get:()=>signal.p2,set:value=>{signal.p2=value;}},
    });
    return signal;
  }
  if(arguments.length>4)throw new TypeError("Numeric-first LFOs accept at most four arguments");
  __ribberNumber(frequency,"LFO frequency",0,100);
  __ribberNumber(amplitude,"LFO amplitude",-20000,20000);
  __ribberNumber(offset,"LFO offset",-20000,20000);
  if (!["sine","triangle","saw","square"].includes(waveform)) throw new RangeError("Unsupported LFO waveform");
  return {__lfo:true,frequency,amplitude,offset,waveform};
}
function sine(frequency = 1, amplitude = 7, offset = 0) {
  const modulation = lfo(frequency, amplitude, offset);
  return {__sine:true, modulation:{frequency,amplitude,offset,waveform:"sine"}};
}
function __ribberPatternCopy(values) {return values.map(value=>Array.isArray(value)?value.slice():value);}
function __ribberPatternSnapshot(meta) {
  return {values:__ribberPatternCopy(meta.values),gates:meta.gates?meta.gates.slice():null,start:meta.start,end:meta.end};
}
function __ribberPatternData(meta,snapshot) {
  const entries=snapshot.values.map((value,index)=>{
    const gate=snapshot.gates?snapshot.gates[index]:true;
    if(value===null || value===_)return {values:[],gate};
    if(typeof value==="number")return {values:[__ribberNumber(value,"pattern value",-1000000,1000000)],gate};
    if(Array.isArray(value) && value.every(note=>typeof note==="number"))
      return {values:value.map(note=>__ribberNumber(note,"chord value",-1000000,1000000)),gate,chord:true};
    if(value&&["ms","samples"].includes(value.type))return {values:[__ribberSeconds(value,"pattern time",0,1000000)],gate,seconds:true};
    const source=meta.base.findIndex(original=>original===value || Array.isArray(original)&&Array.isArray(value)
      &&original.length===value.length&&original.every((item,index)=>
        typeof item==="number"&&typeof value[index]==="number"||item===value[index]));
    if(source<0)throw new TypeError("New generator identities require a fresh pattern and resequencing");
    if(Array.isArray(value))return {values:value.map(item=>typeof item==="number"?item:0),
      source,gate,masks:value.map(item=>typeof item!=="number"),chord:true};
    return {values:[0],source,gate};
  });
  return {entries,start:snapshot.start,end:snapshot.end};
}
function __ribberPatternValidate(meta,snapshot) {
  __ribberArray(snapshot.values,"Pattern");
  for(const value of snapshot.values) {
    if(value===null||value===_)continue;
    const values=Array.isArray(value)?value:[value];
    if(values.length>8)throw new RangeError("Chord patterns support at most eight values");
    for(const number of values)if(typeof number==="number"&&number!==_)
      __ribberNumber(number,"pattern value",-1000000,1000000);
  }
  if(!meta.links.length)return;
  const data=__ribberPatternData(meta,snapshot);
  for(const link of meta.links)for(const entry of data.entries) {
    if(entry.values.length>link.count)throw new RangeError("Pattern exceeds its bound sequence's value count");
    if(link.timing&&!entry.values.length)throw new RangeError("Timing patterns require values; use gates for rests");
    if(entry.seconds&&!link.seconds)throw new TypeError("Explicit time requires a duration property");
    const values=entry.values.filter((_,index)=>entry.source===undefined||entry.masks&&!entry.masks[index]);
    const bounds=[Math.min(...values),Math.max(...values)];
    if(values.length && (bounds[0]<(entry.seconds?link.secondsMin:link.min) || bounds[1]>(entry.seconds?link.secondsMax:link.max)))
      throw new RangeError("Pattern transformation exceeds its bound sequence limits");
  }
}
function __ribberPatternActivate(meta) {
  const audio=meta.links.some(link=>link.audio)&&!meta.nativeAudio;
  const graphics=meta.links.some(link=>link.graphics)&&!meta.nativeGraphics;
  if(!audio && !graphics)return;
  __ribberCommands.push({op:"patterncreate",id:meta.id,audio,graphics,initial:{
    current:__ribberPatternData(meta,__ribberPatternSnapshot(meta)),
    stored:meta.stored.map(snapshot=>snapshot?__ribberPatternData(meta,snapshot):null)}});
  meta.nativeAudio=meta.nativeAudio||audio;meta.nativeGraphics=meta.nativeGraphics||graphics;
}
function __ribberPatternOperation(meta,kind,args) {
  const number=(value,name)=>__ribberNumber(value,name,-1000000,1000000);
  switch(kind) {
    case "range": {
      const range=Array.isArray(args[0])?args[0]:args;
      if(range.length!==2 || !range.every(Number.isInteger))throw new RangeError("Pattern range requires two integer indices");
      const start=Math.min(...range),end=Math.max(...range);
      if(start<0 || end>=meta.values.length)throw new RangeError("Pattern range is outside its entries");
      return {kind,start,end};
    }
    case "rotate": {
      const amount=args[0]===undefined?1:args[0];
      if(!Number.isInteger(amount) || amount< -2147483648 || amount>2147483647)
        throw new RangeError("Pattern rotation requires a signed 32-bit integer");
      return {kind,amount};
    }
    case "transpose":case "scale":return {kind,amount:number(args[0],kind)};
    case "store":case "switch": {
      const slot=args[0]===undefined&&kind==="store"?meta.stored.findIndex((value,index)=>index>0&&!value):args[0];
      if(!Number.isInteger(slot) || slot<0 || slot>7 || kind==="store"&&slot===0)
        throw new RangeError("Pattern storage uses slots one to seven; slot zero holds the original");
      if(kind==="switch"&&!meta.stored[slot]&&!meta.nativeStored.has(slot))throw new RangeError("Pattern storage slot is empty");
      return {kind,slot};
    }
    case "set": {
      let source=args[0];
      if(meta.object.__hex && ["number","string"].includes(typeof source))source=Hex(source,meta.values[0]);
      const values=__ribberArray(source,"set");
      const snapshot={values,gates:meta.gates?source&&source.__euclid?source.gates.slice():values.map(()=>true):null,start:0,end:values.length-1};
      return {kind,data:meta.links.length?__ribberPatternData(meta,snapshot):null,__snapshot:snapshot};
    }
    case "shuffle":return {kind,seed:__ribberNextSeed()};
    default:return {kind};
  }
}
function __ribberPatternEdit(meta,operation) {
  const next=__ribberPatternSnapshot(meta);
  const mapNumbers=fn=>{next.values=next.values.map(value=>value===null||value===_?value:
    typeof value==="number"?fn(value):Array.isArray(value)?value.map(note=>typeof note==="number"&&note!==_?fn(note):note):value);};
  switch(operation.kind) {
    case "range":next.start=operation.start;next.end=operation.end;break;
    case "rotate": {
      const offset=((operation.amount%next.values.length)+next.values.length)%next.values.length;
      const rotate=values=>values.slice(values.length-offset).concat(values.slice(0,values.length-offset));
      next.values=rotate(next.values);if(next.gates)next.gates=rotate(next.gates);break;
    }
    case "reverse":next.values.reverse();if(next.gates)next.gates.reverse();break;
    case "transpose":mapNumbers(value=>value+operation.amount);break;
    case "scale":mapNumbers(value=>value*operation.amount);break;
    case "invert": {
      const prime=next.values.find(value=>typeof value==="number"&&value!==_);
      if(prime!==undefined)next.values=next.values.map(value=>
        typeof value==="number"&&value!==_?2*prime-value:value);
      break;
    }
    case "reset":case "switch": {
      const stored=meta.stored[operation.kind==="reset"?0:operation.slot];
      // Native schedules own these snapshots; the worker has no copy.
      if(!stored)return next;
      next.values=__ribberPatternCopy(stored.values);next.gates=stored.gates?stored.gates.slice():null;
      next.start=Math.min(next.start,next.values.length-1);next.end=Math.min(next.end,next.values.length-1);break;
    }
    case "set":return operation.__snapshot;
    case "shuffle": {
      let seed=operation.seed;
      for(let index=next.values.length-1;index>0;index--) {
        const descriptor={min:0,max:1,count:1,integer:false,can_repeat:true,seed,scale:1,bias:0};
        const [values,state]=JSON.parse(__ribberRandom(JSON.stringify(descriptor),true));seed=state;
        const other=Math.floor(values[0]*(index+1));
        [next.values[index],next.values[other]]=[next.values[other],next.values[index]];
        if(next.gates)[next.gates[index],next.gates[other]]=[next.gates[other],next.gates[index]];
      }
      break;
    }
  }
  return next;
}
const __ribberPatternMethods={range:2,rotate:1,transpose:1,scale:1,invert:1,reverse:1,store:1,switch:1,reset:1,set:1,shuffle:0};
function __ribberCommitPattern(meta,operation,next) {
  if(meta.links.length) {
    __ribberPatternActivate(meta);
    const {__snapshot,...wire}=operation;
    __ribberCommands.push({op:"patternoperation",id:meta.id,operation:wire,
      audio:meta.links.some(link=>link.audio),graphics:meta.links.some(link=>link.graphics)});
  }
  if(operation.kind==="store")meta.stored[operation.slot]=next;
  else {
    meta.values.splice(0,meta.values.length,...next.values);
    if(meta.gates)meta.gates.splice(0,meta.gates.length,...next.gates);
    meta.start=next.start;meta.end=next.end;
  }
  return meta.object;
}
function __ribberPreparePatternSequence(meta,kind,args,timings,number,delay) {
  if(!meta.links.length)throw new Error("Sequence a pattern before scheduling its transformations");
  const schedule=__ribberSchedule(number,delay);
  const input=__ribberArray(args,"transformation");
  const operations=input.map(value=>{
    const operation=__ribberPatternOperation(meta,kind,["set","range"].includes(kind)&&Array.isArray(value)?[value]:[value]);
    const {__snapshot,...wire}=operation;
    return wire;
  });
  const rhythm=__ribberRhythm(timings);
  const target={kind:"pattern",id:meta.id,operation:kind,
    get audio(){return meta.links.some(link=>link.audio);},get graphics(){return meta.links.some(link=>link.graphics);}};
  return {meta,kind,schedule,input,operations,rhythm,target};
}
function __ribberCommitPatternSequence(plan) {
  const {meta,kind,schedule,input,operations,rhythm,target}=plan;
  __ribberPatternActivate(meta);
  __ribberRegisterSequence(meta.object[kind],target,schedule);
  __ribberCommands.push({op:"patternsequence",id:meta.id,kind,sequence:{
    operations,durations:rhythm.durations,schedule,random:__ribberRandomRhythm(__ribberRandomPattern(input),rhythm)},
    audio:target.audio,graphics:target.graphics});
  if(kind==="store")for(const operation of operations)meta.nativeStored.add(operation.slot);
  return meta.object;
}
function __ribberPattern(source) {
  if(source&&__ribberLivePatterns.has(source))return source;
  if(!Array.isArray(source) && !(source&&source.__euclid)) {
    if(source&&Array.isArray(source.values))source=source.values;
    else source=[source];
  }
  if(__ribberLivePatterns.has(source))return source;
  const values=source.__euclid?source.durations:source;
  __ribberArray(values,"Pattern");
  const meta={object:source,values,gates:source.__euclid?source.gates:null,
    start:0,end:values.length-1,id:null,base:null,links:[],nativeAudio:false,nativeGraphics:false,
    nativeStored:new Set(),stored:Array(8).fill(null)};
  meta.stored[0]=__ribberPatternSnapshot(meta);
  __ribberLivePatterns.set(source,meta);
  meta.filters=[];
  Object.defineProperties(source,{
    addFilter:{configurable:true,value:__ribberArity(callback=>{
      if(meta.id===null || !meta.links.some(link=>link.audio))
        throw new TypeError("Attach an audio sequence before adding a native pattern filter");
      if(meta.links.some(link=>link.timing || link.count!==1))
        throw new TypeError("Native pattern filters require scalar audio value patterns, not timings or chords");
      if(source.__callback!==undefined)throw new TypeError("Apply filters to ordinary numeric patterns, not fn handles");
      if(meta.filters.length===4)throw new RangeError("Patterns allow four native filters");
      const handle=__ribberDefineCallback(callback,"filter"+(__ribberCallbackSerial++),{},false,true);
      __ribberPatternActivate(meta);
      meta.filters.push(handle);
      __ribberCommands.push({op:"patternfilter",id:meta.id,callback:handle.__callback});
      return source;
    },"Pattern.addFilter",1)},
    clearFilters:{configurable:true,value:__ribberArity(()=>{
      if(meta.id!==null)__ribberCommands.push({op:"patternfilter",id:meta.id,callback:null});
      for(const handle of meta.filters)handle.clear();
      meta.filters=[];
      return source;
    },"Pattern.clearFilters",0)}
  });
  Object.defineProperty(source,"values",{get:()=>meta.values,configurable:true});
  for(const [kind,maximum] of Object.entries(__ribberPatternMethods)) {
    const method=__ribberArity((...args)=>{
      const operation=__ribberPatternOperation(meta,kind,args);
      const next=__ribberPatternEdit(meta,operation);
      __ribberPatternValidate(meta,next);
      return __ribberCommitPattern(meta,operation,next);
    },"Pattern."+kind,maximum);
    method.seq=__ribberArity((args,timings=1,sequenceId=0,startDelay=0)=>{
      return __ribberCommitPatternSequence(__ribberPreparePatternSequence(meta,kind,args,timings,sequenceId,startDelay));
    },"Pattern."+kind+".seq",4);
    method.seq.stop=__ribberArity(()=>{
      if(meta.id!==null)__ribberStopSequences({kind:"pattern",id:meta.id,operation:kind,
        audio:meta.links.some(link=>link.audio),graphics:meta.links.some(link=>link.graphics)});
      return source;
    },"Pattern."+kind+".seq.stop",0);
    Object.defineProperty(source,kind,{value:method,configurable:true});
  }
  return source;
}
function Pattern(values) {return __ribberPattern(values);}
function Euclid(pulses, steps = 16, rotation = 0) {
  if (!Number.isInteger(pulses) || !Number.isInteger(steps) || !Number.isInteger(rotation) ||
      steps<1 || steps>64 || pulses<0 || pulses>steps) {
    throw new RangeError("Euclid requires integer pulses <= steps, with 1 to 64 steps");
  }
  const gates=Array.from({length:steps},(_,i)=>((i*pulses)%steps)<pulses);
  const offset=((rotation%steps)+steps)%steps;
  return __ribberPattern({__euclid:true,durations:Array(steps).fill(1/steps),
    gates:gates.slice(steps-offset).concat(gates.slice(0,steps-offset))});
}

var __ribberPresets = {
  "sine": {waveform:"sine"},
  "square.perc": {waveform:"square",attack:0.002,release:0.1},
  "bassPad": {waveform:"saw",gain:0.1,attack:0.02,decay:0.1,sustain:0.65,release:0.35},
  "cry": {waveform:"sine",gain:0.12,decay:0.1,sustain:0.4,release:0.25},
  "short": {attack:0.002,release:0.05},
  "acidBass2": {waveform:"saw",attack:0.002,decay:0.15,release:0.1,cutoff:0.5,q:0.5,filter:true},
  "rhodes": {instrument:"rhodes",waveform:"sine",attack:0.005,decay:1.5,release:0.4,gain:0.15},
  "bleep": {waveform:"sine",attack:.0078125,decay:.0625,release:.05},
  "bleep.echo": {waveform:"sine",attack:.0078125,decay:.0625,release:.05,gain:.25},
  "blank": {waveform:"sine",filter:false},
  "bass.hollow": {waveform:"saw",octave:-1,attack:.002,decay:.5,release:.1,
    cutoff:.65,q:.2,saturation:20,glide:100,filter:true},
  "pwm.squeak": {waveform:"pwm",pulsewidth:.15,shape:"exponential",attack:.001,decay:.125,release:.05,
    cutoff:.65,q:.8,saturation:5,glide:100,filter:true}
};
const __ribberMonoPresets=Object.assign({},__ribberPresets,{
  shinybass:{waveform:"saw",octave:-1,attack:.002,decay:.2,release:.08,cutoff:.8,q:.125,filter:true},
  bass:{waveform:"square",octave:-1,attack:.001,decay:.5,release:.1,cutoff:.35,q:.15,filter:true},
  easyfx:{waveform:"saw",attack:.005,decay:.3,release:.2,cutoff:.55,q:.3,filter:true},
  "bass.stab":{waveform:"saw",detune2:1.5,detune3:.5,octave:-1,attack:.002,decay:.2,release:.05,cutoff:.5,q:.35,filter:true,gain:.3},
  lead:{waveform:"saw",attack:.005,decay:.2,sustain:.5,release:.2,cutoff:.7,q:.25,filter:true},
  pluckEcho:{waveform:"saw",attack:.0001,decay:.125,release:.06,cutoff:.3,q:.5,filter:true}
});
const __ribberFmPresets={
  gong:{cmRatio:1.4,index:.95,attack:.0078125,decay:4,release:.4},
  perc:{cmRatio:4/3,index:.5,attack:.0005,decay:.25,release:.08,spread:.99},
  deepbass:{cmRatio:1,index:3,feedback:.005,octave:-1,attack:.0078125,decay:1,release:.1},
  bass:{cmRatio:1,index:3,octave:0,attack:.0078125,decay:.125,release:.08},
  "bass.electro":{cmRatio:1,index:3,octave:0,attack:.0078125,decay:.125,release:.08,
    saturation:20,cutoff:.6835,q:.25,filter:true}
};
const __ribberDrumPresets={
  kick:{deep:{decay:.12,release:.45},long:{decay:.3,release:.65},tight:{decay:.035,release:.075}},
  snare:{snappy:{decay:.125,release:.12,gain:.25}},
  hat:{short:{decay:.01,release:.025},closed:{decay:.02,release:.025},open:{decay:.3,release:.2}},
  clap:{tight:{decay:.035,release:.04}},
  clave:{},
  cowbell:{}
};
const __ribberPresetEffects={
  rhodes:[{kind:"delay",options:{time:ms(120),feedback:.25,mix:.18}}],
  "bleep.echo":[{kind:"delay",options:{time:1/12,feedback:.5,mix:.35}}],
  pluckEcho:[{kind:"delay",options:{time:1/6,feedback:.65,mix:.35}}],
  easyfx:[{kind:"delay",options:{time:1/6,feedback:.45,mix:.2}},
    {kind:"reverb",options:{feedback:.65,mix:.2}}]
};
function Synth(preset = {}, options) {
  return __ribberSynth(preset,options);
}
function __ribberSynth(preset={},options,convertTime=true,name="Synth",catalog=__ribberPresets,defaults={}) {
  const compatibility=__ribberCompatibility,limits=__ribberLimits(compatibility);
  let nativePreset={};
  if (typeof preset === "string") {
    if (!Object.prototype.hasOwnProperty.call(catalog,preset)) throw new RangeError("Unsupported "+(name==="Synth"?"synth":name)+" preset: "+preset);
    nativePreset=catalog[preset];
    options=options===undefined ? {} : options;
  } else {
    if (options !== undefined) throw new TypeError("Second options argument is only supported with a preset name");
    options=preset;
  }
  const fm=defaults.instrument==="fm";
  const mono=defaults.instrument==="mono";
  const oscillators=(defaults.instrument===undefined || mono) && name!=="Sampler" && !["Kick","Snare","Hat"].includes(name);
  const pluck=defaults.instrument==="pluck";
  __ribberOptions(options,name,["waveform","instrument","gain","pan","attack","decay","sustain","sustainLevel",
    "release","hold","voices","maxVoices","spread","saturation","glide","cutoff","q","Q","filter","octave",
    "filterModel","filterMode","frequency","sustainTime","useADSR","shape","filterMult","loudness",
    ...(oscillators?["pulsewidth","antialias"]:[]),...(mono?["detune2","detune3"]:[]),
    ...(pluck?["blend"]:[]),...(fm?["cmRatio","index","feedback"]:[])]);
  if(options.voices!==undefined && options.maxVoices!==undefined)throw new TypeError("Use voices or maxVoices, not both");
  if(defaults.instrument!==undefined && options.instrument!==undefined)throw new TypeError(name+" has a fixed instrument");
  if(defaults.instrument===undefined && options.instrument!==undefined &&
      !["synth","rhodes","kick","snare","hat"].includes(options.instrument))throw new TypeError("Use the named native instrument constructor");
  if(options.Q!==undefined && options.q!==undefined)throw new TypeError("Use Q or q, not both");
  const sustainDuration=compatibility==="upstream" || options.useADSR===true;
  if(!sustainDuration && options.sustain!==undefined && options.sustainLevel!==undefined)
    throw new TypeError("Use sustainLevel or native sustain, not both");
  if(sustainDuration && options.sustain!==undefined && options.sustainTime!==undefined)
    throw new TypeError("Use sustain or sustainTime, not both");
  if(options.filter!==undefined && options.filterModel!==undefined)throw new TypeError("Use filter or filterModel, not both");
  const config=Object.assign({
    waveform:"sine",instrument:"synth",gain:0.15,pan:0,attack:0.01,decay:0,sustain:0,release:0.15,hold:0.2,voices:1,
    saturation:0,glide:0,cutoff:1,q:0,filter:false,octave:0,filter_mode:0,filter_locked:false,
    cmRatio:2,index:2,feedback:0,spread:0,pulsewidth:.5,antialias:true,detune2:0,detune3:0,
    blend:0,sustainTime:.2,useADSR:false,shape:"linear",filter_model:3,filterMult:0,loudness:1
  },defaults,nativePreset,options);
  if(options.maxVoices!==undefined)config.voices=options.maxVoices;
  delete config.maxVoices;
  config.cm_ratio=config.cmRatio;delete config.cmRatio;
  config.compatibility=compatibility;
  if(sustainDuration && options.sustain!==undefined) {
    config.sustainTime=options.sustain;
    config.sustain=nativePreset.sustain===undefined?defaults.sustain===undefined?0:defaults.sustain:nativePreset.sustain;
  }
  if(config.useADSR && options.sustainLevel===undefined && nativePreset.sustain===undefined && defaults.sustain===undefined)
    config.sustain=.6;
  if(options.sustainLevel!==undefined)config.sustain=options.sustainLevel;
  delete config.sustainLevel;
  const pitched=["synth","mono","sine","rhodes","fm","pluck","conga"].includes(config.instrument);
  if(!["synth","mono","sine","rhodes","fm","pluck","conga","kick","snare","hat","clap","clave","cowbell"].includes(config.instrument))throw new TypeError("Unsupported native instrument");
  if(!pitched && ["frequency","octave","glide","waveform"].some(key=>Object.prototype.hasOwnProperty.call(options,key)))
    throw new TypeError("Native drums have fixed pitch and waveform");
  if(config.instrument==="rhodes" && options.waveform!==undefined)throw new TypeError("Rhodes has a fixed waveform; use Synth");
  if(!["synth","mono"].includes(config.instrument) && ["pulsewidth","antialias","detune2","detune3"].some(key=>options[key]!==undefined))
    throw new TypeError(name+" has a fixed oscillator");
  if(["sine","fm","pluck","conga"].includes(config.instrument) && options.waveform!==undefined)
    throw new TypeError(name+" has a fixed oscillator; use Synth for waveform controls");
  const filterModel=value=>{
    if(!Number.isInteger(value)||value<0||value>4)throw new RangeError("filterModel must be an integer from 0 to 4");
  };
  if(options.filterModel!==undefined){filterModel(options.filterModel);config.filter=options.filterModel!==0;config.filter_model=options.filterModel;config.filter_locked=true;}
  else if(options.filter!==undefined)config.filter_locked=true;
  else if(options.filter===undefined && ["cutoff","q","Q","filterMode","filterMult"].some(key=>Object.prototype.hasOwnProperty.call(options,key)))config.filter=true;
  if(options.filterMode!==undefined)config.filter_mode=options.filterMode;
  delete config.filterModel;delete config.filterMode;
  if(compatibility==="upstream") {
    const pan=options.pan===undefined ? .5 : __ribberNumber(options.pan,"pan",0,1);
    config.pan=pan*2-1;
  }
  const musicalTime=convertTime && pitched;
  for(const property of ["attack","decay","release"]) {
    if(musicalTime && Object.prototype.hasOwnProperty.call(options,property)) {
      config[property]=__ribberSeconds(options[property],property,property==="decay" ? 0 : 1/384000,120);
    }
  }
  if(options.sustainTime!==undefined || sustainDuration && options.sustain!==undefined)
    config.sustainTime=musicalTime?__ribberSeconds(config.sustainTime,"sustain time",0,120)
      :__ribberNumber(config.sustainTime,"sustain time",0,120);
  config.sustain_time=config.sustainTime;delete config.sustainTime;
  config.use_adsr=config.useADSR;delete config.useADSR;
  config.filter_mult=config.filterMult;delete config.filterMult;
  if (Object.prototype.hasOwnProperty.call(config,"Q")) {config.q=config.Q;delete config.Q;}
  if (!["sine","saw","square","triangle","pwm"].includes(config.waveform)) throw new RangeError("Unsupported waveform");
  if (!Number.isInteger(config.voices) || config.voices<1 || config.voices>8) throw new RangeError("voices must be from 1 to 8");
  for(const [key,min,max] of [["gain",0,1],["pan",-1,1],["attack",1/384000,120],["decay",0,120],
    ["sustain",0,1],["release",1/384000,120],["hold",0,10],["saturation",0,limits.saturation],
    ["glide",0,1000],["cutoff",0,1],["q",0,1],["octave",-8,8],["filter_mode",0,3],
    ["cm_ratio",.1,20],["index",0,20],["feedback",0,.95],["spread",0,1],["pulsewidth",.01,.99],
    ["detune2",-.99,4],["detune3",-.99,4],["blend",0,1],["sustain_time",0,120],["filter_mult",0,16],["loudness",0,16]])
    __ribberNumber(config[key],key,min,max);
  if(!Number.isInteger(config.octave)||!Number.isInteger(config.filter_mode))throw new TypeError("octave and filterMode must be integers");
  if(typeof config.filter!=="boolean")throw new TypeError("filter must be a boolean");
  if(typeof config.antialias!=="boolean" || typeof config.use_adsr!=="boolean")throw new TypeError("antialias and useADSR must be booleans");
  if(!["linear","exponential"].includes(config.shape))throw new TypeError("shape supports linear or exponential");
  if(config.frequency!==undefined)__ribberNumber(config.frequency,"frequency",20,10000);
  const presetEffects=typeof preset==="string"?__ribberPresetEffects[preset]||[]:[];
  if(__ribberEffects.filter(effect=>effect===null).length<presetEffects.length)
    throw new RangeError("Not enough native effect slots for "+name+" preset: "+preset);
  __ribberCheckCommands(1+3*presetEffects.length+(config.instrument==="sine"?1:0));
  const id=__ribberSynths.findIndex(value=>value===null);
  if (id<0) throw new RangeError("At most 16 active synths; call synth.dispose() to reclaim one");
  let alive=true;
  const check=()=>{ if (!alive) throw new Error("This synth was disposed; create a new synth"); };
  __ribberCommands.push({op:"create",id,config});
  const degree=value=>__ribberDegree(value,limits.degree);
  function note(value,loudness,duration) {
    check();value=degree(value);
    if(loudness!==undefined || duration!==undefined)__ribberPerformance(id,[value],"degree",loudness,duration);
    else __ribberCommands.push({op:"note",id,value,compatibility});
    return synth;
  }
  note.seq=function(values,durations=1/4,sequenceId=0,startDelay=0,...extra) {
    const sourceValues=values,sourceTimings=durations;
    check();
    const schedule=__ribberSchedule(sequenceId,startDelay,extra);
    let modulation=null;
    const generated=__ribberGeneratedValues(values,-limits.degree,limits.degree);
    const {signal,signals,signal_indices}=generated;
    values=generated.values.map(value=>value===null || value===_ ? null : degree(value));
    const rhythm=__ribberRhythm(durations);
    const target={kind:"note",id};
    const binding=__ribberRegisterSequence(note,target,schedule,sourceValues,sourceTimings,
      {min:-limits.degree,max:limits.degree,count:1});
    __ribberCommands.push({op:"sequence",id,values,durations:rhythm.durations,gates:rhythm.gates,modulation,target,schedule,signal,signals,signal_indices,compatibility,
      random:__ribberRandomRhythm(generated.random,rhythm),binding});
    return synth;
  };
  note.seq.stop=__ribberArity(()=>{check();__ribberStopSequences({kind:"note",id});return synth;},"note.seq.stop",0);
  const pitchedNote=method=>{
    const frequency=method==="notef",kind=frequency?"frequency":"continuous";
    const validate=value=>__ribberNumber(value,method,frequency?20:-limits.degree,frequency?10000:limits.degree);
    function entry(value,loudness,duration) {
      check();value=validate(value);
      if(loudness!==undefined || duration!==undefined)__ribberPerformance(id,[value],kind,loudness,duration);
      else __ribberCommands.push({op:"pitchnote",id,value,kind,compatibility});
      return synth;
    }
    entry.seq=function(values,durations=1/4,sequenceId=0,startDelay=0,...extra) {
      const sourceValues=values,sourceTimings=durations;
      check();
      const schedule=__ribberSchedule(sequenceId,startDelay,extra),
        generated=__ribberGeneratedValues(values,frequency?20:-limits.degree,frequency?10000:limits.degree);
      const {signal,signals,signal_indices}=generated;
      values=generated.values.map((value,index)=>value===null||value===_?null:
        signal||signal_indices[index]!==null||generated.random.indices[index]!==null?frequency?20:0:validate(value));
      const rhythm=__ribberRhythm(durations),target={kind:method,id};
      const binding=__ribberRegisterSequence(entry,target,schedule,sourceValues,sourceTimings,
        {min:frequency?20:-limits.degree,max:frequency?10000:limits.degree,count:1});
      __ribberCommands.push({op:"sequence",id,values,durations:rhythm.durations,gates:rhythm.gates,
        target,schedule,signal,signals,signal_indices,compatibility,random:__ribberRandomRhythm(generated.random,rhythm),binding});
      return synth;
    };
    entry.seq.stop=__ribberArity(()=>{check();__ribberStopSequences({kind:method,id});return synth;},method+".seq.stop",0);
    return entry;
  };
  note.tidal=__ribberArity((pattern,duration=1)=>{
    check();__ribberRegisterSequence(note.tidal,{kind:"tidal",id},{number:0,delay:0});
    __ribberCommands.push({op:"tidal",id,pattern,duration,compatibility,seed:__ribberNextSeed()});return synth;
  },"note.tidal",2);
  function chord(values,loudness,duration) {
    check(); values=__ribberArray(values,"chord").map(degree);
    if (values.length>config.voices) throw new RangeError("Chord exceeds the synth's configured voices");
    if(loudness!==undefined || duration!==undefined)__ribberPerformance(id,values,"degree",loudness,duration);
    else __ribberCommands.push({op:"chord",id,values,compatibility});
    return synth;
  }
  chord.seq=(values,durations=1,sequenceId=0,startDelay=0,...extra)=>{
    const sourceValues=values,sourceTimings=durations;
    check();
    const schedule=__ribberSchedule(sequenceId,startDelay,extra);
    if(typeof values==="function"){
      if(!values.__ribberBuild)throw new TypeError("Chord generators require a pure, zero-argument return expression");
      values=values.__ribberBuild();
    }
    if(values && values.__random)values=[values];
    const random=__ribberRandomPattern(values);
    if(Array.isArray(values) && values.length===1 && Array.isArray(values[0]) &&
        values[0].some(value=>value && (value.__gen || value.__signal)))values=values[0];
    const signals=Array.isArray(values) && values.length &&
      values.some(value=>value && (value.__gen || value.__signal)) &&
      values.every(value=>typeof value==="number" || value && (value.__gen || value.__signal))
      ? values.map(value=>__ribberGenerated(value,-limits.degree,limits.degree) || {op:"constant",value:degree(value)}) : [];
    if(signals.length) values=[Array(signals.length).fill(0)];
    values=__ribberArray(values,"chord").map(notes=>{
      notes=__ribberGeneratorValue(notes);
      const generator=__ribberRandomEntry(notes,random,config.voices,-limits.degree,limits.degree);
      if(generator)return Array(generator.count).fill(0);
      if(notes===null || notes===_)return [];
      notes=__ribberArray(notes,"chord notes").map(degree);
      if (notes.length>config.voices) throw new RangeError("Chord exceeds the synth's configured voices");
      return notes;
    });
    const rhythm=__ribberRhythm(durations);
    const binding=__ribberRegisterSequence(chord,{kind:"chord",id},schedule,sourceValues,sourceTimings,
      {min:-limits.degree,max:limits.degree,count:config.voices});
    __ribberCommands.push({op:"chordsequence",id,values,durations:rhythm.durations,schedule,signals,compatibility,
      random:__ribberRandomRhythm(random,rhythm),binding,gates:rhythm.gates});
    return synth;
  };
  chord.seq.stop=__ribberArity(()=>{check();__ribberStopSequences({kind:"chord",id});return synth;},"chord.seq.stop",0);
  let synth={
    __id:id,__compatibility:compatibility,__alive:()=>alive,
    note,
    ...(pitched?{notef:pitchedNote("notef"),notec:pitchedNote("notec")}:{}),
    chord,
    spread(amount=1){
      check();__ribberNumber(amount,"spread",0,1);
      for(const entry of __ribberSequences)
        if(entry.target.kind==="voice" && entry.target.id===id && entry.target.parameter==="pan")entry.__stop();
      for(let index=0;index<voiceHandles.length;index++) {
        voiceHandles[index].pan.__setSnapshot(voiceHandles.length===1?.5:.5-amount/2+index*amount/(voiceHandles.length-1));
      }
      __ribberCommands.push({op:"synthsetting",id,setting:{parameter:"spread",value:amount}});
      return synth;
    },
    __check:check,__routes:[{destination:Out,gain:1}],__connected:false,
    connect(destination=Out,gain=1) {
      check();
      if (synth.fx && synth.fx.length) synth.fx[synth.fx.length-1].connect(destination,gain);
      else __ribberConnect(synth,false,destination,gain);
      return synth;
    },
    disconnect(...extra) {
      check();if(extra.length)throw new TypeError("disconnect expects no arguments");
      if(synth.fx.length)synth.fx[synth.fx.length-1].disconnect();
      else __ribberDisconnect(synth,false);
      return synth;
    },
    stop(...extra) {
      check();if(extra.length)throw new TypeError("Instrument stop expects no arguments");
      __ribberStopSequences({kind:"synth",id});
      return synth;
    },
    dispose() {
      check(); alive=false; __ribberSynths[id]=null;
      __ribberRetireSequences(target=>__ribberMatchesSequence({kind:"synth",id},target));
      __ribberSignals.forEach(signal=>signal.__forget({kind:"synth",id}));
      __ribberCommands.push({op:"dispose",id});
      __ribberReleaseFxOwners([synth]);
      return synth;
    },
    __retire() { alive=false; },
  };
  let filterEnabled=config.filter,filterExplicit=config.filter_locked,selectedModel=config.filter_model,useADSR=config.use_adsr;
  const voiceProperties=[];
  for (const [property,min,max] of [
    ["gain",0,1],["pan",-1,1],["frequency",20,10000],["decay",0,120],
    ["attack",1/384000,120],["release",1/384000,120],
    ["glide",0,1000],["cutoff",0,1],["Q",0,1],["saturation",0,limits.saturation],
    ["sustain",0,1],["hold",0,10],["loudness",0,16],["filterMult",0,16],["sustainTime",0,120],
    ...(oscillators && ["synth","mono"].includes(config.instrument)?[["pulsewidth",.01,.99]]:[]),
    ...(config.instrument==="mono"?[["detune2",-.99,4],["detune3",-.99,4]]:[]),
    ...(fm?[["cmRatio",.1,20],["index",0,20],["feedback",0,.95]]:[]),
    ...(pluck?[["blend",0,1]]:[])
  ]) {
    if(!pitched && ["frequency","glide"].includes(property))continue;
    const pan=property==="pan" && compatibility==="upstream";
    const publicName=property==="sustain"?"sustainLevel":property;
    const nativeName={filterMult:"filtermult",sustainTime:"sustaintime",cmRatio:"cmratio"}[property]||property;
    const configName={filterMult:"filter_mult",sustainTime:"sustain_time",cmRatio:"cm_ratio"}[property]||property;
    voiceProperties.push({property:publicName,parameter:property==="Q"?"q":nativeName,min,max,
      initial:property==="frequency"?config.frequency===undefined?130.8128:config.frequency
        :config[property==="Q"?"q":configName],
      time:["attack","decay","release","sustainTime","hold"].includes(property)});
    __ribberProperty(synth,publicName,property==="frequency" ? config.frequency===undefined?130.8128:config.frequency
      : pan ? (config.pan+1)/2 : config[property==="Q" ? "q" : configName],pan?0:min,max,control=>{
      check();
      if(["cutoff","Q","filterMult"].includes(property) && !filterExplicit)filterEnabled=true;
      __ribberCommands.push({op:"param",id,effect:false,parameter:property==="Q" ? "q" : nativeName,control,compatibility});
    },musicalTime && ["attack","decay","release","sustainTime"].includes(property),
      {kind:"param",id,effect:false,parameter:property==="Q" ? "q" : nativeName},false,pan?__ribberPan:value=>value);
  }
  Object.defineProperty(synth,"sustain",{get:()=>compatibility==="upstream"||useADSR?synth.sustainTime:synth.sustainLevel,
    set:value=>{if(compatibility==="upstream"||useADSR)synth.sustainTime=value;else synth.sustainLevel=value;}});
  const sendSetting=(parameter,value)=>__ribberCommands.push({op:"synthsetting",id,setting:{parameter,value}});
  if(pitched)__ribberSetting(synth,"octave",config.octave,value=>{
    __ribberNumber(value,"octave",-8,8);if(!Number.isInteger(value))throw new TypeError("octave must be an integer");
  },value=>sendSetting("octave",value));
  if(["synth","mono"].includes(config.instrument) && name!=="Sampler")__ribberSetting(synth,"waveform",config.waveform,value=>{
    if(!["sine","saw","square","triangle","pwm"].includes(value))throw new TypeError("Unsupported waveform");
  },value=>sendSetting("waveform",value));
  if(oscillators && ["synth","mono"].includes(config.instrument))__ribberSetting(synth,"antialias",config.antialias,value=>{
    if(typeof value!=="boolean")throw new TypeError("antialias must be a boolean");
  },value=>sendSetting("antialias",value));
  __ribberSetting(synth,"useADSR",useADSR,value=>{
    if(typeof value!=="boolean")throw new TypeError("useADSR must be a boolean");
  },value=>{sendSetting("useadsr",value);useADSR=value;});
  __ribberSetting(synth,"shape",config.shape,value=>{
    if(!["linear","exponential"].includes(value))throw new TypeError("shape supports linear or exponential");
  },value=>sendSetting("shape",value));
  Object.defineProperty(synth,"filter",{enumerable:true,get:()=>filterEnabled,set:value=>{
    if(typeof value!=="boolean")throw new TypeError("filter must be a boolean");
    check();sendSetting("filter",value);filterEnabled=value;filterExplicit=true;
    if(value && selectedModel===0)selectedModel=3;
  }});
  Object.defineProperty(synth,"filterModel",{enumerable:true,get:()=>filterEnabled?selectedModel:0,set:value=>{
    filterModel(value);check();sendSetting("filtermodel",value);selectedModel=value;filterEnabled=value!==0;filterExplicit=true;
  }});
  __ribberSetting(synth,"filterMode",config.filter_mode,value=>{
    if(!Number.isInteger(value)||value<0||value>3)throw new RangeError("filterMode supports 0 (lowpass), 1 (highpass), 2 (bandpass), or 3 (notch)");
  },value=>sendSetting("filtermode",value));
  Object.defineProperty(synth,"maxVoices",{value:config.voices,enumerable:true});
  const voiceHandles=Object.freeze(Array.from({length:config.voices},(_,voice)=>{
    const handle={__check:check,__compatibility:compatibility};
    for(const spec of voiceProperties) {
      const pan=spec.property==="pan",scale=spec.time?1/Clock.sampleRate:1;
      const initial=pan?config.voices===1?.5:.5-config.spread/2+voice*config.spread/(config.voices-1)
        :spec.property==="gain"?1:spec.initial/scale;
      __ribberProperty(handle,spec.property,initial,pan?0:spec.min/scale,
        spec.time?Math.min(1_000_000,spec.max/scale):spec.max,control=>{
          check();__ribberCommands.push({op:"voiceparam",id,voice,parameter:spec.parameter,control,compatibility});
        },false,{kind:"voice",id,voice,parameter:spec.parameter},false,
        pan?__ribberPan:spec.time?control=>__ribberScaleControl(control,scale):control=>control);
    }
    Object.defineProperty(handle,"sustain",{enumerable:true,get:()=>handle.sustainTime,set:value=>{handle.sustainTime=value;}});
    return __ribberGuard(handle,name+".voices["+voice+"]");
  }));
  Object.defineProperty(synth,"voices",{value:voiceHandles,enumerable:true});
  for(const [property,parameter,initial,max] of [
    ["loudnessV","loudnessv",1,16],["cutoffV","cutoffv",1,1],["QV","qv",0,1]
  ]) __ribberProperty(synth,property,initial,0,max,control=>{
    check();if(["cutoffv","qv"].includes(parameter) && !filterExplicit)filterEnabled=true;
    __ribberCommands.push({op:"param",id,effect:false,parameter,control});
  },false,{kind:"param",id,effect:false,parameter});
  __ribberAttachAnalysis(synth,id,false);
  __ribberAttachInspection(synth,id,false,name);
  synth=__ribberGuard(synth,name);
  __ribberSynths[id]=synth;
  __ribberTarget(synth).fx=__ribberFx([synth],synth);
  if(presetEffects.length)synth.fx.add(...presetEffects.map(effect=>__ribberEffect(effect.kind,effect.options)));
  if(config.instrument==="sine" && config.custom_signal===undefined)synth.note(0);
  return synth;
}
for (let voices=1;voices<=8;voices++) {
  Synth[voices]=(preset={},options)=>{
    if(typeof preset==="string") {
      if(options!==undefined)__ribberObject(options,"Synth");
      return Synth(preset,Object.assign({},options===undefined?{}:options,{voices}));
    }
    if(options!==undefined)throw new TypeError("Second options argument requires a preset name");
    __ribberObject(preset,"Synth");
    return Synth(Object.assign({},preset,{voices}));
  };
}
function Monosynth(preset={},options) {
  return __ribberSynth(preset,options,true,"Monosynth",__ribberMonoPresets,{instrument:"mono"});
}
function FM(preset={},options) {
  return __ribberSynth(preset,options,true,"FM",__ribberFmPresets,{instrument:"fm",attack:.002,decay:.3});
}
function Sine(options={}) {
  return __ribberSynth(options,undefined,true,"Sine",{},
    {instrument:"sine",attack:.001,sustain:1,hold:10,release:.05});
}
function Pluck(options={}) {
  return __ribberSynth(options,undefined,true,"Pluck",{},{instrument:"pluck",attack:.001,decay:.5,release:.1});
}
function Conga(options={}) {
  return __ribberTrigger(__ribberSynth(options,undefined,true,"Conga",{},
    {instrument:"conga",attack:.001,decay:.15,release:.1,gain:.2}));
}
function __ribberPoly(constructor,preset,options,voices=4) {
  if(typeof preset==="string") {
    options=options===undefined?{}:options;__ribberObject(options,"Poly instrument");
    if(options.voices===undefined && options.maxVoices===undefined)options=Object.assign({},options,{voices});
    return constructor(preset,options);
  }
  if(options!==undefined)throw new TypeError("Second options argument requires a preset name");
  __ribberObject(preset,"Poly instrument");
  return constructor(preset.voices===undefined && preset.maxVoices===undefined?Object.assign({},preset,{voices}):preset);
}
function PolySynth(preset={},options){return __ribberPoly(Synth,preset,options);}
function PolyFM(preset={},options){return __ribberPoly(FM,preset,options);}
function PolyMono(preset={},options){return __ribberPoly(Monosynth,preset,options);}
function PolyConga(options={}){return __ribberPoly(Conga,options);}
function __ribberTrigger(synth) {
  const compatibility=synth.__compatibility,limits=__ribberLimits(compatibility);
  function trigger(value=1) {
    __ribberNumber(value,"trigger",0,limits.trigger);
    synth.__check();
    if (value>0) __ribberCommands.push({op:"trigger",id:synth.__id,value,compatibility});
    return synth;
  }
  trigger.seq=(values=1,durations=1/4,sequenceId=0,startDelay=0,...extra)=>{
    const sourceValues=values,sourceTimings=durations;
    const schedule=__ribberSchedule(sequenceId,startDelay,extra);
    const generated=__ribberGeneratedValues(values,0,limits.trigger);
    const {signal,signals,signal_indices}=generated;
    const velocities=generated.values.map((value,index)=>{
      if(signal_indices[index]!==null || generated.random.indices[index]!==null)return 1;
      if (value===null || value===0 || value===_) return null;
      return __ribberNumber(value,"trigger velocity",0,limits.trigger);
    });
    synth.__check();
    const rhythm=__ribberRhythm(durations);
    const target={kind:"trigger",id:synth.__id};
    const binding=__ribberRegisterSequence(trigger,target,schedule,sourceValues,sourceTimings,
      {min:0,max:limits.trigger,count:1});
    __ribberCommands.push({op:"sequence",id:synth.__id,values:velocities.map(value=>value===null ? null : 0),
      velocities:velocities.map(value=>value===null ? 0 : value),durations:rhythm.durations,gates:rhythm.gates,target,schedule,signal,signals,signal_indices,compatibility,
      random:__ribberRandomRhythm(generated.random,rhythm),binding});
    return synth;
  };
  trigger.seq.stop=__ribberArity(()=>{synth.__check();__ribberStopSequences({kind:"trigger",id:synth.__id});return synth;},"trigger.seq.stop",0);
  trigger.tidal=__ribberArity((pattern,duration=1)=>{
    if(typeof pattern!=="string")throw new TypeError("trigger.tidal expects a pattern string");
    duration=__ribberNumber(duration,"Tidal cycle duration",1/64,16);
    __ribberValidateTidal(pattern,0,limits.trigger,duration);
    synth.__check();__ribberRegisterSequence(trigger,{kind:"trigger",id:synth.__id},{number:0,delay:0});
    __ribberCommands.push({op:"tidal",id:synth.__id,pattern,duration,compatibility,trigger:true,seed:__ribberNextSeed()});
    return synth;
  },"trigger.tidal",2);
  __ribberTarget(synth).trigger=__ribberMethod(trigger,"trigger",1);
  return synth;
}

function __ribberEffect(kind,options={},overrides) {
  const compatibility=__ribberCompatibility;
  if (typeof options==="string") {
    if (options==="earshred" && kind==="distortion") options={pregain:100,drive:5,postgain:.06,mix:1};
    else if (options==="space" && kind==="reverb") options={feedback:0.85,mix:0.75};
    else if (options==="short" && kind==="delay") options={time:ms(125),feedback:0.3,mix:0.35};
    else if (kind==="delay" && /^\d+\/\d+$/.test(options)) {
      const [numerator,denominator]=options.split("/").map(Number);
      const fraction=__ribberNumber(numerator/denominator,"delay fraction",1/1024,4);
      options={time:fraction};
    }
    else throw new RangeError("Unsupported effect preset");
    if(overrides!==undefined) {
      __ribberObject(overrides,"Effect preset");
      options=Object.assign({},options,overrides);
    }
  } else if(overrides!==undefined) {
    throw new TypeError("Second options argument requires an effect preset name");
  }
  const allowed={bus:["gain","pan","input","inputs"],delay:["gain","pan","input","time","feedback","mix","wetdry"],
    reverb:["gain","pan","input","feedback","mix","roomSize","damping","dry","wet1","wet2"],
    filter:["gain","pan","input","cutoff","mix"],
    distortion:["gain","pan","input","drive","pregain","postgain","mix"],
    bitcrusher:["gain","pan","input","sampleRate","bitDepth","mix"]};
  __ribberOptions(options,kind,allowed[kind]);
  const {input,inputs,...parameters}=options;
  if(parameters.wetdry!==undefined) {
    if(parameters.mix!==undefined)throw new TypeError("Use either mix or wetdry");
    parameters.mix=parameters.wetdry;
    delete parameters.wetdry;
  }
  if(parameters.roomSize!==undefined && parameters.feedback!==undefined)
    throw new TypeError("Use either roomSize or feedback");
  for(const key of ["roomSize","dry","wet1"])
    if(Object.prototype.hasOwnProperty.call(parameters,key))__ribberNumber(parameters[key],key,0,1);
  if(Object.prototype.hasOwnProperty.call(parameters,"kind"))
    throw new TypeError("Effect kind comes from its constructor");
  if(inputs!==undefined && kind!=="bus")throw new TypeError("Use input for a single effect source");
  if(input!==undefined && inputs!==undefined)throw new TypeError("Use either input or inputs");
  const sources=inputs===undefined ? input==null ? [] : [input] : inputs;
  if(!Array.isArray(sources) || sources.length>16)throw new TypeError("Bus inputs require at most 16 sources");
  for(const source of sources) {
    const registered=__ribberSources().includes(source) ||
      source && Array.isArray(source.__voices) && [4,6].includes(source.__voices.length) &&
      source.__voices.every(voice=>__ribberSynths.includes(voice));
    if(!registered || typeof source.connect!=="function" || typeof source.__alive!=="function" || !source.__alive())
      throw new TypeError("input expects a live instrument, kit, bus, or effect");
  }
  const id=__ribberEffects.findIndex(value=>value===null);
  if (id<0) throw new RangeError("At most 8 active buses and effects");
  const driven=kind==="distortion" && Object.prototype.hasOwnProperty.call(options,"pregain");
  const config=Object.assign({kind,time:0.25,feedback:0.35,mix:driven || kind==="bitcrusher" ? 1 : 0.5,
    cutoff:1200,drive:driven ? 1 : 2,pregain:1,postgain:1,sample_rate:.5,bit_depth:.5,
    room_size:null,damping:0,dry:null,wet1:null,wet2:0},parameters);
  for(const [publicName,nativeName] of [["sampleRate","sample_rate"],["bitDepth","bit_depth"],["roomSize","room_size"]]) {
    if(parameters[publicName]!==undefined)config[nativeName]=parameters[publicName];
    delete config[publicName];
  }
  config.gain=parameters.gain===undefined?1:parameters.gain;
  config.pan=parameters.pan===undefined?compatibility==="upstream"?.5:0:parameters.pan;
  __ribberNumber(config.pan,"pan",compatibility==="upstream"?0:-1,1);
  if(compatibility==="upstream")config.pan=config.pan*2-1;
  if(kind==="delay" && Object.prototype.hasOwnProperty.call(options,"time")) {
    config.time=__ribberSeconds(options.time,"delay time",1/384000,2);
  }
  for(const [key,min,max] of [["gain",0,1],["pan",-1,1],["time",1/384000,2],["feedback",0,.95],
    ["mix",0,1],["cutoff",20,20000],["drive",1,20],["pregain",0,100],["postgain",0,10],
    ["sample_rate",0,1],["bit_depth",1/16,1],["damping",0,1],["wet2",0,1]])
    __ribberNumber(config[key],key,min,max);
  for(const key of ["room_size","dry","wet1"])
    if(config[key]!==null)__ribberNumber(config[key],key,0,1);
  let alive=true;
  const check=()=>{if(!alive)throw new Error("This effect was disposed");};
  let effect={
    __effect:id,__kind:kind,__compatibility:compatibility,__attachedFx:false,__alive:()=>alive,__retire:()=>{alive=false;},__check:check,
    __routes:[{destination:Out,gain:1}],__connected:false,
    bus(){check();return effect;},
    connect(destination=Out,gain=1){
      check();
      if(effect.fx && effect.fx.length)effect.fx[effect.fx.length-1].connect(destination,gain);
      else __ribberConnect(effect,true,destination,gain);
      return effect;
    },
    disconnect(...extra){
      check();if(extra.length)throw new TypeError("disconnect expects no arguments");
      if(effect.fx && effect.fx.length)effect.fx[effect.fx.length-1].disconnect();
      else __ribberDisconnect(effect,true);
      return effect;
    },
    stop(...extra){
      check();if(extra.length)throw new TypeError("Effect stop expects no arguments");
      __ribberStopSequences({kind:"effect",id});return effect;
    },
    dispose(){
      check();
      const repairs=new Map();
      for(const collection of effect.__fxCollections) {
        for(const source of collection.__predecessors(effect)) {
          if(!source.__alive() || repairs.has(source))continue;
          const incoming=source.__routes.find(route=>route.destination===effect);
          if(!incoming)continue;
          const routes=source.__routes.filter(route=>route.destination!==effect);
          for(const route of effect.__routes) {
            if(!routes.some(other=>other.destination===route.destination))
              routes.push({destination:route.destination,gain:incoming.gain*route.gain});
          }
          if(!routes.length)routes.push({destination:Out,gain:1});
          repairs.set(source,routes);
        }
      }
      const retiring=new Set([effect]),sources=__ribberSources();
      let changed=true;
      while(changed) {
        changed=false;
        for(const candidate of __ribberEffects) {
          if(candidate && !retiring.has(candidate) && candidate.__attachedFx &&
              candidate.__fxOwners.every(owner=>retiring.has(owner)) &&
              !sources.some(source=>!retiring.has(source) &&
                (repairs.get(source) || source.__routes).some(route=>route.destination===candidate))) {
            retiring.add(candidate);changed=true;
          }
        }
      }
      __ribberCheckCommands(retiring.size+[...repairs.values()].reduce((count,routes)=>count+1+routes.length,0));
      for(const [source,routes] of repairs) {
        const isEffect=source.__effect!==undefined;
        __ribberDisconnect(source,isEffect);
        routes.forEach(route=>__ribberConnect(source,isEffect,route.destination,route.gain));
      }
      for(const collection of effect.__fxCollections)collection.__retire(effect);
      alive=false;__ribberEffects[id]=null;
      __ribberSignals.forEach(signal=>signal.__forget({kind:"effect",id}));
      __ribberRetireSequences(target=>__ribberMatchesSequence({kind:"effect",id},target));
      for (const source of [...__ribberSynths,...__ribberEffects]) {
        if (!source) continue;
        const previous=source.__routes.length;
        source.__routes=source.__routes.filter(route=>route.destination!==effect);
        if (source.__routes.length!==previous && !source.__routes.length) {
          source.__routes=[{destination:Out,gain:1}];source.__connected=false;
        }
      }
      __ribberCommands.push({op:"effectstop",id});
      __ribberReleaseFxOwners([effect]);
      return effect;
    }
  };
  Object.defineProperty(effect,"__fxOwners",{value:[],writable:true});
  Object.defineProperty(effect,"__fxCollections",{value:[]});
  const properties=[["gain",0,1],["pan",-1,1]];
  if(kind!=="bus")properties.push(["mix",0,1]);
  if(kind==="delay") properties.push(["time",1/384000,2]);
  if(kind==="filter")properties.push(["cutoff",20,20000]);
  if(kind==="delay"||kind==="reverb")properties.push(["feedback",0,0.95]);
  if(kind==="bitcrusher")properties.push(["sampleRate",0,1],["bitDepth",1/16,1]);
  if(kind==="distortion")properties.push(["drive",1,20],["pregain",0,100],["postgain",0,10]);
  if(kind==="reverb")properties.push(["roomSize",0,1],["damping",0,1],["dry",0,1],["wet1",0,1],["wet2",0,1]);
  for(const [property,min,max] of properties) {
    const pan=property==="pan" && compatibility==="upstream";
    const nativeName={sampleRate:"samplerate",bitDepth:"bitdepth",roomSize:"roomsize"}[property]||property;
    const configName={sampleRate:"sample_rate",bitDepth:"bit_depth",roomSize:"room_size"}[property]||property;
    const initial=config[configName]===null ? property==="roomSize"?config.feedback/.98
      :property==="dry"?1-config.mix:config.mix:config[configName];
    __ribberProperty(effect,property,pan?(config.pan+1)/2:initial,pan?0:min,max,control=>{
      check();__ribberCommands.push({op:"param",id,effect:true,parameter:nativeName,control});
    },kind==="delay" && property==="time",{kind:"param",id,effect:true,parameter:nativeName},false,pan?__ribberPan:value=>value);
  }
  if(kind==="delay")Object.defineProperty(effect,"wetdry",{enumerable:true,
    get:()=>effect.mix,set:value=>{effect.mix=value;}});
  __ribberAttachAnalysis(effect,id,true);
  __ribberAttachInspection(effect,id,true,kind);
  effect=__ribberGuard(effect,kind==="bus"?"Bus2":kind);
  __ribberEffects[id]=effect;
  __ribberCommands.push({op:"effect",id,config});
  if(kind==="bus")__ribberTarget(effect).fx=__ribberFx([effect],effect);
  sources.forEach(source=>source.connect(effect));
  return effect;
}
function Delay(preset={},options) {return __ribberEffect("delay",preset,options);}
function Reverb(preset={},options) {return __ribberEffect("reverb",preset,options);}
function Freeverb(preset={},options) {return __ribberEffect("reverb",preset,options);}
function Filter(options={}) {return __ribberEffect("filter",options);}
function Distortion(preset={},options) {return __ribberEffect("distortion",preset,options);}
function BitCrusher(options={}) {return __ribberEffect("bitcrusher",options);}
function Bus2(preset={},options,...extra) {
  if(extra.length)throw new TypeError("Bus2 expects options or a preset and options");
  let name=null;
  if(typeof preset==="string"){name=preset;options=options===undefined?{}:options;}
  else {
    if(options!==undefined)throw new TypeError("Second options argument requires a bus preset");
    options=preset;
  }
  __ribberObject(options,"Bus2");
  for(const key of Object.keys(options)) {
    if(!["gain","pan","input","inputs"].includes(key))throw new RangeError("Unsupported Bus2 option: "+key);
  }
  if(options.gain!==undefined)__ribberNumber(options.gain,"bus gain",0,1);
  if(options.pan!==undefined)__ribberNumber(options.pan,"bus pan",__ribberCompatibility==="upstream"?0:-1,1);
  const delay=name && /^(delay|echoverb)\.(1\/[35689])(\.fb)?$/.exec(name);
  if(name!==null && name!=="spaceverb" && (!delay ||
      delay[1]==="echoverb" && !["1/3","1/6"].includes(delay[2]) ||
      delay[1]==="echoverb" && delay[3] ||
      delay[3] && !["1/3","1/6"].includes(delay[2])))
    throw new RangeError("Unsupported bus preset: "+name);
  const reverb=name==="spaceverb" || delay && delay[1]==="echoverb";
  const slots=1+(delay?1:0)+(reverb?1:0);
  if(__ribberEffects.filter(effect=>effect===null).length<slots)
    throw new RangeError("At most 8 active buses and effects");
  if(delay) {
    const [numerator,denominator]=delay[2].split("/").map(Number);
    __ribberSeconds(numerator/denominator,"delay time",1/384000,2);
  }
  const bus=__ribberEffect("bus",options);
  if(delay) {
    const [numerator,denominator]=delay[2].split("/").map(Number);
    bus.fx.delay=Delay({time:numerator/denominator,feedback:delay[3] ? .825 : .35,
      mix:delay[1]==="echoverb" || delay[2]==="1/6" && !delay[3] ? .5 : 1});
    bus.fx.add(bus.fx.delay);
    if(delay[3])Object.defineProperty(__ribberTarget(bus),"delay",{value:bus.fx.delay});
    for(const property of ["feedback","time"])
      Object.defineProperty(__ribberTarget(bus),property,{get:()=>bus.fx.delay[property],set:value=>{bus.fx.delay[property]=value;}});
  }
  if(reverb) {
    bus.fx.verb=Reverb("space");bus.fx.reverb=bus.fx.verb;bus.fx.add(bus.fx.verb);
  }
  return bus;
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
    if(shape.__textureRef)shape.__textureRef.__check();
    if(shape.__bumpRef)shape.__bumpRef.__check();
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
  if(__ribberShapeId>=2147483648)throw new RangeError("Geometry identifiers are exhausted");
  const node={id:__ribberShapeId++,kind,parameters,position:[0,0,0],rotation:[0,0,0,1],scale:1,
    color:[0.3,0.7,1],roughness:0.4,emission:0};
  let shape={
    __node:node,__children:children,
    render(quality,animate){
      const level=quality===undefined?null:__ribberQuality(quality);
      if(animate!==undefined&&typeof animate!=="boolean")throw new TypeError("Render animation requires a boolean");
      if(level!==null){__ribberCamera.quality=level;__ribberCamera.fractal=typeof quality==="string"&&quality.startsWith("fractal.");__ribberCommitCamera();}
      if(animate!==undefined)Graphics.animate=animate;
      __ribberRoot=shape;__ribberCommitScene();return shape;
    },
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
      material=__ribberMaterial(material);
      function apply(geometry){geometry.__node.color=material.color.slice();geometry.__node.roughness=material.roughness;geometry.__node.emission=material.emission;
        geometry.__node.material=material.material;geometry.__children.forEach(apply);}
      apply(shape);__ribberCommitScene();return shape;
    }
  };
  function property(object,name,initial,min,max,change,targetName=name) {
    __ribberProperty(object,name,initial,min,max,control=>{
      if(control.kind==="value"){change(control.value);__ribberCommitScene();}
      __ribberCommands.push({op:"graphicparam",id:node.id,property:targetName,control});
    },false,{kind:"graphic",id:node.id,property:targetName});
  }
  if(["sphere","torus","torus82"].includes(kind))property(shape,"radius",parameters[0],0.05,kind==="sphere"?4:2,n=>{node.parameters[0]=n;});
  if(kind==="box")property(shape,"size",parameters[0],0.05,2,n=>{node.parameters=[n,n,n];});
  if(kind==="twist")property(shape,"amount",parameters[0],-8,8,n=>{node.parameters[0]=n;});
  if(kind==="repeat") {
    shape.distance={};
    for(const [index,name] of ["x","y","z"].entries())
      property(shape.distance,name,parameters[index],.05,4,n=>{node.parameters[index]=n;},"distance"+name);
    shape.distance=__ribberGuard(shape.distance,"repeat distance");
  }
  if(["julia","mandelbulb"].includes(kind))property(shape,"fold",parameters[0],kind==="julia"?0:1,16,n=>{node.parameters[0]=n;});
  if(["roundunion","roundintersection","stairsunion"].includes(kind))property(shape,"c",parameters[0],0,2,n=>{node.parameters[0]=n;});
  if(children.length)shape.a=children[0];
  if(children.length===2)shape.b=children[1];
  if(children.length===1)shape.child=children[0];
  shape.position={};
  shape.stop=()=>{__ribberStopShapeSequences(shape);return shape;};
  for(const [index,name] of ["x","y","z"].entries())property(shape.position,name,0,-10,10,n=>{node.position[index]=n;});
  property(shape,"rotation",0,-36000,36000,()=>{});
  __ribberInstallTextures(shape);
  shape.position=__ribberGuard(shape.position,"position");
  shape=__ribberGuard(shape,"geometry");
  return shape;
}
function Sphere(radius=1){__ribberNumber(radius,"radius",0.05,4);return __ribberShape("sphere",[radius,0,0]);}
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

var __ribberCamera={position:[0,0,5],target:[0,0,0],fov:50,fog:0.025,quality:2,rotation:0,fractal:false};
var __ribberKnownCameraPosition=[true,true,true];
function __ribberCommitCamera(targetChanged=false){__ribberCommands.push({op:"camera",snapshot:true,target_changed:targetChanged,validate_pose:__ribberKnownCameraPosition.every(Boolean),camera:{...__ribberCamera,position:__ribberCamera.position.slice(),target:__ribberCamera.target.slice()}});}
var Graphics={camera:{pos:{},lookAt(x=0,y=0,z=0){__ribberCamera.target=[x,y,z].map(n=>__ribberNumber(n,"camera target",-20,20));__ribberCommitCamera(true);}}};
Graphics.clear=()=>{
  __ribberFlushScene();__ribberRetireSequences(target=>target.kind==="graphic");
  __ribberSignals.forEach(signal=>signal.__forget(null));
  __ribberRoot=null;__ribberCommands.push({op:"graphicclear"});
  __ribberResetLighting();
  __ribberResetVideo();
};
for(const [index,name] of ["x","y","z"].entries()){
  __ribberSceneProperty(Graphics.camera.pos,name,__ribberCamera.position[index],-20,20,"camera"+name,value=>{
    __ribberCamera.position[index]=value;__ribberCommitCamera();
  });
}
__ribberSceneProperty(Graphics.camera,"fov",50,10,120,"camerafov",value=>{__ribberCamera.fov=value;__ribberCommitCamera();});
__ribberSceneProperty(Graphics.camera,"rotation",0,-1000,1000,"camerarotation",value=>{
  __ribberCamera.rotation=value;__ribberCommitCamera();
});
__ribberSceneProperty(Graphics,"fog",.025,0,1,"fog",value=>{__ribberCamera.fog=value;__ribberCommitCamera();});
Object.defineProperty(Graphics,"quality",{get:()=>(__ribberCamera.fractal?"fractal.":"")+["low","med","high"][__ribberCamera.quality-1],set:value=>{
  __ribberCamera.quality=__ribberQuality(value);__ribberCamera.fractal=typeof value==="string"&&value.startsWith("fractal.");__ribberCommitCamera();
}});
__ribberInstallLighting(Graphics);

var Gibber={
  clear(){
    __ribberFlushScene();
    __ribberRetireSequences(()=>true,false);
    __ribberSynths.forEach(synth=>{if(synth)synth.__retire();});
    __ribberEffects.forEach(effect=>{if(effect)effect.__retire();});
    __ribberSignals.forEach(signal=>signal.__retire());__ribberSignals.length=0;
    __ribberSynths.fill(null);__ribberEffects.fill(null);
    __ribberRoot=null;onframe=null;
    __ribberCommands.push({op:"clear"});
    __ribberResetAnalysis();
    __ribberResetLighting();
    __ribberResetVideo();
  }
};
Object.defineProperty(Gibber,"compatibility",{enumerable:true,get:()=>__ribberCompatibility,set:value=>{
  if(!["native","upstream"].includes(value))throw new TypeError("Gibber.compatibility expects native or upstream");
  __ribberCompatibility=value;
}});
Object.defineProperty(Gibber,"seed",{enumerable:true,get:()=>__ribberSeed,set:value=>{
  if(!Number.isInteger(value) || value<0 || value>4294967295)
    throw new RangeError("Gibber.seed requires an unsigned 32-bit integer");
  __ribberSeed=value;__ribberRandomState=value;
}});
Clock=__ribberGuard(Clock,"Clock");
Theory=__ribberGuard(Theory,"Theory");
Out=__ribberGuard(Out,"Out");
Graphics.camera.pos=__ribberGuard(Graphics.camera.pos,"camera position");
Graphics.camera=__ribberGuard(Graphics.camera,"camera");
Graphics=__ribberGuard(Graphics,"Graphics");
var camera=Graphics.camera;
Gibber=__ribberGuard(Gibber,"Gibber");
for(const [name,maximum] of Object.entries({Synth:2,Monosynth:2,FM:2,PolySynth:2,PolyFM:2,PolyMono:2,
  Sine:1,Pluck:1,Conga:1,PolyConga:1,Kick:2,Snare:2,Hat:1,Drums:1,Sampler:2,Freesound:2,Soundfont:2,
  Delay:2,Reverb:2,Freeverb:2,Filter:1,Distortion:2,BitCrusher:1,Bus2:2,Pattern:1,Euclid:3,lfo:5,sine:3,gen:1,cycle:1,beats:1,
  phasor:3,accum:3,noise:0,sah:3,btof:1,btos:1,stob:1,mstos:1,btoms:1,ms:1,samples:1,time:1,Material:6,Vec3:3,Light:2,Background:1,Fog:2,Blur:1,Invert:1,Sphere:1,Box:3,
  Torus:2,Torus82:2,Plane:2,Twist:2,Repeat:2,Julia:1,Mandelbulb:1,Texture:2,RoundUnion:3,RoundIntersection:3,StairsUnion2:18,
  Union:2,Difference:2,Intersection:2,SmoothUnion:3,rndf:4,rndi:4,Rndf:4,Rndi:4})) {
  globalThis[name]=__ribberArity(globalThis[name],name,maximum);
}
for(const name of ["Synth","Monosynth","FM","PolySynth","PolyFM","PolyMono","Sine","Pluck","Conga","PolyConga"]) {
  const constructor=globalThis[name],named=!["Sine","Pluck","Conga","PolyConga"].includes(name);
  for(let voices=1;voices<=8;voices++)constructor[voices]=__ribberArity((preset={},options)=>{
    if(typeof preset==="string" && named) {
      options=options===undefined?{}:options;__ribberObject(options,name);
      if(options.maxVoices!==undefined && options.maxVoices!==voices)
        throw new TypeError("Voice shorthand conflicts with maxVoices");
      const settings=Object.assign({},options,{voices});delete settings.maxVoices;
      return constructor(preset,settings);
    }
    if(options!==undefined)throw new TypeError("Second options argument requires a preset name");
    __ribberObject(preset,name);
    if(preset.maxVoices!==undefined && preset.maxVoices!==voices)
      throw new TypeError("Voice shorthand conflicts with maxVoices");
    const settings=Object.assign({},preset,{voices});delete settings.maxVoices;
    return constructor(settings);
  },name+"["+voices+"]",named?2:1);
}
const __ribberFrozenValues=new WeakMap();
function __ribberFreeze(value) {
  if(value && typeof value==="object") {
    if(__ribberFrozenValues.has(value))return __ribberFrozenValues.get(value);
    for(const [key,child] of Object.entries(value))value[key]=__ribberFreeze(child);
    Object.freeze(value);
    const fail=()=>{throw new TypeError("Preset metadata is read-only");};
    const frozen=new Proxy(value,{set:fail,defineProperty:fail,deleteProperty:fail});
    __ribberFrozenValues.set(value,frozen);__ribberFrozenValues.set(frozen,frozen);
    return frozen;
  }
  return value;
}
function __ribberCatalog(name,settings,controls,effects=__ribberPresetEffects) {
  const constructor=globalThis[name],presets={};
  for(const [preset,values] of Object.entries(settings)) {
    const owned=effects[preset]||[];
    presets[preset]=__ribberFreeze({
      family:name,name:preset,approximation:true,
      settings:Object.assign({},values),controls:{
        constructor:controls.constructor.filter(key=>values.instrument!=="rhodes" || !["waveform","pulsewidth","antialias","detune2","detune3"].includes(key)),
        mutable:[...controls.mutable.filter(key=>values.instrument!=="rhodes" || !["waveform","pulsewidth","antialias","detune2","detune3"].includes(key)),
          ...(name==="Bus2" && owned.some(effect=>effect.kind==="delay")?["time","feedback"]:[])]},
      effects:owned.map(effect=>({kind:effect.kind,options:Object.assign({},effect.options)})),
      ownership:owned.length?"owned; shared effects survive disposal":"none"
    });
    Object.defineProperty(constructor,preset,{get:()=>constructor(preset),
      set:()=>{throw new TypeError("Preset accessors are read-only");}});
  }
  const metadata=__ribberFreeze(presets);
  const readonly=()=>{throw new TypeError("Preset catalogs are read-only");};
  Object.defineProperty(constructor,"presets",{get:()=>metadata,set:readonly});
  const list=__ribberArity(()=>{
    const names=Object.keys(presets).sort();console.log(names);return names;
  },name+".list",0);
  Object.defineProperty(constructor,"list",{get:()=>list,set:readonly});
}
const __ribberPitchedControls={
  constructor:["gain","pan","attack","decay","sustainLevel","hold","release","voices","maxVoices",
    "frequency","octave","spread","cutoff","Q","filter","filterModel","filterMode","saturation","glide",
    "sustainTime","sustain","useADSR","shape","filterMult","loudness"],
  mutable:["gain","pan","attack","decay","sustainLevel","hold","release","frequency","octave",
    "spread","cutoff","Q","filter","filterModel","filterMode","saturation","glide",
    "sustainTime","sustain","useADSR","shape","filterMult","loudness"]
};
for(const name of ["Synth","PolySynth","Monosynth","PolyMono"])__ribberCatalog(name,
  name.includes("Mono")?__ribberMonoPresets:__ribberPresets,
  {constructor:[...__ribberPitchedControls.constructor,"waveform","pulsewidth","antialias",...(name.includes("Mono")?["detune2","detune3"]:[])],
    mutable:[...__ribberPitchedControls.mutable,"waveform","pulsewidth","antialias",...(name.includes("Mono")?["detune2","detune3"]:[])]});
for(const name of ["FM","PolyFM"])__ribberCatalog(name,__ribberFmPresets,
  {constructor:[...__ribberPitchedControls.constructor,"cmRatio","index","feedback"],mutable:[...__ribberPitchedControls.mutable,"cmRatio","index","feedback"]});
for(const name of ["Sine","Pluck","Conga","PolyConga"])__ribberCatalog(name,{},
  {constructor:[...__ribberPitchedControls.constructor,...(name==="Pluck"?["blend"]:[])],
    mutable:[...__ribberPitchedControls.mutable,...(name==="Pluck"?["blend"]:[])]});
for(const [name,instrument] of [["Kick","kick"],["Snare","snare"],["Hat","hat"]])
  __ribberCatalog(name,__ribberDrumPresets[instrument],
    {constructor:["gain","pan","attack","decay","sustainLevel","hold","release","voices","maxVoices"],
     mutable:["gain","pan","attack","decay","sustainLevel","hold","release"]});
const __ribberEffectControls={constructor:["gain","pan","input","mix","feedback"],mutable:["gain","pan","mix","feedback"]};
for(const name of ["Reverb","Freeverb"])__ribberCatalog(name,{space:{feedback:.85,mix:.75}},
  {constructor:[...__ribberEffectControls.constructor,"roomSize","damping","dry","wet1","wet2"],
    mutable:[...__ribberEffectControls.mutable,"roomSize","damping","dry","wet1","wet2"]},{});
__ribberCatalog("Distortion",{earshred:{pregain:100,drive:5,postgain:.06,mix:1}},
  {constructor:["gain","pan","input","mix","drive","pregain","postgain"],mutable:["gain","pan","mix","drive","pregain","postgain"]},{});
__ribberCatalog("Delay",{short:{time:ms(125),feedback:.3,mix:.35}},
  {constructor:[...__ribberEffectControls.constructor,"time","wetdry"],mutable:[...__ribberEffectControls.mutable,"time","wetdry"]},{});
__ribberCatalog("BitCrusher",{},
  {constructor:["gain","pan","input","mix","sampleRate","bitDepth"],mutable:["gain","pan","mix","sampleRate","bitDepth"]},{});
const __ribberBusPresets={spaceverb:{}},__ribberBusEffects={spaceverb:[{kind:"reverb",options:{feedback:.85,mix:.75}}]};
for(const fraction of [3,5,6,8,9]) {
  const preset="delay.1/"+fraction;
  __ribberBusPresets[preset]={};
  __ribberBusEffects[preset]=[{kind:"delay",options:{time:1/fraction,feedback:.35,mix:fraction===6?.5:1}}];
}
for(const fraction of [3,6]) {
  const delay="delay.1/"+fraction+".fb",echo="echoverb.1/"+fraction;
  __ribberBusPresets[delay]={};__ribberBusPresets[echo]={};
  __ribberBusEffects[delay]=[{kind:"delay",options:{time:1/fraction,feedback:.825,mix:1}}];
  __ribberBusEffects[echo]=[{kind:"delay",options:{time:1/fraction,feedback:.35,mix:.5}},
    {kind:"reverb",options:{feedback:.85,mix:.75}}];
}
__ribberCatalog("Bus2",__ribberBusPresets,
  {constructor:["gain","pan","input","inputs"],mutable:["gain","pan"]},__ribberBusEffects);
