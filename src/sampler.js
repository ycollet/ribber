function __ribberSamplerEvent(synth,name,kind,minimum,maximum) {
  const target={kind:kind==="rate"?"rate":"pickplay",id:synth.__id};
  const validate=value=>__ribberNumber(value,name,minimum,maximum);
  function event(value=kind==="rate"?1:0) {
    synth.__check();
    __ribberCommands.push({op:"pitchnote",id:synth.__id,value:validate(value),kind});
    return synth;
  }
  event.seq=(values,durations=1/4,number=0,delay=0,...extra)=>{
    synth.__check();
    const schedule=__ribberSchedule(number,delay,extra);
    const generated=__ribberGeneratedValues(values,minimum,maximum);
    const rhythm=__ribberRhythm(durations);
    const binding=__ribberRegisterSequence(event,target,schedule,values,durations,{min:minimum,max:maximum,count:1});
    __ribberCommands.push({op:"sequence",id:synth.__id,target,
      values:generated.values.map(value=>value===null||value===_?null:validate(value)),
      durations:rhythm.durations,gates:rhythm.gates,schedule,binding,
      signal:generated.signal,signals:generated.signals,signal_indices:generated.signal_indices,
      random:__ribberRandomRhythm(generated.random,rhythm)});
    return synth;
  };
  event.seq.stop=__ribberArity(()=>{synth.__check();__ribberStopSequences(target);return synth;},name+".seq.stop",0);
  return __ribberMethod(event,name,1);
}
function Sampler(path,options={}) {
  if(path && !Array.isArray(path) && typeof path==="object") {
    if(arguments.length>1)throw new TypeError("Sampler object options cannot use a second argument");
    options=Object.assign({},path);path=options.files;delete options.files;
  }
  __ribberOptions(options,"Sampler",["gain","pan","attack","decay","sustain","sustainLevel","hold","release","voices",
    "maxVoices","spread","saturation","glide","cutoff","Q","q","filter","filterModel","filterMode",
    "sustainTime","useADSR","shape","filterMult","loudness","rate","start","end","loops"]);
  const settings={rate:options.rate===undefined?1:options.rate,start:options.start===undefined?0:options.start,
    end:options.end===undefined?1:options.end,loops:options.loops===undefined?0:Number(options.loops)};
  for(const [name,min,max] of [["rate",-16,16],["start",0,1],["end",0,1],["loops",0,1]])
    __ribberNumber(settings[name],name,min,max);
  if(settings.start>=settings.end)throw new RangeError("Sampler start must precede end");
  const requested=Array.isArray(path)?path:[path];
  if(!requested.length||requested.length>8||requested.some(value=>typeof value!=="string"||!value.length||value.length>4096))
    throw new TypeError("Sampler expects one to eight local WAV paths");
  if(!__ribberSynths.includes(null))throw new RangeError("At most 16 active instruments");
  const paths=JSON.parse(__ribberSampleFiles(JSON.stringify(requested),false));
  __ribberCheckCommands(paths.length+5);
  const sampleOptions=Object.assign({attack:0.001,decay:0,sustainLevel:1,hold:10,release:0.02},options);
  for(const key of Object.keys(settings))delete sampleOptions[key];
  if(options.sustain!==undefined && __ribberCompatibility==="native" && options.useADSR!==true)
    delete sampleOptions.sustainLevel;
  const synth=__ribberTrigger(__ribberSynth(sampleOptions,undefined,false,"Sampler"));
  const raw=__ribberTarget(synth);
  paths.forEach((path,index)=>__ribberCommands.push({op:"sampleslot",id:synth.__id,index,path}));
  Object.defineProperty(raw,"length",{value:paths.length,enumerable:true});
  Object.defineProperty(raw,"files",{value:__ribberFreeze(paths.slice()),enumerable:true});
  raw.note=__ribberSamplerEvent(synth,"note","rate",-16,16);
  raw.pickplay=__ribberSamplerEvent(synth,"pickplay","pick",0,paths.length-1);
  for(const [name,initial,min,max] of [["pick",0,0,paths.length],["rate",settings.rate,-16,16],
    ["start",settings.start,0,1],["end",settings.end,0,1],["loops",settings.loops,0,1]]) {
    const target={kind:"param",id:synth.__id,effect:false,parameter:name};
    const send=control=>{
      synth.__check();
      if(name==="pick"&&control.kind==="value"&&control.value>=paths.length)
        throw new RangeError("Sample index exceeds the loaded bank");
      __ribberCommands.push({op:"param",id:synth.__id,effect:false,parameter:name,control});
    };
    __ribberProperty(synth,name,initial,min,max,send,false,target,name==="pick");
    if(name!=="pick"&&initial!==({rate:1,start:0,end:1,loops:0}[name]))send({kind:"value",value:initial});
  }
  return synth;
}
for(let voices=1;voices<=8;voices++)
  Sampler[voices]=__ribberArity((path,...args)=>{
    let options=args.length?args[0]:{};
    if(path&&typeof path==="object"&&!Array.isArray(path)) {
      if(args.length)throw new TypeError("Sampler object options cannot use a second argument");
      options=Object.assign({},path);path=options.files;delete options.files;
    }
    __ribberObject(options,"Sampler");
    if(options.maxVoices!==undefined&&options.maxVoices!==voices||options.voices!==undefined&&options.voices!==voices)
      throw new TypeError("Sampler voice shorthand conflicts with voice count");
    options=Object.assign({},options,{voices});delete options.maxVoices;
    return Sampler(path,options);
  },"Sampler["+voices+"]",2);
Object.defineProperty(Sampler,"list",{value:__ribberArity((path=".")=>{
  if(typeof path!=="string")throw new TypeError("Sampler.list expects a local directory");
  const paths=JSON.parse(__ribberSampleFiles(JSON.stringify([path]),true));
  console.log(paths);return paths;
},"Sampler.list",1)});
