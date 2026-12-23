struct Node {
    inverse: mat4x4<f32>,
    shape: vec4<f32>,
    color: vec4<f32>,
    extra: vec4<f32>,
    ambient: vec4<f32>,
    diffuse: vec4<f32>,
    specular: vec4<f32>,
    fresnel: vec4<f32>,
}
struct Light {
    position: vec4<f32>,
    color: vec4<f32>,
}
struct Scene {
    eye: vec4<f32>,
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    settings: vec4<f32>,
    background: vec4<f32>,
    fog_color: vec4<f32>,
    lighting: vec4<f32>,
    lights: array<Light,8>,
    nodes: array<Node,64>,
}
@group(0) @binding(0) var<uniform> scene: Scene;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex
fn vertex(@builtin(vertex_index) index:u32)->VertexOutput {
    let vertices=array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0),vec2<f32>(3.0,-1.0),vec2<f32>(-1.0,3.0));
    var output:VertexOutput;
    output.position=vec4<f32>(vertices[index],0.0,1.0);
    output.uv=vertices[index];
    return output;
}

struct Surface {
    distance:f32,
    material:vec4<f32>,
    emission:f32,
    node_index:u32,
}
// Native graph validation limits depth to 16, so postfix evaluation needs 17 slots.
const MAX_STACK: u32 = 17u;

fn primitive_distance(node:Node,point:vec3<f32>)->f32 {
    let local=(node.inverse*vec4<f32>(point,1.0)).xyz;
    var distance=length(local)-node.shape.x;
    let kind=u32(node.shape.w);
    if kind==1u {
        let delta=abs(local)-node.shape.xyz;
        distance=length(max(delta,vec3<f32>(0.0)))+min(max(delta.x,max(delta.y,delta.z)),0.0);
    }
    if kind==2u {
        distance=length(vec2<f32>(length(local.xz)-node.shape.x,local.y))-node.shape.y;
    }
    return distance*node.extra.x;
}

fn distance_only(point:vec3<f32>)->f32 {
    var stack:array<f32,MAX_STACK>;
    var count=0u;
    for(var index=0u;index<u32(scene.settings.x);index+=1u) {
        let node=scene.nodes[index];
        let kind=u32(node.shape.w);
        if kind<3u {
            stack[count]=primitive_distance(node,point);
            count+=1u;
        } else {
            let b=stack[count-1u];
            let a=stack[count-2u];
            count-=1u;
            var combined=min(a,b);
            if kind==4u {combined=max(a,-b);}
            else if kind==5u {combined=max(a,b);}
            else if kind==6u {
                let k=max(node.extra.y*node.extra.x,0.0001);
                let blend=clamp(0.5+0.5*(b-a)/k,0.0,1.0);
                combined=mix(b,a,blend)-k*blend*(1.0-blend);
            }
            stack[count-1u]=combined;
        }
    }
    var distance=100.0;
    if count>0u {distance=stack[count-1u];}
    return min(distance,point.y+1.5);
}

fn surface(point:vec3<f32>)->Surface {
    var stack:array<Surface,MAX_STACK>;
    var count=0u;
    for(var index=0u;index<u32(scene.settings.x);index+=1u) {
        let node=scene.nodes[index];
        let kind=u32(node.shape.w);
        if kind<3u {
            stack[count]=Surface(primitive_distance(node,point),node.color,node.extra.z,index);
            count+=1u;
        } else {
            let b=stack[count-1u];
            let a=stack[count-2u];
            count-=1u;
            var combined=a;
            if kind==3u {
                if b.distance<a.distance {combined=b;}
            } else if kind==4u {
                combined.distance=max(a.distance,-b.distance);
            } else if kind==5u {
                if b.distance>a.distance {combined=b;}
            } else {
                let k=max(node.extra.y*node.extra.x,0.0001);
                let blend=clamp(0.5+0.5*(b.distance-a.distance)/k,0.0,1.0);
                combined.distance=mix(b.distance,a.distance,blend)-k*blend*(1.0-blend);
                combined.material=mix(b.material,a.material,blend);
                combined.emission=mix(b.emission,a.emission,blend);
                if blend<0.5 {combined.node_index=b.node_index;}
            }
            stack[count-1u]=combined;
        }
    }
    var result=Surface(100.0,vec4<f32>(0.16,0.2,0.26,0.85),0.0,64u);
    if count>0u {result=stack[count-1u];}
    if point.y+1.5<result.distance {
        result=Surface(point.y+1.5,vec4<f32>(0.16,0.2,0.26,0.85),0.0,64u);
    }
    return result;
}

@fragment
fn fragment(input:VertexOutput)->@location(0) vec4<f32> {
    var background=mix(vec3<f32>(0.025,0.035,0.06),vec3<f32>(0.10,0.14,0.21),clamp(input.uv.y*0.5+0.5,0.0,1.0));
    if scene.background.w>0.5 {background=scene.background.xyz;}
    if scene.settings.w<0.5 {return vec4<f32>(background,1.0);}
    let origin=scene.eye.xyz;
    let ray=normalize(scene.forward.xyz+input.uv.x*scene.right.xyz+input.uv.y*scene.up.xyz);
    var travel=0.0;
    var hit=false;
    for(var step=0u;step<192u;step+=1u) {
        if step>=u32(scene.forward.w){break;}
        let distance=distance_only(origin+ray*travel);
        if distance<0.001 {hit=true;break;}
        travel+=distance;
        if travel>30.0 {break;}
    }
    if !hit {return vec4<f32>(background,1.0);}
    let point=origin+ray*travel;
    let epsilon=0.002;
    let gradient=vec3<f32>(
        distance_only(point+vec3<f32>(epsilon,0.0,0.0))-distance_only(point-vec3<f32>(epsilon,0.0,0.0)),
        distance_only(point+vec3<f32>(0.0,epsilon,0.0))-distance_only(point-vec3<f32>(0.0,epsilon,0.0)),
        distance_only(point+vec3<f32>(0.0,0.0,epsilon))-distance_only(point-vec3<f32>(0.0,0.0,epsilon))
    );
    let normal=gradient/max(length(gradient),0.00001);
    let material=surface(point);
    var ambient=vec3<f32>(0.18);
    var diffuse_coefficient=vec3<f32>(0.82);
    var specular_coefficient=vec3<f32>(0.35);
    var exponent=mix(128.0,4.0,material.material.w);
    var fresnel=vec3<f32>(0.0,0.0,5.0);
    var mode=0u;
    if material.node_index<64u {
        let node=scene.nodes[material.node_index];
        mode=u32(node.ambient.w);
        if mode==2u {
            ambient=node.ambient.xyz;
            diffuse_coefficient=node.diffuse.xyz;
            specular_coefficient=node.specular.xyz;
            exponent=node.diffuse.w;
            fresnel=node.fresnel.xyz;
        }
    }
    var lit=material.material.xyz*(ambient+vec3<f32>(material.emission));
    let light_count=max(1u,u32(scene.lighting.x));
    for(var index=0u;index<8u;index+=1u) {
        if index>=light_count {break;}
        var position=vec3<f32>(3.0*cos(scene.settings.z*0.3),4.0,3.0);
        var color=vec3<f32>(1.0);
        if scene.lighting.x>0.5 {position=scene.lights[index].position.xyz;color=scene.lights[index].color.xyz;}
        let delta=position-point;
        let light=delta/max(length(delta),0.00001);
        let halfway_delta=light-ray;
        let halfway=halfway_delta/max(length(halfway_delta),0.00001);
        let diffuse=max(dot(normal,light),0.0);
        let specular=pow(max(dot(normal,halfway),0.00001),exponent);
        lit+=color*(material.material.xyz*diffuse_coefficient*diffuse+specular_coefficient*specular);
    }
    if mode==2u {
        let rim=fresnel.x+fresnel.y*pow(max(1.0-max(dot(normal,-ray),0.0),0.00001),fresnel.z);
        lit+=specular_coefficient*rim;
    } else if mode==1u {lit=normal*0.5+vec3<f32>(0.5);}
    let fog=1.0-exp(-scene.settings.y*travel*travel);
    var fog_color=background;
    if scene.fog_color.w>0.5 {fog_color=scene.fog_color.xyz;}
    return vec4<f32>(mix(clamp(lit,vec3<f32>(0.0),vec3<f32>(1.0)),fog_color,fog),clamp(travel/30.0,0.0,0.999));
}
