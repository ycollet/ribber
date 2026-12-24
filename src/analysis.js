var __ribberAnalysisSnapshot={values:Array(24).fill(0),versions:Array(24).fill(0),bands:Array(8).fill(0),fft_version:0};
var __ribberAnalysisVersion=0;
const __ribberAnalysisSources=new WeakMap();
const __ribberAnalysisOutputs=new WeakMap();
const __ribberAnalysisBands=new WeakMap();
function __ribberAnalysisWindow(value) {
  value=__ribberNumber(value,"analysis window",64,8192);
  if(!Number.isInteger(value) || (value & (value-1))!==0)
    throw new RangeError("Analysis windows must be powers of two from 64 to 8192 samples");
  return value;
}
function __ribberAnalysisNextVersion() {
  if(__ribberAnalysisVersion===Number.MAX_SAFE_INTEGER)throw new RangeError("Analysis version limit reached");
  return ++__ribberAnalysisVersion;
}
function __ribberAnalysisEnsure(state,window=state.window) {
  state.object.__check();
  window=__ribberAnalysisWindow(window);
  if(state.version===0 || window!==state.window) {
    if(state.version===0)state.version=__ribberAnalysisNextVersion();
    state.window=window;
    __ribberCommands.push({op:"analyze",source:{id:state.id,effect:state.effect,version:state.version},window});
  }
  return {id:state.id,effect:state.effect,version:state.version};
}
function __ribberAnalysisValue(state) {
  const slot=state.id+(state.effect?16:0);
  return __ribberAnalysisSnapshot.versions[slot]===state.version ? __ribberAnalysisSnapshot.values[slot] : 0;
}
function __ribberAttachAnalysis(object,id,effect) {
  const state={object,id,effect,version:0,window:1024};
  __ribberAnalysisSources.set(object,state);
  Object.defineProperty(object,"__out",{get(){
    __ribberAnalysisEnsure(state);
    return __ribberAnalysisValue(state);
  }});
  object.out=__ribberArity((multiplier=1,offset=0,window=null,continuous=false)=>{
    multiplier=__ribberNumber(multiplier,"output multiplier",-10000,10000);
    offset=__ribberNumber(offset,"output offset",-10000,10000);
    if(continuous!==null && typeof continuous!=="boolean")throw new TypeError("Continuous output requires a boolean");
    __ribberAnalysisEnsure(state,window===null?state.window:window);
    if(continuous!==true)return Math.abs(__ribberAnalysisValue(state)*multiplier)+offset;
    const output=()=>{
      state.object.__check();
      return __ribberAnalysisValue(state)*multiplier+offset;
    };
    output.valueOf=output;
    output.toString=()=>String(output());
    output.toJSON=output;
    __ribberAnalysisOutputs.set(output,{state,multiplier,offset});
    return output;
  },"audio.out",4);
  object.follow=__ribberArity((multiplier=1,offset=0,window=null)=>object.out(multiplier,offset,window,true),"audio.follow",3);
}
function __ribberAnalysisMapping(source,multiplier,offset) {
  const output=__ribberAnalysisOutputs.get(source);
  const state=output ? output.state : __ribberAnalysisSources.get(__ribberTarget(source));
  if(!state)throw new TypeError("Audio mapping requires a native instrument, effect, or .out() result");
  multiplier=__ribberNumber(multiplier===undefined ? output?output.multiplier:1 : multiplier,"mapping multiplier",-10000,10000);
  offset=__ribberNumber(offset===undefined ? output?output.offset:0 : offset,"mapping offset",-10000,10000);
  return {source:__ribberAnalysisEnsure(state),state,multiplier,offset};
}
function __ribberIsAnalysisSource(value) {
  return value!==null && (typeof value==="object" || typeof value==="function") &&
    (__ribberAnalysisOutputs.has(value) || __ribberAnalysisSources.has(__ribberTarget(value)));
}
function __ribberMappingProperty(number,object,target,name,min,max) {
  let mapping=null;
  const set=(source,multiplier,offset)=>{
    if(object.__check)object.__check();
    const next=__ribberAnalysisMapping(source,multiplier,offset);
    __ribberRetireSequences(entry=>__ribberMatchesSequence(target,entry));
    __ribberCommands.push({op:"audiomap",id:target.id,parameter:target.property,
      source:next.source,multiplier:next.multiplier,offset:next.offset});
    const axis=["camerax","cameray","cameraz"].indexOf(target.property);
    if(axis>=0)__ribberKnownCameraPosition[axis]=false;
    mapping=next;
    number.__setSnapshot(Math.max(min,Math.min(max,__ribberAnalysisValue(next.state)*next.multiplier+next.offset)));
    return __ribberPublic(object);
  };
  Object.defineProperty(number,"map",{get:()=>__ribberArity(set,name+".map",3)});
  for(const name of ["multiplier","offset"])Object.defineProperty(number,name,{
    enumerable:true,
    get:()=>mapping?mapping[name]:name==="multiplier"?1:0,
    set:value=>{
      if(!mapping)throw new TypeError("Assign an audio source before changing mapping controls");
      value=__ribberNumber(value,"mapping "+name,-10000,10000);
      set(__ribberPublic(mapping.state.object),
        name==="multiplier"?value:mapping.multiplier,name==="offset"?value:mapping.offset);
    }
  });
  return {
    set,
    clear:()=>{mapping=null;}
  };
}

var FFT=(()=>{
  let window=512,edges=null,version=0;
  const validate=bands=>{
    if(!Array.isArray(bands) || bands.length<1 || bands.length>8)
      throw new RangeError("FFT requires one to eight frequency bands");
    let previous=0;
    return bands.map(value=>{
      value=__ribberNumber(value,"FFT band edge",Number.MIN_VALUE,Clock.__sampleRate/2);
      if(value<=previous)throw new RangeError("FFT band edges must increase");
      previous=value;
      return value;
    });
  };
  const configure=(nextEdges,nextWindow)=>{
    nextEdges=validate(nextEdges);
    nextWindow=__ribberAnalysisWindow(nextWindow);
    const nextVersion=__ribberAnalysisNextVersion();
    __ribberCommands.push({op:"fft",config:{window:nextWindow,
      edges:nextEdges.concat(Array(8-nextEdges.length).fill(0)),count:nextEdges.length,version:nextVersion}});
    edges=nextEdges;
    window=nextWindow;
    version=nextVersion;
    return FFT;
  };
  const value=index=>edges && index<edges.length && version===__ribberAnalysisSnapshot.fft_version ?
    __ribberAnalysisSnapshot.bands[index] : 0;
  const fft={
    follow(index,multiplier=1,offset=0){
      if(arguments.length<1 || arguments.length>3 || !Number.isInteger(index) || !edges || index<0 || index>=edges.length)
        throw new RangeError("FFT.follow requires an active band index and optional multiplier/offset");
      multiplier=__ribberNumber(multiplier,"FFT multiplier",-10000,10000);
      offset=__ribberNumber(offset,"FFT offset",-10000,10000);
      const source=Object.freeze({});
      __ribberAnalysisBands.set(source,{index,version,multiplier,offset});
      return source;
    },
    start(bands=null){return configure(bands===null?[150,1400,Clock.__sampleRate/2]:bands,window);},
    stop(){__ribberCommands.push({op:"fftstop"});version=0;edges=null;return FFT;},
    __clear(){window=512;version=0;edges=null;}
  };
  Object.defineProperty(fft,"windowSize",{enumerable:true,get:()=>window,set:value=>{
    value=__ribberAnalysisWindow(value);
    if(edges)configure(edges,value);else window=value;
  }});
  for(const [name,index] of [["low",0],["mid",1],["high",2],...Array.from({length:8},(_,index)=>[String(index),index])])
    Object.defineProperty(fft,name,{enumerable:true,get:()=>value(index)});
  return __ribberGuard(fft,"FFT");
})();
function __ribberResetAnalysis() {
  __ribberAnalysisSnapshot={values:Array(24).fill(0),versions:Array(24).fill(0),bands:Array(8).fill(0),fft_version:0};
  FFT.__clear();
}
