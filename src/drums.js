function Hex(mask,time=1/16,rotation=0) {
  __ribberNumber(time,"Hex step duration",1/1024,16);
  if(!Number.isInteger(rotation))throw new TypeError("Hex rotation must be an integer");
  let bits;
  if(typeof mask==="string") {
    if(!/^[0-9a-fA-F]{1,16}$/.test(mask))throw new TypeError("Hex requires one to sixteen hexadecimal digits");
    bits=Array.from(mask,character=>parseInt(character,16).toString(2).padStart(4,"0")).join("");
  } else {
    if(!Number.isSafeInteger(mask)||mask<0)throw new RangeError("Hex requires a nonnegative safe integer");
    bits=mask.toString(2).padStart(16,"0");
  }
  const pattern=__ribberPattern({__euclid:true,__hex:true,durations:Array(bits.length).fill(time),
    gates:Array.from(bits,bit=>bit==="1")});
  if(rotation)pattern.rotate(rotation);
  return pattern;
}

const __ribberPercussion={
  kick:{name:"Kick",decay:.02,release:.2},
  snare:{name:"Snare",decay:.02,release:.08},
  hat:{name:"Hat",decay:.02,release:.08},
  clap:{name:"Clap",decay:.06,release:.1},
  clave:{name:"Clave",decay:.025,release:.025},
  cowbell:{name:"Cowbell",decay:.1,release:.1}
};
function __ribberDrum(instrument,preset={},options) {
  const spec=__ribberPercussion[instrument];
  return __ribberTrigger(__ribberSynth(preset,options,false,spec.name,__ribberDrumPresets[instrument],
    {instrument,attack:.001,decay:spec.decay,release:spec.release,gain:.2}));
}
function Kick(preset={},options){return __ribberDrum("kick",preset,options);}
function Snare(preset={},options){return __ribberDrum("snare",preset,options);}
function Hat(preset={},options){return __ribberDrum("hat",preset,options);}
function Clap(preset={},options){return __ribberDrum("clap",preset,options);}
function Clave(preset={},options){return __ribberDrum("clave",preset,options);}
function Cowbell(preset={},options){return __ribberDrum("cowbell",preset,options);}
const __ribberKitTracks=[
  {code:"kd",name:"kick",create:Kick,strength:1},
  {code:"sd",name:"snare",create:Snare,strength:1},
  {code:"ch",name:"closedHat",create:options=>Hat(Object.assign({decay:.1},options)),strength:.2},
  {code:"oh",name:"openHat",create:options=>Hat(Object.assign({decay:.5,release:.2},options)),strength:.2},
  {code:"cp",name:"clap",create:Clap,strength:.5},
  {code:"cb",name:"cowbell",create:Cowbell,strength:.5}
];
function __ribberKit(options,electronic) {
  const name=electronic?"EDrums":"Drums";
  __ribberObject(options,name);
  const tracks=__ribberKitTracks.slice(0,electronic?6:4);
  if(__ribberSynths.filter(synth=>synth===null).length<tracks.length)
    throw new RangeError(name+" exceeds the sixteen native instrument slots");
  __ribberCheckCommands(tracks.length);
  const voices=tracks.map(track=>track.create(options));
  const lookup=key=>{
    const alias={sn:"sd",hh:"ch",hat:"ch"}[key]||key;
    const numeric=typeof alias==="string"&&/^\d+$/.test(alias)?Number(alias):alias;
    const index=Number.isSafeInteger(numeric)?numeric:tracks.findIndex(track=>track.code===alias||track.name===alias);
    if(index<0||index>=voices.length)throw new RangeError("Unknown "+name+" instrument: "+String(key));
    return index;
  };
  let drums={
    __voices:voices,__alive:()=>voices.every(voice=>voice.__alive()),
    __check:()=>voices.forEach(voice=>voice.__check()),
    __track:key=>voices[lookup(key)],
    play(key){drums.__check();const index=lookup(key);voices[index].trigger(tracks[index].strength);return drums;},
    tidal(pattern,duration=1) {
      drums.__check();
      if(typeof pattern!=="string")throw new TypeError(name+".tidal expects a pattern string");
      __ribberCheckCommands(voices.length);
      const seed=__ribberNextSeed();
      voices.forEach((voice,drum)=>{
        __ribberRegisterSequence(voice.note.tidal,{kind:"tidal",id:voice.__id},{number:0,delay:0});
        __ribberCommands.push({op:"drumtidal",id:voice.__id,drum,kit_size:voices.length,pattern,duration,seed});
      });
      return drums;
    },
    stop(){drums.__check();__ribberCheckCommands(voices.length);voices.forEach(voice=>voice.stop());return drums;},
    dispose(){drums.__check();voices.forEach(voice=>voice.dispose());return drums;},
    connect(destination=Out,gain=1){
      drums.__check();
      if(drums.fx.length)drums.fx[drums.fx.length-1].connect(destination,gain);
      else voices.forEach(voice=>voice.connect(destination,gain));
      return drums;
    },
    disconnect(){
      drums.__check();
      if(drums.fx.length)drums.fx[drums.fx.length-1].disconnect();
      else voices.forEach(voice=>voice.disconnect());
      return drums;
    }
  };
  for(const [index,track] of tracks.entries())
    for(const key of [track.code,track.name,index])Object.defineProperty(drums,key,{value:voices[index],enumerable:true});
  Object.defineProperty(drums,"hat",{value:voices[2],enumerable:true});
  Object.defineProperty(drums,"hh",{value:voices[2],enumerable:true});
  Object.defineProperty(drums,"sn",{value:voices[1],enumerable:true});
  drums=__ribberGuard(drums,name);
  __ribberTarget(drums).fx=__ribberFx(voices,drums);
  return drums;
}
function Drums(options={}){return __ribberKit(options,false);}
function EDrums(options={}){return __ribberKit(options,true);}

function __ribberSequenceGroup(entries,check,owner,retire) {
  const control=(action,args)=>{
    check();
    const children=entries();
    children.forEach(child=>child.__check());
    if(action==="start")__ribberSchedule(0,args[0]);
    __ribberCheckCommands(children.length*(action==="clear"?2:1));
    children.forEach(child=>child[action](...args));
    if(action==="clear")retire();
    return owner();
  };
  return {
    start(delay=0){return control("start",[delay]);},
    stop(){return control("stop",[]);},
    clear(){return control("clear",[]);}
  };
}
function __ribberPatternGroup(patterns,owner) {
  patterns=[...new Set(patterns)];
  for(const [kind,maximum] of Object.entries(__ribberPatternMethods)) {
    const method=__ribberArity((...args)=>{
      owner.__check();
      const plans=patterns.map(pattern=>{
        const meta=__ribberLivePatterns.get(pattern);
        const operation=__ribberPatternOperation(meta,kind,args);
        const next=__ribberPatternEdit(meta,operation);
        __ribberPatternValidate(meta,next);
        return {meta,operation,next};
      });
      __ribberCheckCommands(patterns.reduce((count,pattern)=>{
        const meta=__ribberLivePatterns.get(pattern);
        return count+(meta.links.length?(meta.nativeAudio?1:2):0);
      },0));
      plans.forEach(({meta,operation,next})=>__ribberCommitPattern(meta,operation,next));
      return __ribberPublic(owner);
    },"Steps."+kind,maximum);
    method.seq=__ribberArity((values,timings=1,number=0,delay=0)=>{
      owner.__check();
      __ribberSchedule(number,delay);
      __ribberRhythm(timings);
      const plans=patterns.map(pattern=>__ribberPreparePatternSequence(__ribberLivePatterns.get(pattern),kind,values,timings,number,delay));
      for(const scope of ["audio","graphics"]) {
        const existing=__ribberSequences.filter(entry=>entry.target.kind==="pattern"&&entry.target[scope]);
        const added=plans.filter(plan=>plan.target[scope]&&!existing.some(entry=>
          entry.number===number&&__ribberMatchesSequence(plan.target,entry.target))).length;
        if(existing.length+added>64)throw new RangeError("At most 64 pattern transformation sequences per output");
      }
      __ribberCheckCommands(patterns.reduce((count,pattern)=>count+(__ribberLivePatterns.get(pattern).nativeAudio?1:2),0));
      plans.forEach(__ribberCommitPatternSequence);
      const children=patterns.map(pattern=>pattern[kind][number]);
      let alive=true;
      const check=()=>{owner.__check();if(!alive)throw new Error("This Steps sequence was cleared");};
      let group;
      group=__ribberGuard({
        number,get isRunning(){return alive&&children.every(child=>child.isRunning);},
        ...__ribberSequenceGroup(()=>children,check,()=>group,()=>{alive=false;})
      },"Steps sequence");
      method[number]=group;
      return __ribberPublic(owner);
    },"Steps."+kind+".seq",4);
    method.seq.stop=__ribberArity(()=>{owner.__check();__ribberCheckCommands(patterns.length);
      patterns.forEach(pattern=>pattern[kind].seq.stop());return __ribberPublic(owner);},"Steps."+kind+".seq.stop",0);
    Object.defineProperty(owner,kind,{value:method,enumerable:true,writable:true});
  }
}
function __ribberStepValues(score) {
  if(score.length<1||score.length>64)throw new RangeError("Step strings require one to sixty-four entries");
  return Array.from(score,symbol=>{
    if(symbol==="."||symbol==="0")return null;
    if(symbol==="x")return 1;
    if(symbol==="X")return 1.5;
    if(/^[1-9a-fA-F]$/.test(symbol))return parseInt(symbol,16)/15;
    throw new TypeError("Step strings accept x, X, hexadecimal strengths, and periods");
  });
}
function Steps(scores,target) {
  __ribberObject(scores,"Steps");
  if(!target||typeof target.__check!=="function"||
    !target.__track&&(!Number.isInteger(target.__id)||typeof target.note!=="function"))
    throw new TypeError("Steps requires an instrument or drum kit");
  target.__check();
  const keys=Object.keys(scores);
  if(keys.length<1||keys.length>64)throw new RangeError("Steps supports one to sixty-four tracks");
  const tracks=keys.map(key=>{
    const voice=target.__track?target.__track(key):target;
    if(!target.__track && !/^-?\d+$/.test(key))throw new TypeError("Instrument Steps keys must be integer scale degrees");
    const destination=target.__track?{kind:"trigger",id:voice.__id}
      :{kind:"step",id:voice.__id,degree:__ribberDegree(Number(key),__ribberLimits(voice.__compatibility).degree)};
    const string=typeof scores[key]==="string";
    const pattern=__ribberPattern(string?__ribberStepValues(scores[key]):scores[key]);
    const values=string?__ribberArray(pattern,"Step strengths"):[1];
    values.forEach(value=>{if(value!==null&&value!==_)__ribberNumber(value,"Step strength",0,16);});
    const timings=string?1/values.length:pattern;
    const rhythm=__ribberRhythm(timings);
    return {key,destination,pattern,values,timings,rhythm,string};
  });
  if(new Set(tracks.map(track=>JSON.stringify(track.destination))).size!==tracks.length)
    throw new TypeError("Step keys must target distinct notes or kit instruments");
  const current=__ribberSequences.filter(entry=>entry.target.kind!=="pattern"&&entry.target.kind!=="graphic");
  const added=tracks.filter(track=>!current.some(entry=>entry.number===0&&__ribberMatchesSequence(track.destination,entry.target))).length;
  if(current.length+added>64)throw new RangeError("Steps exceeds the sixty-four audio sequence slots");
  __ribberCheckCommands(tracks.length);
  let alive=true;
  const entries={};
  const check=()=>{if(!alive)throw new Error("These Steps were cleared");target.__check();};
  const owner={
    __check:check,seqs:entries,
    ...__ribberSequenceGroup(()=>Object.values(entries),check,()=>__ribberPublic(owner),()=>{alive=false;})
  };
  for(const track of tracks) {
    if(track.key in owner||track.key in __ribberPatternMethods)throw new TypeError("Step key conflicts with a supported method");
    const method={};
    const schedule={number:0,delay:0};
    const binding=__ribberRegisterSequence(method,track.destination,schedule,track.string?track.pattern:1,
      track.timings,{min:0,max:16,count:1});
    __ribberCommands.push({op:"sequence",id:track.destination.id,target:track.destination,
      values:track.values.map(value=>value===null||value===_||value===0?null:0),
      velocities:track.values.map(value=>value===null||value===_?0:value),
      durations:track.rhythm.durations,gates:track.rhythm.gates,schedule,binding,compatibility:"upstream"});
    entries[track.key]=method[0];
    Object.defineProperty(owner,track.key,{value:track.pattern,enumerable:true});
  }
  Object.freeze(entries);
  __ribberPatternGroup(tracks.map(track=>track.pattern),owner);
  return __ribberGuard(owner,"Steps");
}
for(const instrument of ["clap","clave","cowbell"])
  __ribberCatalog(__ribberPercussion[instrument].name,__ribberDrumPresets[instrument],
    {constructor:["gain","pan","attack","decay","sustainLevel","hold","release","voices","maxVoices"],
      mutable:["gain","pan","attack","decay","sustainLevel","hold","release"]});
