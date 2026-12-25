function Soundfont(instrument,options={}) {
  if(instrument&&typeof instrument==="object") {
    if(arguments.length>1)throw new TypeError("Soundfont object options cannot use a second argument");
    options=Object.assign({},instrument);instrument=undefined;
  }
  __ribberOptions(options,"Soundfont",["file","license","source","bank","presetBank","gain","pan","attack","decay",
    "sustain","sustainLevel","hold","release","voices","maxVoices","spread","saturation","glide","cutoff","Q","q",
    "filter","filterModel","filterMode","sustainTime","useADSR","shape","filterMult","loudness","octave"]);
  if(options.voices!==undefined&&options.maxVoices!==undefined)throw new TypeError("Use voices or maxVoices, not both");
  const voices=options.voices===undefined?options.maxVoices===undefined?8:options.maxVoices:options.voices;
  if(!Number.isInteger(voices)||voices<1||voices>8)throw new RangeError("Soundfont supports one to eight voices; larger requests are not clipped");
  const bankOptions={};
  const synthOptions=Object.assign({},options);
  for(const name of ["file","license","source","bank","presetBank"]) {
    if(options[name]!==undefined)bankOptions[name]=options[name];
    delete synthOptions[name];
  }
  const prepare=(name,bank)=>{
    if(bank!==undefined)__ribberNumber(bank,"Soundfont bank",0,4);
    return __ribberFreeze(JSON.parse(__ribberSoundfont(JSON.stringify(name),JSON.stringify(Object.assign({},bankOptions,bank===undefined?{}:{bank})),false)));
  };
  const spec=instrument!==undefined&&instrument!==""?prepare(instrument):null;
  if(instrument===undefined||instrument==="")Soundfont.list();
  const synth=__ribberSynth(synthOptions,undefined,false,"Soundfont",{},
    {instrument:"synth",voices:8,attack:.001,decay:1,sustainLevel:0,release:.02,shape:"exponential"});
  const raw=__ribberTarget(synth);
  __ribberCommands.push({op:"soundfont",id:synth.__id,spec});
  let selected=spec;
  Object.defineProperty(raw,"soundfont",{enumerable:true,get:()=>selected});
  raw.load=__ribberArity((name=0,bank)=>{
    synth.__check();
    const spec=prepare(name,bank);
    __ribberCheckCommands(1);
    __ribberCommands.push({op:"soundfont",id:synth.__id,spec});
    selected=spec;
    return synth;
  },"Soundfont.load",2);
  return synth;
}
Object.defineProperty(Soundfont,"list",{value:__ribberArity((options={})=>{
  __ribberOptions(options,"Soundfont.list",["file","license","source","bank","presetBank"]);
  const names=JSON.parse(__ribberSoundfont("null",JSON.stringify(options),true));
  console.log(names);
  return names;
},"Soundfont.list",1)});
for(let voices=1;voices<=8;voices++)
  Soundfont[voices]=__ribberArity((instrument,...args)=>{
    if(instrument&&typeof instrument==="object") {
      if(args.length)throw new TypeError("Soundfont object options cannot use a second argument");
      return Soundfont(__ribberSampleVoices(instrument,voices,"Soundfont"));
    }
    return Soundfont(instrument,__ribberSampleVoices(args.length?args[0]:{},voices,"Soundfont"));
  },"Soundfont["+voices+"]",2);
