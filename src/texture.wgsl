fn texture_hash(point:vec3<f32>)->f32 {
    return fract(sin(dot(point,vec3<f32>(17.31,43.27,97.13)))*15731.743);
}

fn texture_noise(point:vec3<f32>)->f32 {
    let cell=floor(point);
    let blend=smoothstep(vec3<f32>(0.0),vec3<f32>(1.0),fract(point));
    var result=0.0;
    for(var x=0u;x<2u;x+=1u) {
        for(var y=0u;y<2u;y+=1u) {
            for(var z=0u;z<2u;z+=1u) {
                let corner=vec3<f32>(f32(x),f32(y),f32(z));
                let weight=mix(vec3<f32>(1.0)-blend,blend,corner);
                result+=texture_hash(cell+corner)*weight.x*weight.y*weight.z;
            }
        }
    }
    return result;
}

fn texture_cellular(point:vec3<f32>)->f32 {
    let cell=floor(point);
    var nearest=3.0;
    for(var x=-1;x<=1;x+=1) {
        for(var y=-1;y<=1;y+=1) {
            for(var z=-1;z<=1;z+=1) {
                let neighbor=cell+vec3<f32>(f32(x),f32(y),f32(z));
                let offset=vec3<f32>(texture_hash(neighbor),texture_hash(neighbor+vec3<f32>(3.0)),
                    texture_hash(neighbor+vec3<f32>(7.0)));
                nearest=min(nearest,length(neighbor+offset-point));
            }
        }
    }
    return clamp(nearest,0.0,1.0);
}

fn texture_pattern(uv:vec2<f32>,kind:u32,radius:f32)->f32 {
    let cell=floor(uv);
    let tile=fract(uv);
    if kind==1u {
        var local=tile;
        if texture_hash(vec3<f32>(cell,0.0))<0.5 {local.x=1.0-local.x;}
        let arc=min(abs(length(local)-0.5),abs(length(local-vec2<f32>(1.0))-0.5));
        return 1.0-smoothstep(0.035,0.095,arc);
    }
    if kind==2u {return 1.0-smoothstep(radius-0.04,radius+0.04,length(tile-vec2<f32>(0.5)));}
    if kind==3u {
        let checker=cos(3.14159265*uv.x)*cos(3.14159265*uv.y);
        return smoothstep(-0.15,0.15,checker);
    }
    if kind==4u {
        let zigzag=abs(tile.y-0.5)*2.0;
        return 0.5+0.5*cos(6.2831853*(uv.x+zigzag));
    }
    return 0.5+0.5*cos(6.2831853*uv.x);
}

fn texture_height(texture:Texture,point:vec3<f32>)->f32 {
    let kind=u32(texture.settings.x);
    if kind==0u {return 0.5;}
    let time=texture.time.x;
    let scaled=point*texture.settings.y+vec3<f32>(time*0.3,time*0.17,time*0.11);
    if kind==6u {return texture_cellular(scaled);}
    if kind==7u {return texture_noise(scaled);}
    let weights=abs(point)+vec3<f32>(0.0001);
    let normalized=weights/(weights.x+weights.y+weights.z);
    return dot(normalized,vec3<f32>(
        texture_pattern(scaled.yz,kind,texture.settings.z),
        texture_pattern(scaled.xz,kind,texture.settings.z),
        texture_pattern(scaled.xy,kind,texture.settings.z)));
}

fn bump_height(texture_id:u32,point:vec3<f32>)->f32 {
    var texture=scene.textures[texture_id];
    texture.settings.y=min(texture.settings.y,16.0);
    return (texture_height(texture,point)-0.5)*texture.settings.w;
}
