@group(0) @binding(0) var preview:texture_2d<f32>;
@group(0) @binding(1) var preview_sampler:sampler;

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
    return textureSample(preview,preview_sampler,input.uv);
}
