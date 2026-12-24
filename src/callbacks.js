const __ribberCallbacks=Array(16).fill(null);
let __ribberCallbackGlobals=[];
let __ribberCallbackSerial=0;

function __ribberCallbackState(value,depth=0,budget={values:0,fields:0}) {
  if(depth>4)throw new RangeError("Callback state allows four nesting levels");
  if(typeof value==="number") {
    if(++budget.values>64)throw new RangeError("Callback state allows 64 numeric values");
    return __ribberNumber(value,"callback state",-1000000,1000000);
  }
  if(value && typeof value.__id==="number" && typeof value.__check==="function") {
    if(!__ribberSynths[value.__id] || __ribberTarget(__ribberSynths[value.__id])!==__ribberTarget(value))
      throw new TypeError("Callback instrument captures require native instrument handles, not graphics or signals");
    value.__check();return {__instrument:value.__id};
  }
  if(Array.isArray(value)) {
    if(value.length<1 || value.length>64)throw new RangeError("Callback arrays require one to 64 numbers");
    return value.map(entry=>{
      if(typeof entry!=="number")throw new TypeError("Callback arrays require numbers");
      return __ribberCallbackState(entry,depth,budget);
    });
  }
  if(value && Object.getPrototypeOf(value)===Object.prototype) {
    const entries=Object.entries(value);
    if(entries.length>64)throw new RangeError("Callback objects allow 64 fields");
    budget.fields+=entries.length;
    if(budget.fields>256)throw new RangeError("Callback objects allow 256 total fields");
    if(entries.some(([name])=>name.startsWith("__")))
      throw new TypeError("Callback state reserves double-underscore property names");
    return Object.fromEntries(entries.map(([name,value])=>[name,__ribberCallbackState(value,depth+1,budget)]));
  }
  throw new TypeError("Callback captures require numeric state or native instruments");
}
function __ribberCompileNative(callback,captures={},filter=false,video=false) {
  if(typeof callback!=="function")throw new TypeError("Native callbacks require a function");
  __ribberObject(captures,"callback captures");
  const entries=Object.entries(captures);
  if(entries.length>16)throw new RangeError("Callbacks allow sixteen explicit captures");
  const budget={values:0,fields:0};
  const state=entries.map(([name,value])=>({name,value:__ribberCallbackState(value,0,budget)}));
  const compiled=JSON.parse(__ribberCompileCallback(
    Function.prototype.toString.call(__ribberTarget(callback)),
    JSON.stringify(state),JSON.stringify(video?[]:__ribberCallbackGlobals),filter,video==="drawing"));
  if(!video)__ribberCallbackGlobals=compiled.globals;
  return compiled.program;
}
function __ribberDefineCallback(callback,name,captures={},recurring=false,filter=false) {
  if(typeof name!=="string" || name.length<1 || name.length>32)
    throw new TypeError("Callback names require one to 32 characters");
  const program=__ribberCompileNative(callback,captures,filter);
  let id=__ribberCallbacks.findIndex(entry=>entry && entry.name===name);
  if(id<0)id=__ribberCallbacks.indexOf(null);
  if(id<0)throw new RangeError("At most sixteen native callbacks; clear a callback to reclaim it");
  __ribberCheckCommands(1);
  const record={name};
  const check=()=>{if(__ribberCallbacks[id]!==record)throw new Error("This callback was cleared or replaced");};
  const handle=[0];
  Object.defineProperty(handle,"__callback",{value:id});
  for(const action of ["start","stop","clear"])Object.defineProperty(handle,action,{
    value:__ribberArity(()=>{
      check();__ribberCommands.push({op:"callbackcontrol",id,action});
      if(action==="clear")__ribberCallbacks[id]=null;
      return handle;
    },"Callback."+action,0)
  });
  Object.defineProperty(handle,"__check",{value:check});
  __ribberCallbacks[id]=record;
  __ribberCommands.push({op:"callbackdefine",id,program,recurring,run:false});
  return handle;
}
function run(callback,captures={}) {
  const program=__ribberCompileNative(callback,captures);
  __ribberCheckCommands(1);
  __ribberCommands.push({op:"callbackdefine",id:16,program,recurring:false,run:true});
}
function fn(callback,captures={}) {
  return __ribberDefineCallback(callback,"fn"+(__ribberCallbackSerial++),captures);
}
function tr(callback,name,captures={}) {
  return __ribberDefineCallback(callback,name,captures,true);
}
function Seq(options) {
  __ribberOptions(options,"Seq",["values","timings"]);
  const values=options.values;
  if(!values || !Number.isInteger(values.__callback))
    throw new TypeError("Native Seq requires values: fn(callback, captures)");
  values.__check();
  const timings=Array.isArray(options.timings)?options.timings:[options.timings??1/4];
  __ribberArray(timings,"Callback timings").forEach(value=>__ribberNumber(value,"Callback timing",1/1024,16));
  return {
    start:__ribberArity(()=>{
      values.__check();
      __ribberCommands.push({op:"callbackschedule",id:values.__callback,timings});
      return values;
    },"Seq.start",0),
    stop:values.stop,clear:values.clear
  };
}
const global=Object.freeze({
  main:__ribberArity(callback=>{
    if(typeof callback!=="function")throw new TypeError("global.main requires a function");
    return callback();
  },"global.main",1)
});
function __ribberPerformance(id,values,pitch,velocity=1,duration=1/4) {
  __ribberCommands.push({op:"performance",id,values,pitch,
    velocity:__ribberNumber(velocity,"Note loudness",0,16),
    duration:__ribberNumber(duration,"Note duration",1/1024,16)});
}
