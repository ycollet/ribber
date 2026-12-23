var __ribberSceneSettings;
var __ribberSceneGeneration=0;
function __ribberSceneProperty(object,name,initial,min,max,property,update) {
  __ribberProperty(object,name,initial,min,max,control=>{
    if(object.__check)object.__check();
    __ribberCheckCommands(1);
    const axis=["camerax","cameray","cameraz"].indexOf(property);
    if(axis>=0)__ribberKnownCameraPosition[axis]=control.kind==="value"&&!__ribberSequences.some(entry=>entry.target.kind==="graphic"&&entry.target.id===4294967295&&entry.target.property===property);
    if(control.kind==="value")update(control.value);
    __ribberCommands.push({op:"graphicparam",id:4294967295,property,control});
  },false,{kind:"graphic",id:4294967295,property});
}
function Vec3(x=0,y=x,z=x) {
  [x,y,z].forEach(value=>__ribberNumber(value,"Vec3 coordinate",-1000,1000));
  return {__vec3:true,x,y,z};
}
function __ribberChannels(value,name,minimum=0,maximum=1) {
  const channels=Array.isArray(value)?value:value&&value.__vec3?[value.x,value.y,value.z]:null;
  if(!channels||channels.length!==3)throw new TypeError(name+" expects Vec3 or three channels");
  return channels.map(value=>__ribberNumber(value,name,minimum,maximum));
}
function Material(name="plastic",ambient,diffuse,specular,shininess=32,fresnel=Vec3(0,0,5)) {
  const colors={red:[1,.2,.15],blue:[.2,.4,1],green:[.2,.8,.3],white:[.9,.9,.9],gold:[1,.7,.2],
    yellow:[1,1,0],black:[0,0,0],grey:[.5,.5,.5],gray:[.5,.5,.5],purple:[.6,.2,.8]};
  if(!["plastic","metal","matte","glow","normal","phong",...Object.keys(colors)].includes(name))
    throw new RangeError("Unsupported material preset or lighting model");
  const material={mode:name==="normal"?1:name==="phong"?2:0,ambient:[.18,.18,.18],diffuse:[.82,.82,.82],
    specular:[.35,.35,.35],shininess:32,fresnel:[0,0,5]};
  let color;
  if(name==="phong") {
    material.ambient=__ribberChannels(ambient===undefined?Vec3(.05):ambient,"ambient");
    material.diffuse=__ribberChannels(diffuse===undefined?Vec3(.5):diffuse,"diffuse");
    material.specular=__ribberChannels(specular===undefined?Vec3(1):specular,"specular");
    material.shininess=__ribberNumber(shininess,"shininess",0,256);
    material.fresnel=__ribberChannels(fresnel,"Fresnel",0,100);
    __ribberNumber(material.fresnel[0],"Fresnel bias",0,1);
    __ribberNumber(material.fresnel[2],"Fresnel power",0,32);
    color=[1,1,1];
  } else {
    if(arguments.length>2)throw new TypeError("Only Phong materials accept lighting coefficients");
    color=ambient===undefined?colors[name]||[.3,.7,1]:__ribberChannels(ambient,"material color");
  }
  return __ribberFreeze({color:color.slice(),roughness:name==="metal"?.15:name==="matte"?.9:.4,
    emission:name==="glow"?.7:0,material});
}
function __ribberMaterial(value) {
  if(typeof value==="string")return Material(value);
  __ribberObject(value,"material");
  const result={color:__ribberChannels(value.color,"material color"),
    roughness:__ribberNumber(value.roughness,"roughness",0,1),
    emission:__ribberNumber(value.emission,"emission",0,1)};
  if(value.material!==undefined)result.material=value.material;
  return result;
}
function __ribberDefaultSceneSettings() {
  return {lights:[],background:null,fog_color:null,animate:true,blur:0,invert:0};
}
function __ribberCommitLighting() {
  __ribberCheckCommands(1);
  __ribberCommands.push({op:"scenesettings",settings:{...__ribberSceneSettings,
    lights:__ribberSceneSettings.lights.map(light=>({position:light.position.slice(),color:light.color.slice()})),
    background:__ribberSceneSettings.background&&__ribberSceneSettings.background.slice(),
    fog_color:__ribberSceneSettings.fog_color&&__ribberSceneSettings.fog_color.slice()}});
}
function __ribberResetLighting() {
  __ribberResetTextures();
  const changed=__ribberSceneSettings.lights.length||__ribberSceneSettings.background!==null||
    __ribberSceneSettings.fog_color!==null||!__ribberSceneSettings.animate||
    __ribberSceneSettings.blur||__ribberSceneSettings.invert||__ribberCamera.fog!==.025||__ribberCamera.rotation!==0;
  __ribberSceneGeneration++;
  __ribberSceneSettings=__ribberDefaultSceneSettings();
  __ribberCamera.fog=.025;__ribberCamera.rotation=0;
  Graphics.fog.__setSnapshot(.025);Graphics.camera.rotation.__setSnapshot(0);
  if(changed){__ribberCommitCamera();__ribberCommitLighting();}
}
function __ribberQuality(value) {
  if(Number.isInteger(value)&&value>=1&&value<=3)return value;
  const name=typeof value==="string"&&value.startsWith("fractal.")?value.slice(8):value;
  const index=["low","med","high"].indexOf(name);
  if(index<0)throw new RangeError("Render quality supports low, med, high, fractal.low/med/high, or integers 1 to 3");
  return index+1;
}
function __ribberInstallLighting(graphics) {
  __ribberSceneSettings=__ribberDefaultSceneSettings();
  Object.defineProperty(graphics,"animate",{get:()=>__ribberSceneSettings.animate,set:value=>{
    if(typeof value!=="boolean")throw new TypeError("Graphics.animate requires a boolean");
    __ribberSceneSettings.animate=value;__ribberCommitLighting();
  }});
  graphics.stop=()=>{
    __ribberCheckCommands(2);
    __ribberSequences.filter(entry=>entry.target.kind==="graphic").forEach(entry=>entry.__stop());
    __ribberSceneSettings.animate=false;__ribberCommitLighting();
    __ribberCommands.push({op:"graphicstop"});return Graphics;
  };
}
function Light(position=Vec3(3,4,3),color=Vec3(1)) {
  const light={position:__ribberChannels(position,"light position",-20,20),color:__ribberChannels(color,"light color")};
  if(__ribberSceneSettings.lights.length>=8)throw new RangeError("Scenes support at most eight lights");
  __ribberCheckCommands(1);
  __ribberSceneSettings.lights.push(light);__ribberCommitLighting();
  return __ribberFreeze(light);
}
function Background(color=Vec3(0)) {
  __ribberSceneSettings.background=__ribberChannels(color,"background");__ribberCommitLighting();
  return Graphics;
}
function Fog(amount=.025,color=Vec3(0)) {
  const density=__ribberNumber(amount,"fog density",0,1);
  const channels=__ribberChannels(color,"fog color");
  __ribberCheckCommands(3);
  __ribberSceneSettings.fog_color=channels;Graphics.fog=density;
  __ribberCommitLighting();return Graphics;
}
function __ribberPostprocess(name,amount) {
  const generation=__ribberSceneGeneration;
  const check=()=>{if(generation!==__ribberSceneGeneration)throw new Error("This graphics effect was cleared");};
  const effect={__check:check};
  const property=name.toLowerCase();
  __ribberSceneProperty(effect,"amount",__ribberSceneSettings[property],0,1,property,value=>{__ribberSceneSettings[property]=value;});
  effect.amount=amount;
  if(name==="Invert")Object.defineProperty(effect,"threshold",{enumerable:true,get:()=>effect.amount,set:value=>{effect.amount=value;}});
  return __ribberGuard(effect,name);
}
function Blur(amount=0){return __ribberPostprocess("Blur",amount);}
function Invert(threshold=.99){return __ribberPostprocess("Invert",threshold);}
