use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

pub fn read_script(path: &Path) -> Result<String, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("Cannot open {}: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() > 64 * 1024 {
        return Err("Scripts must be regular UTF-8 files of at most 64 KiB".into());
    }
    let file =
        File::open(path).map_err(|error| format!("Cannot open {}: {error}", path.display()))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() > 64 * 1024 {
        return Err("Scripts must be regular UTF-8 files of at most 64 KiB".into());
    }
    let mut source = String::new();
    file.take(64 * 1024 + 1)
        .read_to_string(&mut source)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    if source.len() > 64 * 1024 {
        return Err("Scripts must be at most 64 KiB".into());
    }
    Ok(source)
}

pub fn save_script(path: &Path, source: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("Cannot prepare {}: {error}", path.display()))?;
    match std::fs::metadata(path) {
        Ok(metadata) => temporary
            .as_file()
            .set_permissions(metadata.permissions())
            .map_err(|error| format!("Cannot preserve file permissions: {error}"))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("Cannot inspect {}: {error}", path.display())),
    }
    temporary
        .write_all(source.as_bytes())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| format!("Cannot save {}: {error}", path.display()))?;
    temporary
        .persist(path)
        .map_err(|error| format!("Cannot replace {}: {error}", path.display()))?;
    Ok(())
}

pub fn execution(
    source: &str,
    start: usize,
    end: usize,
    scope: crate::controls::Scope,
) -> (String, usize) {
    let start = byte_cursor(source, start);
    let end = byte_cursor(source, end).max(start);
    if start != end {
        return (
            source[start..end].to_owned(),
            1 + source[..start].bytes().filter(|&ch| ch == b'\n').count(),
        );
    }
    let mut first = source[..start].rfind('\n').map_or(0, |index| index + 1);
    let mut last = source[end..]
        .find('\n')
        .map_or(source.len(), |index| end + index);
    let empty = |a: usize, b: usize| a == b || &source[a..b] == "\r";
    if scope == crate::controls::Scope::Block && !empty(first, last) {
        while first > 0 {
            let end = first - 1;
            let begin = source[..end].rfind('\n').map_or(0, |index| index + 1);
            if empty(begin, end) {
                break;
            }
            first = begin;
        }
        while last < source.len() {
            let begin = last + 1;
            let end = source[begin..]
                .find('\n')
                .map_or(source.len(), |index| begin + index);
            if empty(begin, end) {
                break;
            }
            last = end;
        }
    }
    (
        source[first..last].to_owned(),
        1 + source[..first].bytes().filter(|&ch| ch == b'\n').count(),
    )
}

pub const COMPLETIONS: &[&str] = &[
    "Synth({waveform:\"sine\"})",
    "Synth[4](\"bassPad\")",
    "Monosynth(\"bassPad\")",
    "FM[3](\"perc\").spread(0.975)",
    "PolySynth({maxVoices:4})",
    "PolyFM(\"gong\")",
    "PolyMono(\"lead\")",
    "Sine({frequency:220})",
    "Pluck({decay:0.1})",
    "Conga[4]()",
    "PolyConga()",
    "Synth.list()",
    "FM.list()",
    "FM.presets.perc",
    "Reverb.space",
    "Freeverb(\"space\")",
    "Distortion(\"earshred\")",
    "Kick()",
    "Snare()",
    "Hat()",
    "Drums()",
    "EDrums()",
    "Clap()",
    "Clave()",
    "Cowbell()",
    "Hex(\"8080\")",
    "Steps({kd:\"xX..\",ch:\"..xX\"},drums)",
    "Bus2({gain:0.5,pan:0})",
    "Bus2(\"spaceverb\")",
    "Sampler(\"sample.wav\")",
    "Sampler[5](\"samples\")",
    "Sampler({files:[\"kick.wav\",\"snare.wav\"]})",
    "Sampler.list(\"samples\")",
    "Freesound({query:\"kick\",count:2,max:1})",
    "Soundfont(\"Acoustic Grand Piano\",{bank:0})",
    "Soundfont.list()",
    "Delay({time:0.25,feedback:0.4})",
    "Reverb(\"space\")",
    "Filter({cutoff:1200})",
    "Distortion({drive:2})",
    "BitCrusher({sampleRate:0.5,bitDepth:0.5})",
    "Sphere(1).render()",
    "Box(1).render()",
    "Torus(0.8,0.2).render()",
    "Plane().render()",
    "Torus82(0.5,0.1).render()",
    "Twist(Box(),1).render()",
    "Repeat(Sphere(0.1),Vec3(0.5)).render()",
    "RoundUnion(a,b,0.2).render()",
    "RoundIntersection(a,b,0.2).render()",
    "StairsUnion2(a,b,0.5,15).render()",
    "Julia().render(\"fractal.low\")",
    "Mandelbulb().render(\"fractal.med\")",
    "Texture(\"noise\",{scale:4,strength:0.5})",
    "FFT.start()",
    "FFT.start([100,500,2000,22050])",
    "FFT.windowSize = 1024",
    "sphere.radius.map(kick,4,1)",
    "kick.out(4,1,1024)",
    "kick.follow(4,1)",
    "synth.inspect()",
    "Console.clear()",
    "Console.detail = 5",
    "texture(\"truchet\")",
    "texture.scale.seq([5,10,20,50],1/2)",
    "texture.radius.seq([0.1,0.3],1/4)",
    "texture.time = gen(cycle(0.025)*4)",
    "bump(Texture(\"noise\"),0.025)",
    "Union(a,b).render()",
    "Difference(a,b).render()",
    "Intersection(a,b).render()",
    "SmoothUnion(a,b,0.2).render()",
    "Material(\"metal\")",
    "Sphere().material(\"normal\").render()",
    "Sphere().material(\"yellow\").render()",
    "Vec3(0.5)",
    "Light(Vec3(2,2,3),Vec3(1))",
    "Material(\"phong\",Vec3(0.05),Vec3(0.5),Vec3(1),8,Vec3(0,4,5))",
    "Background(Vec3(0,0,0.5))",
    "Fog(0.125,Vec3(0,0,0.5))",
    "Blur(0.5)",
    "Invert(0.99)",
    "blur.amount.seq([0,0.5],1/4)",
    "inverse.threshold = gen(0.5+cycle(0.1)*0.25)",
    "camera.rotation.seq([0,Math.PI/4],1/2)",
    "camera.pos.z.seq([5,7],1/4)",
    "camera.fov.seq([40,70],1/2)",
    "Graphics.fog.seq([0.025,0.2],1/4)",
    "Graphics.animate = false",
    "Graphics.stop()",
    "Graphics.clear()",
    "camera.rotation = Math.PI / 4",
    "Pattern([0,2,4]).rotate(1)",
    "Pattern([0,2,4]).shuffle()",
    "synth.note[0].values",
    "synth.note[0].timings",
    "notes.transpose.seq(1,1)",
    "notes.rotate.seq([1,-1],1)",
    "notes.set.seq([[0,7],[0,5]],1)",
    "notes.range(0,3)",
    "notes.invert()",
    "notes.store(1)",
    "notes.switch(1)",
    "notes.reset()",
    "[0,0,2,7].rnd()",
    "rndf(0,1)",
    "rndi(0,7,4,false)",
    "Rndf(0.1,0.5)",
    "Rndi(0,10,4)",
    "Euclid(3,8)",
    "_",
    "sine(1,7,0)",
    "lfo(1,0.1,0.2)",
    "lfo('sine',4,40,0).connect(synth.frequency)",
    "lfo('noise',2,0.25,0.5)",
    "gen(0.5+cycle(0.1)*0.45)",
    "Make({name:'Tone',type:'Ugen',properties:{frequency:220,gain:0.15},constructor:function(){const g=Gibberish.genish;return g.mul(g.cycle(g.in('frequency')),g.in('gain'));}})",
    "gen(beats(4))",
    "beats(4)",
    "btof(4)",
    "phasor(0.5)",
    "gen(7+accum(0.00001)*7)",
    "gen(sah(noise()*10,noise(),0.99))",
    "btos(2)",
    "ms(500)",
    "samples(24000)",
    "time(1/4)",
    "Theory.degree.seq(['i','-iv','-V'],[8,4,4])",
    "Clock.bpm",
    "Clock.quantize",
    "Clock.pause()",
    "Clock.resume()",
    "Clock.btos(2)",
    "Clock.stob(24000)",
    "Clock.mstos(500)",
    "Clock.btoms(2)",
    "Clock.sampleRate",
    "Gibber.compatibility",
    "Gibber.seed = 42",
    "Theory.root",
    "Theory.mode",
    "Theory.tuning",
    "Theory.mode = null",
    "Theory.mode = \"lydian\"",
    "Theory.mode = \"phrygian\"",
    "Theory.mode = \"mixolydian\"",
    "Theory.mode = \"locrian\"",
    "Theory.tuning = \"ji_12\"",
    "Theory.tuning = \"pyth_12\"",
    "Theory.tuning = \"bach2\"",
    "Theory.tuning = \"slendro\"",
    "Theory.degree = \"IV7\"",
    "Gibber.clear()",
    "console.log()",
    "onframe",
];
const MEMBERS: &[&str] = &[
    "mix",
    "time",
    "strength",
    "scale",
    "radius",
    "tuning",
    "degree",
    "texture",
    "scale.seq([2,10],1/4)",
    "radius.map(kick,4,1)",
    "frequency.seq([220,440],1/4)",
    "out()",
    "follow()",
    "error()",
    "inspect()",
    "detail",
    "list()",
    "presets",
    "pos",
    "camera",
    "x",
    "y",
    "z",
    "fov",
    "rotation",
    "play(\"kd\")",
    "kd",
    "sd",
    "ch",
    "oh",
    "cp",
    "cb",
    "seqs",
    "spread(0.975)",
    "maxVoices",
    "voices",
    "voices[0].pan",
    "voices[0].decay",
    "voices[0].cutoff",
    "voices[0].Q",
    "octave",
    "waveform",
    "pulsewidth",
    "antialias",
    "detune2",
    "detune3",
    "cmRatio",
    "index",
    "feedback",
    "blend",
    "useADSR",
    "shape",
    "sustainTime",
    "sustainLevel",
    "sustain",
    "loudness",
    "filterMult",
    "hold",
    "filterModel",
    "filterMode",
    "note(0)",
    "note(-1)",
    "rate",
    "rate.seq([-1,1,2],1/4)",
    "start",
    "end",
    "loops",
    "files",
    "length",
    "pick(0)",
    "pick.seq([0,1])",
    "pickplay(0)",
    "pickplay.seq([0,1],1/4)",
    "notef(220)",
    "notef.seq([100,200,300,400],1/4)",
    "notec(0.5)",
    "notec.seq([0,0.25,0.5,0.75],1/8)",
    "note.seq([0,2,4],1/4)",
    "note.seq(gen(cycle(1)*7),1/4)",
    "chord.seq(()=>[0,2,4],1)",
    "note.tidal(\"0 [2 4] ~ 7\")",
    "trigger.tidal(\".5 .25\")",
    "pan.tidal(\"0 .5 .99\")",
    "cutoff.tidal(\".25 .75\")",
    "texture.scale.tidal(\"1 2 [4 10]*2 50\")",
    "trigger.seq(1,1/4)",
    "stop()",
    "dispose()",
    "note[0].stop()",
    "note[0].start()",
    "note[0].clear()",
    "connect(bus,0.5)",
    "disconnect()",
    "fx.add(Delay(),Reverb())",
    "gain",
    "gain.seq([0.1,0.2],1/4)",
    "gain.fade(0,0.2,4)",
    "loudness.fade(0,1,4)",
    "sampleRate.seq([0.25,0.5],1/2)",
    "bitDepth.seq([0.25,0.5],1/2)",
    "roomSize",
    "damping",
    "dry",
    "wet1",
    "wet2",
    "wetdry",
    "drive",
    "pregain",
    "postgain",
    "loudnessV.seq(gen(0.5+cycle(1)*0.25))",
    "cutoffV.seq(gen(0.5+cycle(1)*0.45))",
    "QV.seq([0.2,0.8])",
    "pick.seq([0,1],null)",
    "decay",
    "attack",
    "release",
    "pan",
    "frequency",
    "chord([0,2,4])",
    "translate(0,0,0)",
    "rotate(30,0,1,0)",
    "scale(1)",
    "render()",
    "render(3,false)",
    "render(\"fractal.low\")",
    "amount.seq([0,2],1/4)",
    "distance.x",
    "distance.y",
    "distance.z",
    "fold.seq([2,3,5],1/2)",
    "c.seq([0.1,0.2],1/4)",
    "material(Material(\"metal\"))",
    "material(\"normal\")",
    "threshold",
    "color(0.3,0.7,1)",
    "radius.seq([0.5,1],1/4)",
    "size.seq([0.5,1],1/4)",
    "bpm",
    "quantize",
    "pause()",
    "resume()",
    "btos(2)",
    "stob(24000)",
    "mstos(500)",
    "btoms(2)",
    "toSamples(1/4)",
    "sampleRate",
    "root",
    "mode",
    "clear()",
    "log()",
];

pub fn suggestions(source: &str, cursor: usize) -> Vec<&'static str> {
    let before: String = source.chars().take(cursor).collect();
    let prefix = before
        .rsplit(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '[' | ']')))
        .next()
        .unwrap_or("");
    let Some((receiver, member)) = prefix.rsplit_once('.') else {
        return COMPLETIONS
            .iter()
            .copied()
            .filter(|candidate| candidate.starts_with(prefix))
            .take(12)
            .collect();
    };
    let root = receiver.split('.').next().unwrap_or(receiver);
    let kind = receiver_kind(&before, root);
    let property = receiver.rsplit_once('.').map(|(_, property)| property);
    if property.is_some_and(|name| name.starts_with("voices[") && name.ends_with(']')) {
        return MEMBERS
            .iter()
            .copied()
            .filter(|candidate| {
                let name = candidate.split(['.', '(']).next().unwrap_or(candidate);
                matches!(
                    name,
                    "gain"
                        | "pan"
                        | "frequency"
                        | "decay"
                        | "attack"
                        | "release"
                        | "glide"
                        | "cutoff"
                        | "Q"
                        | "saturation"
                        | "sustainLevel"
                        | "sustainTime"
                        | "hold"
                        | "loudness"
                        | "filterMult"
                )
            })
            .filter(|candidate| candidate.starts_with(member))
            .take(12)
            .collect();
    }
    if property.is_some_and(|name| {
        name.contains('[') && name.ends_with(']') && !name.starts_with("voices[")
    }) {
        return ["stop()", "start()", "clear()", "values", "timings"]
            .into_iter()
            .filter(|candidate| candidate.starts_with(member))
            .collect();
    }
    if kind == "Clock" && property.is_some() {
        return Vec::new();
    }
    let nested = property.filter(|property| {
        MEMBERS.iter().any(|candidate| {
            candidate
                .strip_prefix(property)
                .is_some_and(|suffix| suffix.starts_with('.'))
        })
    });
    if nested.is_none()
        && kind != "Clock"
        && property.is_some_and(|name| {
            matches!(
                name,
                "gain"
                    | "pan"
                    | "frequency"
                    | "decay"
                    | "attack"
                    | "release"
                    | "glide"
                    | "cutoff"
                    | "Q"
                    | "saturation"
                    | "loudness"
                    | "loudnessV"
                    | "cutoffV"
                    | "QV"
                    | "gainV"
                    | "pulsewidth"
                    | "detune2"
                    | "detune3"
                    | "cmRatio"
                    | "index"
                    | "feedback"
                    | "blend"
                    | "sustainTime"
                    | "sustainLevel"
                    | "hold"
                    | "filterMult"
                    | "rate"
                    | "start"
                    | "end"
                    | "loops"
                    | "mix"
                    | "time"
                    | "sampleRate"
                    | "bitDepth"
                    | "drive"
                    | "pregain"
                    | "postgain"
                    | "roomSize"
                    | "damping"
                    | "dry"
                    | "wet1"
                    | "wet2"
                    | "radius"
                    | "size"
                    | "amount"
                    | "fold"
                    | "c"
                    | "threshold"
                    | "strength"
                    | "fov"
                    | "x"
                    | "y"
                    | "z"
            )
        })
    {
        return ["seq", "fade", "tidal"]
            .into_iter()
            .filter(|candidate| candidate.starts_with(member))
            .collect();
    }
    MEMBERS
        .iter()
        .copied()
        .filter_map(|candidate| {
            if let Some(property) = nested {
                return candidate.strip_prefix(property)?.strip_prefix('.');
            }
            let name = candidate.split(['.', '(']).next().unwrap_or(candidate);
            let allowed = match property {
                Some("pos" | "distance") => matches!(name, "x" | "y" | "z"),
                Some("camera") => matches!(name, "pos" | "rotation" | "fov"),
                Some("texture") => {
                    matches!(name, "scale" | "radius" | "time" | "strength" | "inspect")
                }
                _ => match kind {
                    "Clock" => matches!(
                        name,
                        "bpm"
                            | "quantize"
                            | "pause"
                            | "resume"
                            | "btos"
                            | "stob"
                            | "mstos"
                            | "btoms"
                            | "toSamples"
                            | "sampleRate"
                    ),
                    "Theory" => matches!(name, "root" | "mode" | "tuning" | "degree"),
                    "Console" => matches!(name, "clear" | "detail"),
                    "console" => matches!(name, "clear" | "log" | "error"),
                    "Graphics" => matches!(name, "camera" | "clear"),
                    "static" => matches!(name, "presets" | "list"),
                    "shape" => matches!(
                        name,
                        "translate"
                            | "rotate"
                            | "scale"
                            | "render"
                            | "amount"
                            | "distance"
                            | "fold"
                            | "c"
                            | "material"
                            | "threshold"
                            | "color"
                            | "radius"
                            | "size"
                            | "stop"
                            | "texture"
                    ),
                    "texture" => {
                        matches!(name, "scale" | "radius" | "time" | "strength")
                            && !candidate.contains('(')
                    }
                    "instrument" => matches!(
                        name,
                        "note"
                            | "notef"
                            | "notec"
                            | "chord"
                            | "trigger"
                            | "gain"
                            | "pan"
                            | "frequency"
                            | "decay"
                            | "attack"
                            | "release"
                            | "glide"
                            | "cutoff"
                            | "Q"
                            | "saturation"
                            | "loudness"
                            | "loudnessV"
                            | "cutoffV"
                            | "QV"
                            | "gainV"
                            | "pick"
                            | "spread"
                            | "maxVoices"
                            | "voices"
                            | "octave"
                            | "waveform"
                            | "pulsewidth"
                            | "antialias"
                            | "detune2"
                            | "detune3"
                            | "cmRatio"
                            | "index"
                            | "feedback"
                            | "blend"
                            | "useADSR"
                            | "shape"
                            | "sustainTime"
                            | "sustainLevel"
                            | "sustain"
                            | "filterMult"
                            | "hold"
                            | "filterModel"
                            | "filterMode"
                            | "rate"
                            | "start"
                            | "end"
                            | "loops"
                            | "files"
                            | "length"
                            | "pickplay"
                            | "stop"
                            | "dispose"
                            | "connect"
                            | "disconnect"
                            | "fx"
                            | "out"
                            | "follow"
                            | "inspect"
                    ),
                    "kit" => matches!(
                        name,
                        "play"
                            | "kd"
                            | "sd"
                            | "ch"
                            | "oh"
                            | "cp"
                            | "cb"
                            | "seqs"
                            | "stop"
                            | "dispose"
                            | "connect"
                            | "disconnect"
                            | "fx"
                    ),
                    "empty" => false,
                    "effect" => matches!(
                        name,
                        "gain"
                            | "pan"
                            | "mix"
                            | "time"
                            | "cutoff"
                            | "feedback"
                            | "sampleRate"
                            | "bitDepth"
                            | "roomSize"
                            | "damping"
                            | "dry"
                            | "wet1"
                            | "wet2"
                            | "wetdry"
                            | "drive"
                            | "pregain"
                            | "postgain"
                            | "connect"
                            | "disconnect"
                            | "fx"
                            | "stop"
                            | "dispose"
                            | "inspect"
                            | "out"
                            | "follow"
                    ),
                    _ => true,
                },
            };
            allowed.then_some(candidate)
        })
        .filter(|candidate| candidate.starts_with(member))
        .take(12)
        .collect()
}

fn receiver_kind<'a>(source: &str, receiver: &'a str) -> &'a str {
    if matches!(
        receiver,
        "Clock" | "Theory" | "Console" | "console" | "Graphics"
    ) {
        return receiver;
    }
    fn constructor(value: &str) -> &'static str {
        let name = value
            .trim_start()
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .next()
            .unwrap_or("");
        match name {
            "Synth" | "Sine" | "FM" | "Monosynth" | "Pluck" | "Kick" | "Hat" | "Snare"
            | "Sampler" | "Freesound" | "Soundfont" | "Clap" | "Conga" | "PolySynth" | "PolyFM"
            | "PolyMono" => "instrument",
            "Drums" | "EDrums" => "kit",
            "Bus2" | "Delay" | "Reverb" | "Freeverb" | "Filter" | "Distortion" | "BitCrusher" => {
                "effect"
            }
            "Sphere" | "Box" | "Torus" | "Plane" | "Julia" | "Mandelbulb" | "Union"
            | "Difference" | "Intersection" | "RoundUnion" | "Repeat" | "Twist" => "shape",
            "Texture" => "texture",
            _ => "",
        }
    }
    let kind = constructor(receiver);
    if !kind.is_empty() {
        return if matches!(kind, "instrument" | "effect") {
            "static"
        } else {
            "empty"
        };
    }
    for (index, _) in source.rmatch_indices(receiver) {
        if index > 0
            && source[..index]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.'))
        {
            continue;
        }
        let suffix = source[index + receiver.len()..].trim_start();
        if let Some(value) = suffix.strip_prefix('=')
            && !value.starts_with('=')
        {
            return constructor(value);
        }
    }
    ""
}
pub fn insert(source: &mut String, cursor: usize, completion: &str) -> usize {
    let byte = byte_cursor(source, cursor);
    let prefix = &source[..byte];
    let start = prefix
        .char_indices()
        .rev()
        .find(|(_, ch)| !(ch.is_ascii_alphanumeric() || *ch == '_'))
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let start_char = source[..start].chars().count();
    source.replace_range(start..byte, completion);
    start_char + completion.chars().count()
}
fn byte_cursor(source: &str, cursor: usize) -> usize {
    source
        .char_indices()
        .nth(cursor)
        .map_or(source.len(), |(index, _)| index)
}
pub fn line_cursor(source: &str, line: usize) -> usize {
    source
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(|line| line.chars().count())
        .sum::<usize>()
        .min(source.chars().count())
}
pub fn diagnostic_line(message: &str) -> Option<usize> {
    if let Some((_, suffix)) = message.split_once("line ") {
        let number: String = suffix.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(line) = number.parse::<usize>() {
            return Some(line);
        }
    }
    message.lines().rev().find_map(|line| {
        if !line.contains("at ") {
            return None;
        }
        let mut pieces = line.trim_end_matches(')').rsplitn(3, ':');
        pieces.next()?.trim().parse::<usize>().ok()?;
        pieces.next()?.trim().parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completion_preserves_receivers_and_unicode_text() {
        let mut source = "// café\nvar s=Synth();s.no".to_string();
        let cursor = source.chars().count();
        assert!(suggestions(&source, cursor).contains(&"note.seq([0,2,4],1/4)"));
        let cursor = insert(&mut source, cursor, "note(0)");
        assert!(source.ends_with("s.note(0)"));
        assert_eq!(cursor, source.chars().count());
        assert_eq!(line_cursor(&source, 2), 8);
    }
    #[test]
    fn diagnostics_extract_parser_and_last_script_stack_locations() {
        assert_eq!(diagnostic_line("SyntaxError at line 3, col 2"), Some(3));
        assert_eq!(
            diagnostic_line("Error\n at helper (bootstrap:90:2)\n at main (live:4:1)"),
            Some(4)
        );
        assert_eq!(diagnostic_line("Audio queue is full"), None);
    }
}
