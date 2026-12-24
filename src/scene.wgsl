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
struct Texture {
    settings:vec4<f32>,
    time:vec4<f32>,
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
    textures:array<Texture,32>,
    bumps:array<vec4<f32>,16>,
    nodes: array<Node,64>,
    video: VideoUniform,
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

fn is_primitive(kind:u32)->bool {
    return kind<3u || kind==7u || kind==8u || kind>=14u;
}

fn fractal_distance(point:vec3<f32>,fold:f32,kind:u32)->f32 {
    var orbit=vec4<f32>(point,0.0);
    var derivative=1.0;
    var radius=max(length(orbit),0.000001);
    let constant=vec4<f32>(-0.35,0.55*cos(fold),0.25*sin(fold),0.15*cos(fold*0.5));
    for(var index=0u;index<12u;index+=1u) {
        if index>=u32(scene.eye.w) || radius>4.0 {break;}
        if kind==14u {
            derivative*=max(2.0*radius,0.000001);
            orbit=vec4<f32>(orbit.x*orbit.x-dot(orbit.yzw,orbit.yzw),2.0*orbit.x*orbit.yzw)+constant;
        } else {
            let theta=acos(clamp(orbit.z/radius,-1.0,1.0))*fold;
            let phi=atan2(orbit.y,orbit.x)*fold;
            let powered=pow(radius,fold);
            derivative=fold*pow(radius,fold-1.0)*derivative+1.0;
            orbit=vec4<f32>(powered*vec3<f32>(sin(theta)*cos(phi),sin(theta)*sin(phi),cos(theta))+point,0.0);
        }
        radius=max(length(orbit),0.000001);
    }
    return 0.5*radius*log(radius)/max(derivative,0.000001);
}

fn domain_point(node:Node,point:vec3<f32>)->vec4<f32> {
    var links:array<u32,16>;
    var count=0u;
    // Reserve zero so geometry without deformations skips coordinate mapping.
    var link=u32(node.extra.w);
    for(var index=0u;index<16u;index+=1u) {
        if link==0u {break;}
        links[count]=link-1u;count+=1u;
        link=u32(scene.nodes[link-1u].extra.w);
    }
    var mapped=point;
    var correction=1.0;
    for(var index=count;index>0u;index-=1u) {
        let domain=scene.nodes[links[index-1u]];
        mapped=(domain.inverse*vec4<f32>(mapped,1.0)).xyz;
        if u32(domain.shape.w)==9u {
            let angle=domain.shape.x*mapped.y;
            let radius=length(mapped.xz);
            mapped=vec3<f32>(cos(angle)*mapped.x-sin(angle)*mapped.z,mapped.y,sin(angle)*mapped.x+cos(angle)*mapped.z);
            correction/=1.0+abs(domain.shape.x)*radius;
        } else {
            for(var axis=0u;axis<3u;axis+=1u) {
                let spacing=domain.shape[axis];
                if spacing>0.0 {mapped[axis]-=spacing*floor(mapped[axis]/spacing+0.5);}
            }
        }
    }
    return vec4<f32>(mapped,correction);
}

fn primitive_distance(node:Node,point:vec3<f32>,index:u32)->f32 {
    let mapped=domain_point(node,point);
    let local=(node.inverse*vec4<f32>(mapped.xyz,1.0)).xyz;
    var distance=length(local)-node.shape.x;
    let kind=u32(node.shape.w);
    if kind==1u {
        let delta=abs(local)-node.shape.xyz;
        distance=length(max(delta,vec3<f32>(0.0)))+min(max(delta.x,max(delta.y,delta.z)),0.0);
    }
    if kind==2u || kind==8u {
        let ring=vec2<f32>(length(local.xz)-node.shape.x,local.y);
        distance=length(ring)-node.shape.y;
        if kind==8u {distance=pow(dot(pow(abs(ring),vec2<f32>(8.0)),vec2<f32>(1.0)),0.125)-node.shape.y;}
    }
    if kind==7u {distance=dot(local,node.shape.xyz)+node.extra.y;}
    if kind>=14u {distance=fractal_distance(local,node.shape.x,kind);}
    if node.fresnel.w>0.0 {
        distance+=scene.bumps[index/4u][index%4u]*bump_height(u32(node.fresnel.w)-1u,local);
    }
    return distance*node.extra.x*mapped.w;
}

fn rounding_radius(node:Node,point:vec3<f32>)->f32 {
    return node.extra.y*node.extra.x*domain_point(node,point).w;
}

fn combine_distance(kind:u32,a:f32,b:f32,radius:f32,stairs:f32)->f32 {
    if kind==4u {return max(a,-b);}
    if kind==5u {return max(a,b);}
    if kind==6u {
        let k=max(radius,0.0001);
        let blend=clamp(0.5+0.5*(b-a)/k,0.0,1.0);
        return mix(b,a,blend)-k*blend*(1.0-blend);
    }
    if kind==11u {return max(radius,min(a,b))-length(max(vec2<f32>(radius-a,radius-b),vec2<f32>(0.0)));}
    if kind==12u {return min(-radius,max(a,b))+length(max(vec2<f32>(radius+a,radius+b),vec2<f32>(0.0)));}
    if kind==13u && radius>0.000001 {
        let step=radius/stairs;
        let shifted=b-radius;
        let phase=shifted-a+step;
        let wrapped=phase-2.0*step*floor(phase/(2.0*step));
        return min(min(a,b),0.5*(shifted+a+abs(wrapped-step)));
    }
    return min(a,b);
}

fn graph_distance(point:vec3<f32>)->f32 {
    var stack:array<f32,MAX_STACK>;
    var count=0u;
    for(var index=0u;index<u32(scene.settings.x);index+=1u) {
        let node=scene.nodes[index];
        let kind=u32(node.shape.w);
        if kind==9u || kind==10u {continue;}
        if is_primitive(kind) {
            stack[count]=primitive_distance(node,point,index);
            count+=1u;
        } else {
            let b=stack[count-1u];
            let a=stack[count-2u];
            count-=1u;
            stack[count-1u]=combine_distance(kind,a,b,rounding_radius(node,point),node.shape.y);
        }
    }
    var distance=100.0;
    if count>0u {distance=stack[count-1u];}
    return distance;
}

fn distance_only(point:vec3<f32>)->f32 {
    return min(graph_distance(point),point.y+1.5);
}

fn surface(point:vec3<f32>)->Surface {
    var stack:array<Surface,MAX_STACK>;
    var count=0u;
    for(var index=0u;index<u32(scene.settings.x);index+=1u) {
        let node=scene.nodes[index];
        let kind=u32(node.shape.w);
        if kind==9u || kind==10u {continue;}
        if is_primitive(kind) {
            stack[count]=Surface(primitive_distance(node,point,index),node.color,node.extra.z,index);
            count+=1u;
        } else {
            let b=stack[count-1u];
            let a=stack[count-2u];
            count-=1u;
            var combined=a;
            if kind==3u || kind==11u || kind==13u {
                if b.distance<a.distance {combined=b;}
            } else if kind==5u || kind==12u {
                if b.distance>a.distance {combined=b;}
            } else if kind==6u {
                let k=max(rounding_radius(node,point),0.0001);
                let blend=clamp(0.5+0.5*(b.distance-a.distance)/k,0.0,1.0);
                combined.material=mix(b.material,a.material,blend);
                combined.emission=mix(b.emission,a.emission,blend);
                if blend<0.5 {combined.node_index=b.node_index;}
            }
            combined.distance=combine_distance(kind,a.distance,b.distance,rounding_radius(node,point),node.shape.y);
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
    if scene.video.settings.x>0.5 {return vec4<f32>(video_color(input.uv),1.0);}
    var background=mix(vec3<f32>(0.025,0.035,0.06),vec3<f32>(0.10,0.14,0.21),clamp(input.uv.y*0.5+0.5,0.0,1.0));
    if scene.background.w>0.5 {background=scene.background.xyz;}
    if scene.settings.w<0.5 {return vec4<f32>(background,1.0);}
    let origin=scene.eye.xyz;
    let ray=normalize(scene.forward.xyz+input.uv.x*scene.right.xyz+input.uv.y*scene.up.xyz);
    var travel=0.0;
    var hit=false;
    for(var step=0u;step<256u;step+=1u) {
        if step>=u32(scene.forward.w){break;}
        let distance=distance_only(origin+ray*travel);
        if abs(distance)<0.001 {hit=true;break;}
        travel+=abs(distance)*scene.up.w;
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
    var material=surface(point);
    var texture_factor=1.0;
    if material.node_index<64u {
        let node=scene.nodes[material.node_index];
        if node.specular.w>0.0 {
            let texture=scene.textures[u32(node.specular.w)-1u];
            let mapped=domain_point(node,point);
            let local=(node.inverse*vec4<f32>(mapped.xyz,1.0)).xyz;
            let pattern=texture_height(texture,local);
            texture_factor=mix(1.0,0.2+0.8*pattern,texture.settings.w);
            material.material=vec4<f32>(material.material.xyz*texture_factor,material.material.w);
        }
    }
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
    } else if mode==1u {lit=(normal*0.5+vec3<f32>(0.5))*texture_factor;}
    let fog=1.0-exp(-scene.settings.y*travel*travel);
    var fog_color=background;
    if scene.fog_color.w>0.5 {fog_color=scene.fog_color.xyz;}
    return vec4<f32>(mix(clamp(lit,vec3<f32>(0.0),vec3<f32>(1.0)),fog_color,fog),clamp(travel/30.0,0.0,0.999));
}
