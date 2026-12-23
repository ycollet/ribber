@group(0) @binding(0) var preview:texture_2d<f32>;
@group(0) @binding(1) var preview_sampler:sampler;
@group(0) @binding(2) var<uniform> effects:vec4<f32>;

struct VertexOutput {
    @builtin(position) position:vec4<f32>,
    @location(0) uv:vec2<f32>,
}
@vertex
fn vertex(@builtin(vertex_index) index:u32)->VertexOutput {
    let vertices=array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0),vec2<f32>(3.0,-1.0),vec2<f32>(-1.0,3.0));
    let position=vertices[index];
    var output:VertexOutput;
    output.position=vec4<f32>(position,0.0,1.0);
    output.uv=vec2<f32>(position.x*0.5+0.5,0.5-position.y*0.5);
    return output;
}
@fragment
fn fragment(input:VertexOutput)->@location(0) vec4<f32> {
    var color=textureSample(preview,preview_sampler,input.uv);
    let depth=color.w;
    if effects.x>0.0 {
        let step=vec2<f32>(4.0*effects.x)/vec2<f32>(textureDimensions(preview));
        var sum=color*4.0;
        sum+=textureSample(preview,preview_sampler,input.uv+vec2<f32>(step.x,0.0))*2.0;
        sum+=textureSample(preview,preview_sampler,input.uv-vec2<f32>(step.x,0.0))*2.0;
        sum+=textureSample(preview,preview_sampler,input.uv+vec2<f32>(0.0,step.y))*2.0;
        sum+=textureSample(preview,preview_sampler,input.uv-vec2<f32>(0.0,step.y))*2.0;
        sum+=textureSample(preview,preview_sampler,input.uv+step);
        sum+=textureSample(preview,preview_sampler,input.uv-step);
        sum+=textureSample(preview,preview_sampler,input.uv+vec2<f32>(step.x,-step.y));
        sum+=textureSample(preview,preview_sampler,input.uv+vec2<f32>(-step.x,step.y));
        color=sum/16.0;
    }
    if effects.y>=1.0 || depth<effects.y {color=vec4<f32>(vec3<f32>(1.0)-color.xyz,1.0);}
    return vec4<f32>(color.xyz,1.0);
}
