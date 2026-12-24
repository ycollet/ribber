var __ribberInspectionRequest=0;
function __ribberAttachInspection(object,id,effect,name) {
  object.inspect=__ribberArity(()=>{
    object.__check();
    if(__ribberCommands.filter(command=>command.op==="inspect").length>=8)
      throw new RangeError("At most eight inspections per evaluation");
    if(__ribberInspectionRequest===Number.MAX_SAFE_INTEGER)throw new RangeError("Inspection request limit reached");
    const properties=[],methods=[];
    for(const name of Object.keys(object)) {
      if(name.startsWith("__"))continue;
      const value=object[name];
      const target=value && value.__modulationTarget;
      if(target && target.target.kind==="param") {
        if(properties.length===32)throw new RangeError("Inspection supports at most 32 properties");
        properties.push({name,parameter:target.target.parameter,assigned:Number(value)});
      } else if(methods.length<24 && (typeof value==="function" || ["voices","fx"].includes(name)))methods.push(name);
    }
    __ribberCommands.push({op:"inspect",inspection:{request:++__ribberInspectionRequest,id,effect,compatibility:object.__compatibility,name,properties,methods}});
    return __ribberPublic(object);
  },name+".inspect",0);
}
var Console=(()=>{
  let detail=2;
  const object={
    clear(){__ribberCommands.push({op:"consoleclear"});},
  };
  Object.defineProperty(object,"detail",{enumerable:true,get:()=>detail,set:value=>{
    value=__ribberNumber(value,"Console.detail",1,64);
    if(!Number.isInteger(value))throw new RangeError("Console.detail must be an integer");
    __ribberCommands.push({op:"consoledetail",detail:value});
    detail=value;
  }});
  return __ribberGuard(object,"Console");
})();
console.clear=__ribberArity(()=>Console.clear(),"console.clear",0);
