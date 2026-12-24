struct VideoRect {
    bounds: vec4<f32>,
    color: vec4<f32>,
}
struct VideoNode {
    links: vec4<u32>,
    values: vec4<f32>,
}
struct VideoUniform {
    settings: vec4<f32>,
    background: vec4<f32>,
    rects: array<VideoRect,32>,
    nodes: array<VideoNode,16>,
}
fn video_noise(point:vec2<f32>)->f32 {
    let cell=floor(point);
    let blend=smoothstep(vec2<f32>(0.0),vec2<f32>(1.0),fract(point));
    let offsets=array<vec2<f32>,4>(vec2<f32>(0.0),vec2<f32>(1.0,0.0),vec2<f32>(0.0,1.0),vec2<f32>(1.0));
    var values:array<f32,4>;
    for(var i=0u;i<4u;i+=1u) {
        values[i]=texture_hash(vec3<f32>(cell+offsets[i],0.0));
    }
    return mix(mix(values[0],values[1],blend.x),mix(values[2],values[3],blend.x),blend.y);
}
fn video_graph(uv:vec2<f32>)->vec3<f32> {
    var ids:array<u32,17>;
    var coordinates:array<vec2<f32>,17>;
    var states:array<u32,17>;
    var colors:array<vec3<f32>,17>;
    var depth=0u;
    ids[0]=u32(scene.video.settings.z);
    coordinates[0]=uv;
    for(var visit=0u;visit<64u;visit+=1u) {
        let node=scene.video.nodes[ids[depth]];
        let point=coordinates[depth];
        var result=colors[depth];
        if node.links.x==0u {
            let phase=point.x*node.values.x+scene.video.settings.w*node.values.y;
            result=sin(vec3<f32>(phase)+vec3<f32>(0.0,node.values.z,node.values.z*2.0))*0.5+0.5;
        } else if node.links.x==1u {
            result=vec3<f32>(video_noise(point*node.values.x+vec2<f32>(scene.video.settings.w*node.values.y)));
        } else if node.links.x==2u && states[depth]==0u {
            let centered=point-0.5;
            let wedge=6.2831853/max(node.values.x,1.0);
            let angle=abs(fract((atan2(centered.y,centered.x)+3.1415927)/wedge)*wedge-wedge*0.5);
            states[depth]=1u;
            ids[depth+1u]=node.links.y;
            coordinates[depth+1u]=length(centered)*vec2<f32>(cos(angle),sin(angle))+0.5;
            depth+=1u;states[depth]=0u;continue;
        } else if node.links.x==3u && states[depth]<2u {
            let state=states[depth];
            states[depth]+=1u;
            ids[depth+1u]=select(node.links.z,node.links.y,state==1u);
            coordinates[depth+1u]=point+select(vec2<f32>(0.0),colors[depth].xy*node.values.x,state==1u);
            depth+=1u;states[depth]=0u;continue;
        }
        if depth==0u {return clamp(result,vec3<f32>(0.0),vec3<f32>(1.0));}
        depth-=1u;colors[depth]=result;
    }
    return vec3<f32>(0.0);
}
fn video_color(uv:vec2<f32>)->vec3<f32> {
    let point=vec2<f32>(uv.x*0.5+0.5,0.5-uv.y*0.5);
    if scene.video.settings.x>1.5 {return video_graph(point);}
    var color=scene.video.background.xyz;
    let pixel=point*vec2<f32>(800.0,600.0);
    for(var i=0u;i<32u;i+=1u) {
        if i>=u32(scene.video.settings.y) {break;}
        let rectangle=scene.video.rects[i];
        if all(pixel>=rectangle.bounds.xy) && all(pixel<rectangle.bounds.xy+rectangle.bounds.zw) {
            color=rectangle.color.xyz;
        }
    }
    return color;
}
