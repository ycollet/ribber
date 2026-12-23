var __ribberTextures=[];
function __ribberResetTextures(){__ribberTextures=[];}
function Texture(name="truchet",options={}) {
  const names=["truchet","dots","checkers","zigzag","stripes","cellular","noise"];
  const kind=names.indexOf(name)+1;
  if(kind===0)throw new RangeError("Unsupported texture preset");
  __ribberOptions(options,"Texture",kind===2?["scale","radius","strength","time"]:["scale","strength","time"]);
  const values={kind,scale:options.scale===undefined?5:options.scale,radius:options.radius===undefined?.25:options.radius,
    strength:options.strength===undefined?1:options.strength,time:options.time===undefined?0:options.time};
  const bounds={scale:[.1,128],radius:[.01,1],strength:[0,1],time:[-1000,1000]};
  if(kind!==2)delete bounds.radius;
  for(const name of Object.keys(bounds))__ribberNumber(values[name],"texture "+name,...bounds[name]);
  if(__ribberTextures.length>=32)throw new RangeError("Scenes support at most 32 textures; clear graphics to reclaim them");
  __ribberCheckCommands(1);
  const slot=__ribberTextures.length,id=2147483648+slot,texture={__texture:true,__id:id,name};
  const check=()=>{if(__ribberTextures[slot]!==texture)throw new Error("This texture was cleared");};
  texture.__check=check;
  for(const name of Object.keys(bounds)) {
    __ribberProperty(texture,name,values[name],...bounds[name],control=>{
      check();__ribberCommands.push({op:"graphicparam",id,property:"texture"+name,control});
    },false,{kind:"graphic",id,property:"texture"+name});
  }
  __ribberTextures.push(texture);
  __ribberCommands.push({op:"texturecreate",id,texture:{...values}});
  return __ribberGuard(texture,"Texture");
}
function __ribberTexture(value,options) {
  if(typeof value==="string")return Texture(value,options);
  if(options!==undefined)throw new TypeError("Texture handles do not accept additional options");
  if(!value||!value.__texture)throw new TypeError("Expected a texture preset or Texture handle");
  value.__check();return value;
}
function __ribberStopShapeSequences(shape) {
  const ids=new Set();
  const visit=geometry=>{
    if(ids.has(geometry.__node.id))return;
    ids.add(geometry.__node.id);
    for(const texture of [geometry.__textureRef,geometry.__bumpRef])if(texture)ids.add(texture.__id);
    geometry.__children.forEach(visit);
  };
  visit(shape);
  for(const id of ids)if(__ribberSequences.some(entry=>entry.target.kind==="graphic"&&entry.target.id===id))
    __ribberStopSequences({kind:"shape",id});
}
function __ribberInstallTextures(shape) {
  const current=()=>{
    const texture=shape.__textureRef;
    if(!texture)throw new Error("Geometry has no texture");
    texture.__check();return texture;
  };
  const apply=(geometry,property,texture,amount)=>{
    geometry.__node[property]=texture.__id;
    if(property==="texture")geometry.__textureRef=texture;
    if(property==="bump")geometry.__bumpRef=texture;
    if(amount!==undefined)geometry.__node.bump_amount=amount;
    geometry.__children.forEach(child=>apply(child,property,texture,amount));
  };
  const texture=function(value,options) {
    if(arguments.length===0)return current();
    apply(shape,"texture",__ribberTexture(value,options));
    __ribberCommitScene();return __ribberPublic(shape);
  };
  for(const name of ["scale","radius","strength","time"])Object.defineProperty(texture,name,{
    enumerable:true,get:()=>current()[name],set:value=>{current()[name]=value;},
  });
  shape.texture=texture;
  shape.bump=(value,amount=.025)=>{
    __ribberNumber(amount,"bump amount",-.05,.05);
    const texture=__ribberTexture(value);
    apply(shape,"bump",texture,amount);__ribberCommitScene();return __ribberPublic(shape);
  };
}
