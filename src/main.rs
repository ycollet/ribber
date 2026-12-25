use std::{
    fs::OpenOptions,
    io::BufWriter,
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use clap::{Parser, Subcommand};
use ribber::{app::App, editor, engine::Engine, worker};

#[derive(Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
struct Cli {
    /// Open a script in the native editor instead of the bundled demo.
    #[arg(long)]
    file: Option<PathBuf>,

    #[arg(long, hide = true, conflicts_with = "file")]
    smoke_test: bool,

    #[arg(long, hide=true, conflicts_with_all=["file","smoke_test"])]
    script_worker: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Prepare licensed remote samples for offline scripts.
    Samples {
        /// A HTTPS URL, numeric Freesound ID, text query, or JSON options.
        source: String,
        #[arg(long)]
        allow_network: bool,
        #[arg(long)]
        allow_noncommercial: bool,
        #[arg(long, value_enum)]
        license: Option<ribber::remote_samples::License>,
        #[arg(long, default_value = "")]
        author: String,
        #[arg(long)]
        cache: Option<PathBuf>,
    },
    /// Evaluate and validate a script without opening a window or audio device.
    Check { script: PathBuf },

    /// Render a script to a stereo 48000 Hz float WAV without an audio device.
    Render {
        script: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 5.0)]
        seconds: f64,
    },
}

fn run(cli: Cli) -> Result<(), String> {
    if cli.script_worker {
        return worker::serve();
    }
    match cli.command {
        Some(Command::Samples {
            source,
            allow_network,
            allow_noncommercial,
            license,
            author,
            cache,
        }) => {
            use ribber::remote_samples::{Approval, Cache, Fetcher, Query};
            let query = if source.contains("://") {
                Query::Url { url: source }
            } else {
                ribber::remote_samples::freesound(
                    serde_json::from_str(&source).unwrap_or(serde_json::Value::String(source)),
                    serde_json::json!({}),
                )?
            };
            let cache = Cache::new(cache.unwrap_or_else(Cache::default_path));
            let (record, _) = Fetcher::new(cache).fetch(
                &query,
                &Approval {
                    network: allow_network,
                    noncommercial: allow_noncommercial,
                    license,
                    author,
                },
                &AtomicBool::new(false),
                |text| println!("{text}"),
            )?;
            for asset in record.assets {
                println!(
                    "{} | {} | {} | {}",
                    asset.name, asset.author, asset.source, asset.license_url
                );
            }
            Ok(())
        }
        Some(Command::Check { script }) => {
            let source = editor::read_script(&script)?;
            let executable = std::env::current_exe()
                .map_err(|error| format!("Cannot locate Ribber: {error}"))?;
            let program = worker::evaluate(
                &executable,
                source,
                script.parent().unwrap_or(std::path::Path::new(".")).into(),
            )?;
            if !program.remote_samples.is_empty() {
                return Err("Uncached remote samples require editor approval or `ribber samples SOURCE --allow-network`; check never downloads".into());
            }
            for (error, message) in &program.logs {
                if *error {
                    eprintln!("{message}");
                } else {
                    println!("{message}");
                }
            }
            println!(
                "Valid script: {} audio commands, graphics update: {}",
                program.audio.len(),
                !program.graphics.is_empty()
            );
            Ok(())
        }
        Some(Command::Render {
            script,
            output,
            seconds,
        }) => {
            if !seconds.is_finite() || seconds <= 0.0 || seconds > 600.0 {
                return Err("--seconds must be greater than 0 and at most 600".into());
            }
            let source = editor::read_script(&script)?;
            let executable = std::env::current_exe()
                .map_err(|error| format!("Cannot locate Ribber: {error}"))?;
            let program = worker::evaluate(
                &executable,
                source,
                script.parent().unwrap_or(std::path::Path::new(".")).into(),
            )?;
            let mut engine = Engine::new(48_000)?;
            if !program.remote_samples.is_empty() {
                return Err("Uncached remote samples require editor approval or `ribber samples SOURCE --allow-network`; render never downloads".into());
            }
            for command in program.audio {
                engine.apply(command)?;
            }
            let report_callback = |engine: &mut Engine| {
                let error = engine.take_callback_error();
                if error != 0 {
                    eprintln!(
                        "{}; the offending callback was canceled.",
                        ribber::callbacks::error_message(error)
                    );
                }
            };
            report_callback(&mut engine);
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&output)
                .map_err(|error| format!("Cannot create {}: {error}", output.display()))?;
            let mut writer = hound::WavWriter::new(
                BufWriter::new(file),
                hound::WavSpec {
                    channels: 2,
                    sample_rate: 48_000,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                },
            )
            .map_err(|error| format!("Cannot initialize WAV output: {error}"))?;
            let frames = (seconds * 48_000.0).round() as u64;
            for _ in 0..frames {
                let samples = engine.next_frame();
                report_callback(&mut engine);
                for sample in samples {
                    writer
                        .write_sample(sample)
                        .map_err(|error| format!("Cannot write WAV output: {error}"))?;
                }
            }
            writer
                .finalize()
                .map_err(|error| format!("Cannot finalize WAV output: {error}"))?;
            println!("Rendered {seconds} seconds to {}", output.display());
            Ok(())
        }
        None => {
            let (source, path) = match cli.file {
                Some(path) => (editor::read_script(&path)?, path.display().to_string()),
                None => (include_str!("../examples/demo.js").into(), String::new()),
            };
            let rendered_frames = Arc::new(AtomicU32::new(0));
            let smoke_failed = Arc::new(AtomicBool::new(false));
            let frames = rendered_frames.clone();
            let failed = smoke_failed.clone();
            let icon =
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/ribber-256.png"))
                    .map_err(|error| format!("Cannot decode application icon: {error}"))?;
            let options = eframe::NativeOptions {
                renderer: eframe::Renderer::Wgpu,
                viewport: eframe::egui::ViewportBuilder::default()
                    .with_inner_size([1100.0, 720.0])
                    .with_min_inner_size([750.0, 450.0])
                    .with_icon(icon),
                ..Default::default()
            };
            eframe::run_native(
                "Ribber",
                options,
                Box::new(move |cc| {
                    App::new(cc, source, path, cli.smoke_test, frames, failed)
                        .map(|app| Box::new(app) as Box<dyn eframe::App>)
                        .map_err(|error| error.into())
                }),
            )
            .map_err(|error| format!("Cannot run native application: {error}"))?;
            if cli.smoke_test {
                if smoke_failed.load(Ordering::Relaxed) {
                    return Err("Native audio failed during the smoke test".into());
                }
                if rendered_frames.load(Ordering::Relaxed) < 3 {
                    return Err("Native UI closed before the graphics smoke test completed".into());
                }
                println!("Native UI, GPU rendering, and audio startup succeeded.");
            }
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn command_line_configuration_is_valid() {
        Cli::command().debug_assert();
    }
}
