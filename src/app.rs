use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::{
    audio::AudioOutput,
    editor,
    geometry::World,
    graphics,
    help::HelpViewer,
    highlighting::BackgroundHighlighter,
    worker::{ClockSnapshot, Completion, Worker},
};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Session {
    #[serde(default)]
    preload: String,
    #[serde(default = "default_editor_font")]
    editor_font: f32,
    source: String,
    path: String,
    volume: f64,
    #[serde(default)]
    overlay_code: bool,
    #[serde(default)]
    dc_blocker: bool,
}

fn default_editor_font() -> f32 {
    crate::controls::Controls::default().font
}

struct ScheduledProgram {
    position: f64,
    completion: Completion,
}

fn clear_console_shortcut(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| {
        input.consume_key(egui::Modifiers::CTRL, egui::Key::Backslash)
            || input.consume_key(egui::Modifiers::COMMAND, egui::Key::Backslash)
    })
}

fn show_console_entry(ui: &mut egui::Ui, entry: &crate::console::Entry, jump: &mut Option<usize>) {
    use crate::console::Body;
    match &entry.body {
        Body::Message(message) => {
            let color = if message.error {
                egui::Color32::LIGHT_RED
            } else {
                ui.visuals().text_color()
            };
            ui.horizontal_wrapped(|ui| {
                if let Some(line) = message.line
                    && ui.link(format!("Line {line}")).clicked()
                {
                    *jump = Some(line);
                }
                ui.colored_label(color, &message.text);
            });
        }
        Body::Group(children) => {
            egui::CollapsingHeader::new(format!("Executed code: {} messages", children.len()))
                .id_salt(("console-group", entry.id))
                .default_open(false)
                .show(ui, |ui| {
                    for child in children {
                        show_console_entry(ui, child, jump);
                    }
                });
        }
        Body::Inspection {
            data,
            sample,
            pending,
        } => {
            egui::CollapsingHeader::new(format!("Inspect {} #{}", data.name, data.id))
                .id_salt(("console-inspection", entry.id)).default_open(true)
                .show(ui, |ui| {
                    let live = sample.as_deref().copied().filter(|sample| sample.mask & crate::inspection::VALID != 0);
                    if let Some(sample) = live {
                        ui.label(format!("Native sample at {:.6} seconds; request inspection again to refresh.", sample.seconds));
                    } else if *pending {
                        ui.label("Waiting for the next native audio buffer.");
                    } else {
                        ui.label("Native state unavailable: audio is unavailable, or the object or session was cleared before capture.");
                    }
                    egui::Grid::new(("inspection-properties", entry.id)).striped(true).show(ui, |ui| {
                        ui.strong("Property");
                        ui.strong("JavaScript snapshot");
                        ui.strong("Native sample");
                        ui.end_row();
                        for property in &data.properties {
                            ui.label(&property.name);
                            ui.label(format!("{:.6}", property.assigned));
                            if let Some(sample) = live {
                                if let Some(value) = sample.value(property.parameter, data.effect) { ui.label(format!("{value:.6}")); }
                                else { ui.label("per-voice pitch"); }
                            } else { ui.label("unavailable"); }
                            ui.end_row();
                        }
                    });
                    ui.label("JavaScript getters retain assignment-time values. Native pan uses -1 to 1.");
                    if matches!(data.compatibility, crate::engine::Compatibility::Upstream) {
                        ui.label("This object's JavaScript pan uses 0 to 1 (upstream compatibility).");
                    } else {
                        ui.label("This object's JavaScript pan uses -1 to 1 (native compatibility).");
                    }
                    ui.label("Native samples show shared controls, not individual voice pitches or envelope levels.");
                    if let Some(sample) = live && !data.effect {
                        let waveform = ["sine", "saw", "square", "triangle", "pulse"].get(sample.values[32] as usize).unwrap_or(&"unknown");
                        ui.label(format!("Native settings: {waveform}, octave {}, voices {}/{}, filter enabled {}, model {}, mode {}, staged envelope {}, antialias {}, shape {}.",
                            sample.values[33], sample.values[31], sample.values[34], sample.values[40] != 0.0, sample.values[35], sample.values[36],
                            sample.values[37] != 0.0, sample.values[38] != 0.0, if sample.values[39] == 0.0 { "linear" } else { "exponential" }));
                    }
                    ui.label(format!("Other supported members: {}", data.methods.join(", ")));
                });
        }
    }
}

pub struct App {
    callback_logs: u64,
    controls: crate::controls::Controls,
    preload: crate::preload::Preload,
    downloads: crate::remote_samples::Downloads,
    sample_approval: crate::remote_samples::Approval,
    execution_timing: crate::controls::Timing,
    scheduled: Option<Box<ScheduledProgram>>,
    worker: Option<Worker>,
    executable: PathBuf,
    audio: Option<AudioOutput>,
    world: World,
    source: String,
    file_path: String,
    volume: f64,
    console: crate::console::Console,
    started: Instant,
    last_frame: Instant,
    has_onframe: bool,
    completing: bool,
    help: HelpViewer,
    highlighter: BackgroundHighlighter,
    overlay_code: bool,
    dc_blocker: bool,
    focus_editor: bool,
    jump: Option<usize>,
    selection_line: usize,
    rendered_frames: Arc<AtomicU32>,
    smoke_test: bool,
    smoke_failed: Arc<AtomicBool>,
    smoke_submitted: bool,
    smoke_applied: Option<u32>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        source: String,
        file_path: String,
        smoke_test: bool,
        rendered_frames: Arc<AtomicU32>,
        smoke_failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        graphics::initialize(cc)?;
        let executable = std::env::current_exe()
            .map_err(|error| format!("Cannot locate Ribber executable: {error}"))?;
        let mut app = Self {
            callback_logs: 0,
            controls: crate::controls::Controls::default(),
            preload: crate::preload::Preload::default(),
            downloads: crate::remote_samples::Downloads::default(),
            sample_approval: crate::remote_samples::Approval::default(),
            execution_timing: crate::controls::Timing::Immediate,
            scheduled: None,
            worker: Some(Worker::spawn(&executable)?),
            executable,
            audio: None,
            world: World::default(),
            source,
            file_path,
            volume: 0.8,
            console: crate::console::Console::default(),
            started: Instant::now(),
            last_frame: Instant::now(),
            has_onframe: false,
            completing: false,
            help: HelpViewer::default(),
            highlighter: BackgroundHighlighter::new(cc.egui_ctx.clone())?,
            overlay_code: false,
            dc_blocker: false,
            focus_editor: false,
            jump: None,
            selection_line: 1,
            rendered_frames,
            smoke_test,
            smoke_failed,
            smoke_submitted: false,
            smoke_applied: None,
        };
        if !smoke_test
            && let Some(saved) = cc
                .storage
                .and_then(|storage| storage.get_string("ribber.session"))
        {
            match serde_json::from_str::<Session>(&saved) {
                Ok(session)
                    if session.source.len() <= 64 * 1024
                        && session.volume.is_finite()
                        && (0.0..=1.0).contains(&session.volume) =>
                {
                    let recovered = app.file_path.is_empty();
                    if recovered {
                        app.source = session.source;
                        app.file_path = session.path;
                    }
                    app.volume = session.volume;
                    app.overlay_code = session.overlay_code;
                    app.dc_blocker = session.dc_blocker;
                    if session.editor_font.is_finite() {
                        app.controls.font = session.editor_font.clamp(8.0, 36.0);
                    }
                    if !session.preload.is_empty() {
                        match crate::preload::Preload::restore(session.preload.into()) {
                            Ok(preload) => app.preload = preload,
                            Err(error) => app.log(true, error),
                        }
                    }
                    if recovered {
                        app.log(
                            false,
                            "Recovered editor session; audio is not started automatically.",
                        );
                    }
                }
                Ok(_) => app.log(true, "Saved session is invalid; opening the bundled demo."),
                Err(error) => app.log(true, format!("Cannot recover saved session: {error}")),
            }
        }
        match AudioOutput::open() {
            Ok(audio) => {
                audio.set_volume(app.volume);
                audio.set_dc_blocker(app.dc_blocker);
                app.log(false, format!("Audio ready: {}", audio.description));
                app.audio = Some(audio);
            }
            Err(error) if smoke_test => return Err(error),
            Err(error) => app.log(true, error),
        }
        app.log(
            false,
            "Ctrl/Cmd+Enter runs the selection or whole script. Ctrl+Space opens API completion.",
        );
        app.log(
            false,
            "Stop cancels JavaScript and resets the live session; editor text is preserved.",
        );
        Ok(app)
    }
    fn log(&mut self, error: bool, text: impl Into<String>) {
        let text = text.into();
        if self.smoke_test && error {
            eprintln!("{text}");
        }
        let line = if error {
            editor::diagnostic_line(&text).map(|line| line + self.selection_line.saturating_sub(1))
        } else {
            None
        };
        self.console.log(error, text, line);
    }
    fn base_dir(&self) -> PathBuf {
        Path::new(&self.file_path)
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf()
    }
    fn clock(&self) -> ClockSnapshot {
        self.audio.as_ref().map_or_else(
            || {
                let seconds = self.started.elapsed().as_secs_f64();
                ClockSnapshot {
                    seconds,
                    position: seconds * 0.5,
                    volume: self.volume,
                    ..Default::default()
                }
            },
            AudioOutput::clock,
        )
    }
    fn reset(&mut self) {
        self.downloads.cancel();
        self.sample_approval = crate::remote_samples::Approval::default();
        self.callback_logs = 0;
        self.scheduled = None;
        self.execution_timing = crate::controls::Timing::Immediate;
        self.preload.approved = false;
        self.completing = false;
        self.controls.completion = None;
        self.controls.camera = false;
        self.console.reset();
        self.started = Instant::now();
        if let Some(audio) = &mut self.audio {
            audio.reset();
        }
        self.world = World::default();
        self.has_onframe = false;
        self.worker = None;
        match Worker::spawn(&self.executable) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.log(true, error),
        }
    }
    fn failed(&mut self, error: String) {
        self.log(true, error);
        if self.smoke_test {
            self.smoke_failed.store(true, Ordering::Relaxed);
        }
        self.reset();
        self.log(
            true,
            "Live session reset after failure; no stale script commands will be applied.",
        );
    }
    fn submit(&mut self, source: String) {
        let base = self.base_dir();
        self.submit_at(source, base, crate::controls::Timing::Immediate);
    }
    fn submit_at(&mut self, source: String, base: PathBuf, timing: crate::controls::Timing) {
        let clock = self.clock();
        if let Some(error) = self.audio.as_ref().and_then(AudioOutput::callback_error) {
            self.log(
                true,
                format!("{error}; the offending callback was canceled."),
            );
        }
        if let Some(snapshot) = self.audio.as_ref().and_then(AudioOutput::callback_snapshot)
            && snapshot.logs != self.callback_logs
        {
            self.callback_logs = snapshot.logs;
            if snapshot.logs > 0 {
                let values = snapshot.log[..usize::from(snapshot.log_len)]
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ");
                self.log(false, format!("Native callback: {values}"));
            }
        }
        if source.trim().is_empty() {
            self.log(false, "Nothing to execute.");
            return;
        }
        if timing == crate::controls::Timing::Bar && !clock.running {
            self.log(true, "Resume transport before scheduling an evaluation.");
            return;
        }
        let result = self
            .worker
            .as_mut()
            .ok_or_else(|| "JavaScript worker is unavailable".to_string())
            .and_then(|worker| worker.submit_with_clock(source, base, clock));
        if let Err(error) = result {
            self.log(true, error);
        } else {
            self.execution_timing = timing;
        }
    }
    fn tick_graphics(&mut self, clock: ClockSnapshot) {
        self.world.set_analysis_snapshot(clock.analysis);
        self.world
            .set_signal_snapshot(self.audio.as_ref().and_then(AudioOutput::signal_snapshot));
        if let Err(error) = self
            .world
            .tick_with_tempo(clock.position, clock.seconds, clock.bpm)
        {
            self.failed(error);
            return;
        }
        if let Some(error) = self.world.take_video_error() {
            self.log(true, format!("Native video: {error}"));
        }
    }
    fn stage(
        &self,
        graphics: &[crate::geometry::GraphicsCommand],
        clock: ClockSnapshot,
    ) -> Result<World, String> {
        let mut staged = self.world.clone();
        staged.set_sample_rate(clock.sample_rate);
        staged.set_analysis_snapshot(clock.analysis);
        staged.set_signal_snapshot(self.audio.as_ref().and_then(AudioOutput::signal_snapshot));
        for command in graphics {
            staged.apply_at(command.clone(), clock.position, clock.seconds)?;
        }
        staged.tick_with_tempo(clock.position, clock.seconds, clock.bpm)?;
        Ok(staged)
    }
    fn completed(&mut self, completion: Completion) {
        if !completion.frame && self.execution_timing == crate::controls::Timing::Bar {
            self.execution_timing = crate::controls::Timing::Immediate;
            let clock = self.clock();
            let position = crate::controls::next_bar(clock.position);
            let mut completion = completion;
            let result = self
                .stage(&completion.program.graphics, clock)
                .and_then(|_| {
                    if let Some(audio) = &mut self.audio {
                        audio.send_at(&completion.program.audio, Some(position))
                    } else if !completion.program.audio.is_empty() {
                        Err("Audio unavailable; cannot schedule audio commands".into())
                    } else {
                        Ok(())
                    }
                });
            if let Err(error) = result {
                self.failed(error);
                return;
            }
            if completion.program.console.is_empty() {
                completion
                    .program
                    .console
                    .push(crate::console::Event::Message {
                        error: false,
                        text: format!(
                            "Applied scheduled script ({} audio commands).",
                            completion.program.audio.len()
                        ),
                    });
            }
            completion.program.audio.clear();
            self.scheduled = Some(Box::new(ScheduledProgram {
                position,
                completion,
            }));
            self.log(
                false,
                format!("Queued evaluation for bar {}.", position as u64),
            );
            return;
        }
        let program = completion.program;
        let clock = self.clock();
        let mut staged = None;
        let result = (|| {
            staged = Some(self.stage(&program.graphics, clock)?);
            if self.audio.is_none()
                && program.audio.iter().any(|command| {
                    !matches!(
                        command,
                        crate::engine::AudioCommand::Clear
                            | crate::engine::AudioCommand::Inspect(_)
                            | crate::engine::AudioCommand::SignalCreate { .. }
                            | crate::engine::AudioCommand::SignalUpdate { .. }
                            | crate::engine::AudioCommand::SequenceControl {
                                target: crate::sequencing::SequenceTarget::Signal { .. },
                                ..
                            }
                    )
                })
            {
                return Err("Audio unavailable; Retry audio before running audio commands".into());
            }
            if !program.audio.is_empty() && self.audio.is_some() {
                self.audio
                    .as_mut()
                    .ok_or("Audio unavailable; Retry audio before running audio commands")?
                    .send(&program.audio)?;
            }
            Ok::<(), String>(())
        })();
        if let Err(error) = result {
            self.failed(error);
            return;
        }
        self.world = staged.unwrap();
        for request in program.remote_samples {
            if let Err(error) = self.downloads.enqueue(request) {
                self.log(true, error);
            }
        }
        self.world
            .set_signal_snapshot(self.audio.as_ref().and_then(AudioOutput::signal_snapshot));
        self.has_onframe = program.has_onframe;
        let silent = program.console.is_empty();
        if self.smoke_test {
            for (error, text) in &program.logs {
                if *error {
                    eprintln!("{text}");
                }
            }
        }
        self.console.apply(program.console, self.selection_line);
        if self.audio.is_none() {
            self.console.cancel_pending();
        }
        if !completion.frame {
            if silent {
                self.log(
                    false,
                    format!("Applied script ({} audio commands).", program.audio.len()),
                );
            }
            if self.smoke_test {
                self.smoke_applied = Some(self.rendered_frames.load(Ordering::Relaxed));
            }
        }
    }
    fn apply_scheduled(&mut self) {
        if self
            .scheduled
            .as_ref()
            .is_some_and(|program| self.clock().position + 1e-9 >= program.position)
            && let Some(program) = self.scheduled.take()
        {
            self.completed(program.completion);
        }
    }
    fn open(&mut self, path: PathBuf) {
        match editor::read_script(&path) {
            Ok(source) => {
                self.source = source;
                self.file_path = path.display().to_string();
                self.log(false, format!("Opened {}", path.display()));
            }
            Err(error) => self.log(true, error),
        }
    }
    fn save_file(&mut self, choose: bool) {
        let path = if choose || self.file_path.is_empty() {
            rfd::FileDialog::new()
                .add_filter("JavaScript", &["js"])
                .set_file_name("session.js")
                .save_file()
        } else {
            Some(PathBuf::from(&self.file_path))
        };
        if let Some(path) = path {
            match editor::save_script(&path, &self.source) {
                Ok(()) => {
                    self.file_path = path.display().to_string();
                    self.log(false, format!("Saved {}", path.display()));
                }
                Err(error) => self.log(true, error),
            }
        }
    }

    fn overlay_toggle(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let response = ui
            .checkbox(&mut self.overlay_code, "Overlay code on graphics")
            .on_hover_text("Edit code over the graphics in a single canvas, like Gibber.");
        if response.changed() {
            self.focus_editor = true;
        }
        response
    }

    fn dc_blocker_toggle(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let response = ui
            .checkbox(&mut self.dc_blocker, "DC Blocker")
            .on_hover_text(
                "Remove constant offset from audio output with a 5 Hz high-pass filter.",
            );
        if response.changed()
            && let Some(audio) = &self.audio
        {
            audio.set_dc_blocker(self.dc_blocker);
        }
        response
    }

    fn save_preload(&mut self) {
        let path = if self.preload.path.as_os_str().is_empty() {
            rfd::FileDialog::new()
                .add_filter("JavaScript", &["js"])
                .set_file_name("preload.js")
                .save_file()
        } else {
            Some(self.preload.path.clone())
        };
        if let Some(path) = path {
            match self.preload.save(&path, &self.source) {
                Ok(()) => self.log(
                    false,
                    "Saved preload. Next startup will ask before running it.",
                ),
                Err(error) => self.log(true, error),
            }
        }
    }
    fn load_preload(&mut self) {
        if self.preload.path.as_os_str().is_empty() {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("JavaScript", &["js"])
                .pick_file()
            else {
                return;
            };
            self.preload.path = path;
        }
        match self.preload.load() {
            Ok(source) => {
                self.source = source;
                self.file_path = self.preload.path.display().to_string();
                self.focus_editor = true;
                self.log(
                    false,
                    "Loaded preload into the editor without executing it.",
                );
            }
            Err(error) => self.log(true, error),
        }
    }
    fn shortcut(
        &mut self,
        ctx: &egui::Context,
        shortcut: crate::controls::Shortcut,
    ) -> Option<crate::controls::Execution> {
        use crate::controls::Shortcut;
        match shortcut {
            Shortcut::Execute(execution) if !self.controls.hidden => {
                self.controls.scope = execution.scope;
                self.completing = false;
                return Some(execution);
            }
            Shortcut::Clear => {
                self.reset();
                self.log(
                    false,
                    "Cleared audiovisuals and cancelled pending execution; editor preserved.",
                );
            }
            Shortcut::Hide => {
                self.controls.hidden = !self.controls.hidden;
                self.completing = false;
                self.focus_editor = !self.controls.hidden;
            }
            Shortcut::Background => self.controls.background = !self.controls.background,
            Shortcut::Font(delta) => {
                self.controls.font = (self.controls.font + f32::from(delta)).clamp(8.0, 36.0)
            }
            Shortcut::Camera => {
                self.controls.camera = !self.controls.camera;
                self.completing = false;
                if self.controls.camera {
                    self.focus_editor = false;
                    if let Some(id) = ctx.memory(|memory| memory.focused()) {
                        ctx.memory_mut(|memory| memory.surrender_focus(id));
                    }
                } else if !self.controls.hidden {
                    self.focus_editor = true;
                }
            }
            Shortcut::SavePreload => self.save_preload(),
            Shortcut::LoadPreload => self.load_preload(),
            Shortcut::Complete => {
                self.completing = true;
                self.controls.suggestion = 0;
            }
            Shortcut::Move(_) | Shortcut::Accept => self.controls.completion = Some(shortcut),
            Shortcut::Escape => self.completing = false,
            _ => {}
        }
        None
    }
    fn camera_controls(&mut self, ctx: &egui::Context) {
        if !self.controls.camera || ctx.memory(|memory| memory.focused().is_some()) {
            return;
        }
        if let Some(camera) = crate::controls::move_camera(ctx, self.world.scene.camera) {
            let clock = self.clock();
            let result = (|| {
                for (parameter, value) in [
                    (
                        crate::geometry::GraphicParameter::CameraX,
                        camera.position[0],
                    ),
                    (
                        crate::geometry::GraphicParameter::CameraY,
                        camera.position[1],
                    ),
                    (
                        crate::geometry::GraphicParameter::CameraZ,
                        camera.position[2],
                    ),
                ] {
                    self.world.apply_at(
                        crate::geometry::GraphicsCommand::Control {
                            id: 0,
                            parameter,
                            control: Box::new(crate::engine::Control::Value(f64::from(value))),
                        },
                        clock.position,
                        clock.seconds,
                    )?;
                }
                self.world.apply_at(
                    crate::geometry::GraphicsCommand::Camera(camera),
                    clock.position,
                    clock.seconds,
                )
            })();
            if let Err(error) = result {
                self.log(true, error);
            }
            ctx.request_repaint_after(graphics::FRAME_INTERVAL);
        }
    }
    fn preload_consent(&mut self, ctx: &egui::Context) {
        if !self.preload.asking {
            return;
        }
        let mut open = true;
        egui::Window::new("Run saved preload?")
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(self.preload.path.display().to_string());
                ui.label("This script may change audio and graphics or read local sample files.");
                ui.label(
                    "Approval applies only to this startup. Closing this window does not run it.",
                );
                egui::CollapsingHeader::new("Review script").show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .show(ui, |ui| {
                            ui.code(self.preload.source.as_deref().unwrap_or(""));
                        });
                });
                ui.horizontal(|ui| {
                    if ui.button("Run once").clicked() {
                        self.preload.approved = true;
                        self.preload.asking = false;
                    }
                    if ui.button("Do not run").clicked() {
                        self.preload.asking = false;
                    }
                    if ui.button("Load into editor").clicked() {
                        self.preload.asking = false;
                        self.load_preload();
                    }
                });
            });
        self.preload.asking &= open;
    }

    fn sample_consent(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.downloads.poll() {
            match result {
                Ok((request, data)) => {
                    let commands = data
                        .into_iter()
                        .enumerate()
                        .map(
                            |(index, data)| crate::engine::AudioCommand::RemoteSampleSlot {
                                id: request.id,
                                index,
                                ticket: request.ticket,
                                data,
                            },
                        )
                        .collect::<Vec<_>>();
                    let result = self
                        .audio
                        .as_mut()
                        .ok_or_else(|| {
                            "Audio unavailable; cached samples can load after Retry audio"
                                .to_string()
                        })
                        .and_then(|audio| audio.send(&commands));
                    match result {
                        Ok(()) => self.log(
                            false,
                            format!(
                                "Loaded {}. Trigger it again or keep its sequence running.",
                                request.query.label()
                            ),
                        ),
                        Err(error) => self.log(true, error),
                    }
                }
                Err(error) => self.log(true, error),
            }
            self.sample_approval = crate::remote_samples::Approval::default();
        }
        if self.downloads.active.is_some() {
            egui::Window::new("Sample download")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(&self.downloads.progress);
                    if ui.button("Cancel downloads").clicked() {
                        self.downloads.cancel();
                    }
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        } else if let Some(request) = self.downloads.pending.first().cloned() {
            let mut open = true;
            let mut deny = false;
            let mut download = false;
            egui::Window::new("Approve remote samples?")
                .collapsible(false)
                .open(&mut open)
                .show(ctx, |ui| {
                ui.label(request.query.label());
                ui.label("Download licensed audio into the local cache. This approval applies only to this request.");
                ui.checkbox(&mut self.sample_approval.noncommercial, "Allow CC BY-NC samples for noncommercial use");
                if matches!(request.query, crate::remote_samples::Query::Url { .. }) {
                    ui.label("Confirm the source license and author before downloading.");
                    for license in [crate::remote_samples::License::Cc0, crate::remote_samples::License::CcBy, crate::remote_samples::License::CcByNc] {
                        ui.radio_value(&mut self.sample_approval.license, Some(license), format!("{license:?}"));
                    }
                    ui.text_edit_singleline(&mut self.sample_approval.author);
                } else {
                    ui.label("Authentication uses FREESOUND_API_KEY outside scripts. Previews do not require OAuth.");
                }
                ui.horizontal(|ui| {
                    download=ui.button("Download once").clicked();
                    deny=ui.button("Deny").clicked();
                });
            });
            if deny || !open {
                self.downloads.pending.remove(0);
                self.sample_approval = crate::remote_samples::Approval::default();
                self.log(true, "Remote sample access denied; sampler remains silent.");
            } else if download {
                self.sample_approval.network = true;
                self.downloads.start(self.sample_approval.clone());
            }
        }
    }

    fn show_editor(&mut self, ui: &mut egui::Ui, shortcut: bool) -> (Option<String>, usize) {
        let ctx = ui.ctx().clone();
        let mut selection = None;
        let mut selection_line = 1;
        ui.strong("JavaScript / Gibber 2.1.0 compatibility baseline");
        if let Some(status) = self.highlighter.status() {
            ui.label(status);
        }
        let theme = egui_extras::syntax_highlighting::CodeTheme::from_memory(&ctx, ui.style());
        let mut style = (**ui.style()).clone();
        style.override_font_id = Some(egui::FontId::monospace(self.controls.font));
        let style = Arc::new(style);
        let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, width: f32| {
            let mut job = self
                .highlighter
                .layout(style.clone(), &theme, buffer.as_str());
            job.wrap.max_width = width;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        egui::ScrollArea::both()
            .auto_shrink([!self.overlay_code; 2])
            .show(ui, |ui| {
                let editor = egui::TextEdit::multiline(&mut self.source)
                    .id(egui::Id::new("ribber.source"))
                    .code_editor()
                    .font(egui::FontId::monospace(self.controls.font))
                    .layouter(&mut layouter)
                    .desired_width(f32::INFINITY)
                    .desired_rows(34);
                let editor = if self.overlay_code {
                    editor.frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(4, 2)))
                } else {
                    editor
                };
                let mut output = editor.show(ui);
                let cursor = output
                    .cursor_range
                    .map_or(0, |range| usize::from(range.primary.index));
                if shortcut && let Some(range) = output.cursor_range {
                    let [start, end] = range.sorted_cursors();
                    let (source, line) = editor::execution(
                        &self.source,
                        start.index.into(),
                        end.index.into(),
                        self.controls.scope,
                    );
                    selection_line = line;
                    selection = Some(source);
                } else if shortcut {
                    let (source, line) = editor::execution(&self.source, 0, 0, self.controls.scope);
                    selection = Some(source);
                    selection_line = line;
                }
                if self.focus_editor {
                    output.response.request_focus();
                    self.focus_editor = false;
                }
                if let Some(line) = self.jump.take() {
                    let cursor = editor::line_cursor(&self.source, line);
                    output
                        .state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(cursor),
                        )));
                    output.response.request_focus();
                    output.state.clone().store(&ctx, output.response.id);
                }
                if output.response.changed()
                    && self.source.chars().nth(cursor.saturating_sub(1)) == Some('.')
                {
                    self.completing = true;
                    self.controls.suggestion = 0;
                }
                if self.completing {
                    let suggestions = editor::suggestions(&self.source, cursor);
                    if suggestions.is_empty() {
                        self.completing = false;
                    } else {
                        self.controls.suggestion =
                            self.controls.suggestion.min(suggestions.len() - 1);
                        match self.controls.completion.take() {
                            Some(crate::controls::Shortcut::Move(delta)) => {
                                self.controls.suggestion = (self.controls.suggestion as isize
                                    + isize::from(delta))
                                .rem_euclid(suggestions.len() as isize)
                                    as usize;
                            }
                            Some(crate::controls::Shortcut::Accept) => {
                                let cursor = editor::insert(
                                    &mut self.source,
                                    cursor,
                                    suggestions[self.controls.suggestion],
                                );
                                output.state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(egui::text::CCursor::new(cursor)),
                                ));
                                output.state.clone().store(&ctx, output.response.id);
                                output.response.request_focus();
                                self.completing = false;
                            }
                            _ => {}
                        }
                        if self.completing {
                            egui::Area::new(egui::Id::new("ribber.completion"))
                                .order(egui::Order::Foreground)
                                .fixed_pos(output.response.rect.left_top() + egui::vec2(20.0, 35.0))
                                .show(&ctx, |ui| {
                                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                                        ui.label("API completion");
                                        for (index, item) in suggestions.into_iter().enumerate() {
                                            if ui
                                                .selectable_label(
                                                    index == self.controls.suggestion,
                                                    item,
                                                )
                                                .clicked()
                                            {
                                                let cursor =
                                                    editor::insert(&mut self.source, cursor, item);
                                                output.state.cursor.set_char_range(Some(
                                                    egui::text::CCursorRange::one(
                                                        egui::text::CCursor::new(cursor),
                                                    ),
                                                ));
                                                output
                                                    .state
                                                    .clone()
                                                    .store(&ctx, output.response.id);
                                                output.response.request_focus();
                                                self.completing = false;
                                            }
                                        }
                                    });
                                });
                        }
                    }
                }
            });
        (selection, selection_line)
    }

    fn show_workspace(
        &mut self,
        ui: &mut egui::Ui,
        time: f32,
        shortcut: bool,
    ) -> (Option<String>, usize) {
        let mut selection = (None, 1);
        if !self.overlay_code && !self.controls.hidden {
            egui::Panel::left("editor")
                .resizable(true)
                .default_size(600.0)
                .min_size(260.0)
                .show(ui, |ui| selection = self.show_editor(ui, shortcut));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if !self.controls.hidden {
                ui.strong(if self.overlay_code {
                    "Code + graphics"
                } else {
                    "Native CSG ray marching"
                });
            }
            let canvas = ui.available_rect_before_wrap();
            if let Err(error) =
                graphics::show(ui, &self.world.scene, time, self.rendered_frames.clone())
            {
                self.failed(error);
            }
            if self.overlay_code && !self.controls.hidden {
                if self.controls.background {
                    ui.painter()
                        .rect_filled(canvas, 0.0, egui::Color32::from_black_alpha(120));
                }
                ui.scope_builder(egui::UiBuilder::new().max_rect(canvas), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(canvas));
                    selection = self.show_editor(ui, shortcut);
                });
            }
        });
        selection
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.highlighter.poll();
        if let Some(audio) = &mut self.audio {
            audio.maintain();
        }
        let errors: Vec<_> = self
            .audio
            .iter()
            .flat_map(AudioOutput::errors)
            .map(|error| error.to_string())
            .collect();
        if !errors.is_empty() {
            self.audio = None;
            self.reset();
            for error in errors {
                self.log(
                    true,
                    format!("Audio stream failed: {error}. Use Retry audio."),
                );
            }
            if self.smoke_test {
                self.smoke_failed.store(true, Ordering::Relaxed);
            }
        }
        let result = self.worker.as_mut().map(Worker::poll);
        match result {
            Some(Ok(Some(completion))) => self.completed(completion),
            Some(Err(error)) => self.failed(error),
            _ => {}
        }
        self.apply_scheduled();
        if self.scheduled.is_none()
            && self
                .worker
                .as_ref()
                .is_some_and(|worker| worker.ready() && !worker.busy())
            && let Some((source, base)) = self.preload.take_approved()
        {
            self.selection_line = 1;
            self.submit_at(source, base, crate::controls::Timing::Immediate);
        }
        let clock = self.clock();
        self.volume = clock.volume;
        if let Some(snapshot) = self
            .audio
            .as_ref()
            .and_then(AudioOutput::inspection_snapshot)
        {
            self.console.samples(snapshot);
        }
        self.tick_graphics(clock);
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.ready() || worker.busy())
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if clock.running {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        let clock = self.clock();
        if clear_console_shortcut(ctx) {
            self.console.clear();
        }
        if self.help.handle_shortcut(ctx) {
            self.completing = false;
            self.controls.completion = None;
        }
        let help_search_focused = self.help.search_has_focus(ctx);
        let editor_focused = !help_search_focused
            && ctx.memory(|memory| {
                memory
                    .focused()
                    .is_none_or(|id| id == egui::Id::new("ribber.source"))
            });
        let execution = crate::controls::shortcut(ctx, editor_focused, self.completing)
            .and_then(|shortcut| self.shortcut(ctx, shortcut));
        let shortcut = execution.is_some();
        self.camera_controls(ctx);
        let ready = self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.ready() && !worker.busy())
            && self.scheduled.is_none();
        let mut run_all = false;
        if !self.controls.hidden {
            egui::Panel::top("toolbar").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading("Ribber");
                    run_all = ui.add_enabled(ready, egui::Button::new("Run")).clicked();
                    if ui.button("Stop").clicked() {
                        self.reset();
                        self.log(
                            false,
                            "Stopped and cancelled JavaScript; fresh live session.",
                        );
                    }
                    if ui.button("Reset").clicked() {
                        self.reset();
                        self.log(false, "Live session reset; editor preserved.");
                    }
                    if ui
                        .add_enabled(
                            self.audio.is_some(),
                            egui::Button::new(if clock.running { "Pause" } else { "Resume" }),
                        )
                        .clicked()
                        && let Some(audio) = &self.audio
                    {
                        audio.set_running(!clock.running);
                    }
                    if ui.button("Retry audio").clicked() {
                        self.audio = None;
                        match AudioOutput::open() {
                            Ok(audio) => {
                                audio.set_volume(self.volume);
                                audio.set_dc_blocker(self.dc_blocker);
                                self.log(false, format!("Audio ready: {}", audio.description));
                                self.audio = Some(audio);
                                self.reset();
                            }
                            Err(error) => self.log(true, error),
                        }
                    }
                    ui.label(format!(
                        "{:.1} BPM / beat {:.1}",
                        clock.bpm,
                        clock.position * 4.0
                    ));
                    if !ready {
                        ui.spinner();
                    }
                    if ui.button("Help (F1)").clicked() {
                        self.completing = false;
                        self.help.open(ctx);
                    }
                    self.overlay_toggle(ui);
                    self.dc_blocker_toggle(ui);
                    if let Some(program) = &self.scheduled {
                        ui.label(format!("Waiting for bar {}", program.position as u64));
                    }
                    if self.controls.camera {
                        ui.label("Camera: WASD / arrows / Alt");
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Open...").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("JavaScript", &["js"])
                            .pick_file()
                    {
                        self.open(path);
                    }
                    if ui.button("Save").clicked() {
                        self.save_file(false);
                    }
                    if ui.button("Save as...").clicked() {
                        self.save_file(true);
                    }
                    ui.menu_button("Preload", |ui| {
                        if ui.button("Save editor as preload").clicked() {
                            self.save_preload();
                            ui.close();
                        }
                        if ui.button("Load preload into editor").clicked() {
                            self.load_preload();
                            ui.close();
                        }
                    });
                    ui.menu_button("Examples", |ui| {
                        for (name, source) in [
                            ("Demo", include_str!("../examples/demo.js")),
                            (
                                "Polyphony and effects",
                                include_str!("../examples/polyphony.js"),
                            ),
                            (
                                "Patterns and drums",
                                include_str!("../examples/patterns.js"),
                            ),
                            ("CSG and animation", include_str!("../examples/graphics.js")),
                            (
                                "Acid bass and drums",
                                include_str!("../examples/acid-dorian.js"),
                            ),
                        ] {
                            if ui.button(name).clicked() {
                                self.source = source.into();
                                self.file_path.clear();
                                ui.close();
                            }
                        }
                    });
                    ui.label(if self.file_path.is_empty() {
                        "Unsaved script"
                    } else {
                        &self.file_path
                    });
                    if ui
                        .add(egui::Slider::new(&mut self.volume, 0.0..=1.0).text("Volume"))
                        .changed()
                        && let Some(audio) = &self.audio
                    {
                        audio.set_volume(self.volume);
                    }
                });
            });
            egui::Panel::bottom("console")
                .resizable(true)
                .default_size(140.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Console");
                        if self.audio.is_none() {
                            ui.colored_label(egui::Color32::LIGHT_RED, "Audio unavailable");
                        }
                        if ui
                            .button("Clear messages")
                            .on_hover_text("Ctrl/Cmd+\\ clears only the console.")
                            .clicked()
                        {
                            self.console.clear();
                        }
                    });
                    egui::ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for entry in &self.console.entries {
                                show_console_entry(ui, entry, &mut self.jump);
                            }
                        });
                });
        }
        let (selection, selection_line) = self.show_workspace(ui, clock.seconds as f32, shortcut);
        self.help.show(ctx);
        self.preload_consent(ctx);
        self.sample_consent(ctx);
        let clock = self.clock();
        if run_all || shortcut {
            if !ready {
                self.log(
                    false,
                    "Wait for the current evaluation or its scheduled bar.",
                );
            } else {
                self.selection_line = if run_all { 1 } else { selection_line };
                let source = if run_all {
                    self.source.clone()
                } else {
                    selection.unwrap_or_default()
                };
                self.submit_at(
                    source,
                    self.base_dir(),
                    if run_all {
                        crate::controls::Timing::Immediate
                    } else {
                        execution.unwrap().timing
                    },
                );
            }
        } else if ready
            && self.has_onframe
            && clock.running
            && self.last_frame.elapsed() >= graphics::FRAME_INTERVAL
        {
            self.last_frame = Instant::now();
            let base = self.base_dir();
            if let Some(worker) = &mut self.worker
                && let Err(error) = worker.frame(clock, base)
            {
                self.failed(error);
            }
        }
        if self.smoke_test {
            if self.smoke_applied.is_some() {
                self.overlay_code = true;
            }
            if ready && !self.smoke_submitted {
                self.smoke_submitted = true;
                self.help.open(ctx);
                self.submit(format!(
                    "Out.gain=0;\n{}\nconsole.log('script worker ready');Difference(Sphere(0.9),Box(0.3,0.3,2)).render();",
                    include_str!("../examples/acid-dorian.js")
                ));
            }
            if self.started.elapsed() > Duration::from_secs(10) {
                self.smoke_failed.store(true, Ordering::Relaxed);
            }
            if self.smoke_failed.load(Ordering::Relaxed)
                || self
                    .smoke_applied
                    .is_some_and(|frame| self.rendered_frames.load(Ordering::Relaxed) >= frame + 3)
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        let polling = self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.ready() || worker.busy());
        if polling {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if clock.running {
            let mut delay = if self.world.scene.visible {
                graphics::FRAME_INTERVAL
            } else {
                Duration::from_millis(250)
            };
            if self.has_onframe {
                delay =
                    delay.min(graphics::FRAME_INTERVAL.saturating_sub(self.last_frame.elapsed()));
            }
            ctx.request_repaint_after(delay);
        }
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.smoke_test {
            return;
        }
        let session = Session {
            preload: self.preload.path.display().to_string(),
            editor_font: self.controls.font,
            source: self.source.clone(),
            path: self.file_path.clone(),
            volume: self.volume,
            overlay_code: self.overlay_code,
            dc_blocker: self.dc_blocker,
        };
        match serde_json::to_string(&session) {
            Ok(encoded) => storage.set_string("ribber.session", encoded),
            Err(error) => self.log(true, format!("Cannot save editor recovery data: {error}")),
        }
    }
    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_download_failures_do_not_reset_the_live_scene() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let initial = runtime.evaluate("Sphere().render();").unwrap();
        app.world = app
            .stage(&initial.graphics, ClockSnapshot::default())
            .unwrap();
        let directory = tempfile::tempdir().unwrap();
        app.downloads
            .enqueue(crate::remote_samples::Request {
                id: 0,
                ticket: 1,
                query: crate::remote_samples::Query::Url {
                    url: format!(
                        "https://example.invalid/{}.wav",
                        directory.path().file_name().unwrap().to_string_lossy()
                    ),
                },
            })
            .unwrap();
        app.downloads
            .start(crate::remote_samples::Approval::default());
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.downloads.active.is_some() {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| app.sample_consent(ui.ctx()));
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(app.world.scene.nodes.len(), 1);
        assert!(!app.console.entries.is_empty());
        assert!(app.worker.is_none());
    }

    #[test]
    fn native_video_runtime_errors_do_not_reset_the_live_session() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let initial = runtime.evaluate("Sphere().render();").unwrap();
        app.world = app
            .stage(&initial.graphics, ClockSnapshot::default())
            .unwrap();
        let bad = runtime
            .evaluate("use('p5');background(0);rect(0,0,10,10);draw=()=>rect(0,0,-1,1);")
            .unwrap();
        app.world = app.stage(&bad.graphics, ClockSnapshot::default()).unwrap();
        app.tick_graphics(ClockSnapshot::default());
        assert_eq!(app.world.scene.nodes.len(), 1);
        assert_eq!(app.world.scene.video.uniform.settings[1], 1.0);
        assert!(app.world.take_video_error().is_none());
    }

    fn app(ctx: &egui::Context) -> App {
        App {
            callback_logs: 0,
            controls: crate::controls::Controls::default(),
            preload: crate::preload::Preload::default(),
            downloads: crate::remote_samples::Downloads::default(),
            sample_approval: crate::remote_samples::Approval::default(),
            execution_timing: crate::controls::Timing::Immediate,
            scheduled: None,
            worker: None,
            executable: PathBuf::new(),
            audio: None,
            world: World::default(),
            source: "// live\nvar value = 1;".into(),
            file_path: String::new(),
            volume: 0.8,
            console: crate::console::Console::default(),
            started: Instant::now(),
            last_frame: Instant::now(),
            has_onframe: false,
            completing: false,
            help: HelpViewer::default(),
            highlighter: BackgroundHighlighter::new(ctx.clone()).unwrap(),
            overlay_code: false,
            dc_blocker: false,
            focus_editor: false,
            jump: None,
            selection_line: 1,
            rendered_frames: Arc::new(AtomicU32::new(0)),
            smoke_test: false,
            smoke_failed: Arc::new(AtomicBool::new(false)),
            smoke_submitted: false,
            smoke_applied: None,
        }
    }

    fn draw(
        ctx: &egui::Context,
        app: &mut App,
        events: Vec<egui::Event>,
        shortcut: bool,
    ) -> (egui::FullOutput, egui::Rect, (Option<String>, usize)) {
        let modifiers = events
            .iter()
            .find_map(|event| {
                if let egui::Event::Key { modifiers, .. } = event {
                    Some(*modifiers)
                } else {
                    None
                }
            })
            .unwrap_or_default();
        let mut checkbox = egui::Rect::NOTHING;
        let mut selection = (None, 1);
        let output = ctx.run_ui(
            egui::RawInput {
                events,
                modifiers,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::Panel::top("toolbar").show(ui, |ui| checkbox = app.overlay_toggle(ui).rect);
                selection = app.show_workspace(ui, 0.0, shortcut);
            },
        );
        (output, checkbox, selection)
    }

    fn click_checkbox(ctx: &egui::Context, app: &mut App) -> egui::FullOutput {
        let (_, rect, _) = draw(ctx, app, vec![], false);
        let pos = rect.center();
        draw(ctx, app, vec![egui::Event::PointerMoved(pos)], false);
        draw(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            false,
        );
        draw(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            false,
        )
        .0
    }

    fn selection(ctx: &egui::Context, start: usize, end: usize) {
        let id = egui::Id::new("ribber.source");
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(start),
                egui::text::CCursor::new(end),
            )));
        state.store(ctx, id);
        ctx.memory_mut(|memory| memory.request_focus(id));
    }

    fn scene_and_code(
        output: &egui::FullOutput,
        source: &str,
    ) -> (usize, egui::Rect, usize, egui::Rect) {
        let (scene_index, scene) = output
            .shapes
            .iter()
            .enumerate()
            .find_map(|(index, shape)| {
                if let egui::Shape::Callback(callback) = &shape.shape {
                    Some((index, callback.rect))
                } else {
                    None
                }
            })
            .expect("Graphics callback must be present");
        let (code_index, code) = output
            .shapes
            .iter()
            .enumerate()
            .find_map(|(index, shape)| {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.text() == source
                {
                    Some((index, text.galley.mesh_bounds.translate(text.pos.to_vec2())))
                } else {
                    None
                }
            })
            .expect("Editable code must be rendered");
        (scene_index, scene, code_index, code)
    }

    fn key_editor(
        ctx: &egui::Context,
        app: &mut App,
        key: egui::Key,
        modifiers: egui::Modifiers,
    ) -> (Option<crate::controls::Execution>, Option<String>, usize) {
        let mut result = (None, None, 1);
        let _ = ctx.run_ui(
            egui::RawInput {
                modifiers,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                events: vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |ui| {
                let eligible = !app.help.search_has_focus(ctx)
                    && ctx.memory(|memory| {
                        memory
                            .focused()
                            .is_none_or(|id| id == egui::Id::new("ribber.source"))
                    });
                let execution = crate::controls::shortcut(ctx, eligible, app.completing)
                    .and_then(|action| app.shortcut(ctx, action));
                let (source, line) = app.show_workspace(ui, 0.0, execution.is_some());
                result = (execution, source, line);
            },
        );
        result
    }

    #[test]
    fn editor_shortcuts_execute_the_selection_line_or_block_without_editing() {
        use crate::controls::{Scope, Timing};
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.source = "// café\ns=Sphere();\ns.radius=1;\n\nother=Box();".into();
        draw(&ctx, &mut app, vec![], false);
        let original = app.source.clone();
        for (modifiers, scope, timing, expected) in [
            (
                egui::Modifiers::CTRL,
                Scope::Line,
                Timing::Bar,
                "s=Sphere();",
            ),
            (
                egui::Modifiers::COMMAND,
                Scope::Line,
                Timing::Bar,
                "s=Sphere();",
            ),
            (
                egui::Modifiers::SHIFT,
                Scope::Line,
                Timing::Immediate,
                "s=Sphere();",
            ),
            (
                egui::Modifiers::ALT,
                Scope::Block,
                Timing::Bar,
                "// café\ns=Sphere();\ns.radius=1;",
            ),
            (
                egui::Modifiers::ALT | egui::Modifiers::SHIFT,
                Scope::Block,
                Timing::Immediate,
                "// café\ns=Sphere();\ns.radius=1;",
            ),
        ] {
            selection(&ctx, 10, 10);
            let (execution, source, line) = key_editor(&ctx, &mut app, egui::Key::Enter, modifiers);
            assert_eq!(
                execution,
                Some(crate::controls::Execution { scope, timing })
            );
            assert_eq!(source.as_deref(), Some(expected));
            assert_eq!(line, if scope == Scope::Block { 1 } else { 2 });
            assert_eq!(app.source, original);
        }
        selection(&ctx, 8, 18);
        assert_eq!(
            key_editor(&ctx, &mut app, egui::Key::Enter, egui::Modifiers::COMMAND)
                .1
                .as_deref(),
            Some("s=Sphere()")
        );
        app.help.open(&ctx);
        assert_eq!(
            key_editor(&ctx, &mut app, egui::Key::Enter, egui::Modifiers::COMMAND).0,
            None
        );
        assert_eq!(app.source, original);
    }

    #[test]
    fn automatic_completion_supports_keyboard_navigation_acceptance_and_editor_focus() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.source = "s=Synth();s".into();
        draw(&ctx, &mut app, vec![], false);
        let end = app.source.chars().count();
        selection(&ctx, end, end);
        draw(&ctx, &mut app, vec![egui::Event::Text(".".into())], false);
        assert!(app.completing);
        let suggestions = editor::suggestions(&app.source, app.source.chars().count());
        let expected = format!("{}{}", app.source, suggestions[1]);
        key_editor(&ctx, &mut app, egui::Key::ArrowDown, egui::Modifiers::NONE);
        assert_eq!(app.controls.suggestion, 1);
        key_editor(&ctx, &mut app, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(app.source, expected);
        assert!(!app.completing);
        assert!(ctx.memory(|memory| memory.has_focus(egui::Id::new("ribber.source"))));
        assert_eq!(app.world.scene.nodes.len(), 0);
    }

    #[test]
    fn graphics_wait_for_the_whole_evaluation_bar_and_run_remains_immediate() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        app.execution_timing = crate::controls::Timing::Bar;
        app.completed(Completion {
            program: runtime.evaluate("Sphere().render();").unwrap(),
            frame: false,
        });
        assert!(app.scheduled.is_some());
        app.apply_scheduled();
        assert_eq!(app.world.scene.nodes.len(), 0);
        app.started -= Duration::from_secs(3);
        app.apply_scheduled();
        assert!(app.scheduled.is_none());
        assert_eq!(app.world.scene.nodes.len(), 1);
        app.completed(Completion {
            program: runtime.evaluate("Box().render();").unwrap(),
            frame: false,
        });
        assert_eq!(
            app.world.scene.nodes[0].kind,
            crate::geometry::GeometryKind::Box
        );
        app.execution_timing = crate::controls::Timing::Bar;
        app.completed(Completion {
            program: runtime.evaluate("Sphere(2).render();").unwrap(),
            frame: false,
        });
        let source = app.source.clone();
        app.shortcut(&ctx, crate::controls::Shortcut::Clear);
        assert!(app.scheduled.is_none());
        assert!(app.world.scene.nodes.is_empty());
        assert_eq!(app.source, source);
    }

    #[test]
    fn visibility_background_and_font_controls_preserve_code_and_camera_ignores_help_focus() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let original = app.source.clone();
        app.shortcut(&ctx, crate::controls::Shortcut::Hide);
        assert!(app.controls.hidden);
        let (output, _, _) = draw(&ctx, &mut app, vec![], false);
        assert!(!output.shapes.iter().any(
            |shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()==original)
        ));
        app.shortcut(&ctx, crate::controls::Shortcut::Hide);
        app.shortcut(&ctx, crate::controls::Shortcut::Background);
        assert!(!app.controls.background);
        app.shortcut(&ctx, crate::controls::Shortcut::Font(1));
        assert_eq!(app.controls.font, 15.0);
        app.shortcut(&ctx, crate::controls::Shortcut::Camera);
        assert!(app.controls.camera);
        app.help.open(&ctx);
        let camera = app.world.scene.camera;
        app.camera_controls(&ctx);
        assert_eq!(app.world.scene.camera.position, camera.position);
        assert_eq!(app.source, original);
    }

    fn draw_console(
        ctx: &egui::Context,
        console: &crate::console::Console,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                for entry in &console.entries {
                    show_console_entry(ui, entry, &mut None);
                }
            },
        )
    }

    fn console_text(output: &egui::FullOutput) -> String {
        output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some(text.galley.text())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn console_groups_collapse_and_inspection_displays_both_value_sources() {
        use crate::console::{Console, Event, Inspection, Property};
        let ctx = egui::Context::default();
        let mut console = Console::default();
        console.apply(
            vec![
                Event::Message {
                    error: false,
                    text: "first message".into(),
                },
                Event::Message {
                    error: false,
                    text: "second message".into(),
                },
            ],
            1,
        );
        draw_console(&ctx, &console, vec![]);
        let output = draw_console(&ctx, &console, vec![]);
        assert!(!console_text(&output).contains("first message"));
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.text().starts_with("Executed code:")
                {
                    Some(
                        text.galley
                            .mesh_bounds
                            .translate(text.pos.to_vec2())
                            .center(),
                    )
                } else {
                    None
                }
            })
            .unwrap();
        draw_console(&ctx, &console, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            draw_console(
                &ctx,
                &console,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        let mut output = draw_console(&ctx, &console, vec![]);
        for _ in 0..20 {
            output = draw_console(&ctx, &console, vec![]);
        }
        assert!(console_text(&output).contains("first message"));
        console.clear();
        console.apply(
            vec![Event::Inspect(Inspection {
                request: 1,
                id: 0,
                effect: false,
                compatibility: crate::engine::Compatibility::Native,
                name: "Sine".into(),
                properties: vec![Property {
                    name: "gain".into(),
                    parameter: crate::engine::Parameter::Gain,
                    assigned: 0.6,
                }],
                methods: vec!["inspect".into()],
            })],
            1,
        );
        let mut snapshot = crate::inspection::Snapshot::default();
        snapshot.samples[0].request = 1;
        snapshot.samples[0].mask = crate::inspection::VALID | 1;
        snapshot.samples[0].values[0] = 0.8;
        console.samples(snapshot);
        draw_console(&ctx, &console, vec![]);
        let text = console_text(&draw_console(&ctx, &console, vec![]));
        for expected in [
            "JavaScript snapshot",
            "Native sample",
            "0.600000",
            "0.800000",
        ] {
            assert!(text.contains(expected), "{text}");
        }
    }

    #[test]
    fn console_clear_shortcut_preserves_editor_and_session_state() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        draw(&ctx, &mut app, vec![], false);
        let original = app.source.clone();
        let started = app.started;
        app.overlay_code = true;
        app.has_onframe = true;
        for modifiers in [egui::Modifiers::CTRL, egui::Modifiers::COMMAND] {
            app.console.log(false, "Keep audio running".into(), None);
            let _ = ctx.run_ui(
                egui::RawInput {
                    modifiers,
                    events: vec![egui::Event::Key {
                        key: egui::Key::Backslash,
                        physical_key: Some(egui::Key::Backslash),
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| {
                    assert!(clear_console_shortcut(&ctx));
                    assert!(!clear_console_shortcut(&ctx));
                    app.console.clear();
                    app.show_workspace(ui, 0.0, false);
                },
            );
            assert!(app.console.entries.is_empty());
            assert_eq!(app.source, original);
            assert_eq!(app.started, started);
            assert!(app.overlay_code && app.has_onframe);
        }
    }

    #[test]
    fn t20_live_graphics_sequences_keep_editing_in_split_and_overlay_modes() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.source="s=Sphere().texture('dots').render();s.radius.seq([.5,1],1/4);s.texture.scale.seq([2,20],1/4);".into();
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        for command in runtime.evaluate(&app.source).unwrap().graphics {
            app.world.apply_at(command, 0.0, 0.0).unwrap();
        }
        for (overlay, position, seconds, radius, scale) in
            [(false, 0.0, 0.0, 0.5, 2.0), (true, 0.25, 0.5, 1.0, 20.0)]
        {
            app.overlay_code = overlay;
            app.world.tick(position, seconds).unwrap();
            assert_eq!(app.world.scene.nodes[0].parameters[0], radius);
            assert_eq!(app.world.scene.textures[0].unwrap().scale, scale);
            draw(&ctx, &mut app, vec![], false);
            let (output, _, _) = draw(&ctx, &mut app, vec![], false);
            let (_, scene, _, code) = scene_and_code(&output, &app.source);
            assert_eq!(scene.contains_rect(code), overlay);
            let end = app.source.chars().count();
            selection(&ctx, end, end);
            let original = app.source.clone();
            draw(
                &ctx,
                &mut app,
                vec![egui::Event::Text(" // live".into())],
                false,
            );
            assert_eq!(app.source, format!("{original} // live"));
        }
    }

    #[test]
    fn checkbox_overlays_editable_code_and_preserves_typing_and_undo_when_switching() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        draw(&ctx, &mut app, vec![], false);
        let (output, _, _) = draw(&ctx, &mut app, vec![], false);
        let (_, scene, _, code) = scene_and_code(&output, &app.source);
        assert!(
            !scene.intersects(code),
            "Split view must keep code beside graphics"
        );
        let original = app.source.clone();
        let end = original.chars().count();
        selection(&ctx, end, end);
        let output = click_checkbox(&ctx, &mut app);
        assert!(app.overlay_code);
        let (scene_index, scene, code_index, code) = scene_and_code(&output, &app.source);
        assert!(
            scene.contains_rect(code),
            "Code must lie inside the graphics canvas"
        );
        assert!(
            code_index > scene_index,
            "Code must paint above the graphics"
        );
        assert!(ctx.memory(|memory| memory.has_focus(egui::Id::new("ribber.source"))));
        draw(
            &ctx,
            &mut app,
            vec![egui::Event::Text(" // edited".into())],
            false,
        );
        assert_eq!(app.source, format!("{original} // edited"));
        click_checkbox(&ctx, &mut app);
        assert!(!app.overlay_code);
        draw(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: Some(egui::Key::Z),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
            false,
        );
        assert_eq!(
            app.source, original,
            "Undo history must survive layout changes"
        );
    }

    #[test]
    fn selection_execution_and_line_mapping_survive_layout_changes() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        draw(&ctx, &mut app, vec![], false);
        selection(&ctx, 8, app.source.chars().count());
        for _ in 0..2 {
            click_checkbox(&ctx, &mut app);
            let (_, _, (code, line)) = draw(&ctx, &mut app, vec![], true);
            assert_eq!(code.as_deref(), Some("var value = 1;"));
            assert_eq!(line, 2);
        }
    }

    #[test]
    fn dc_blocker_checkbox_toggles_without_changing_editor_or_overlay() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let original = app.source.clone();
        let mut rect = egui::Rect::NOTHING;
        for enabled in [true, false] {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                rect = app.dc_blocker_toggle(ui).rect;
            });
            let pos = rect.center();
            for pressed in [true, false] {
                let _ = ctx.run_ui(
                    egui::RawInput {
                        events: vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| {
                        app.dc_blocker_toggle(ui);
                    },
                );
            }
            assert_eq!(app.dc_blocker, enabled);
            assert_eq!(app.source, original);
            assert!(!app.overlay_code);
        }
    }

    #[test]
    fn gui_settings_are_saved_and_older_sessions_remain_readable() {
        #[derive(Default)]
        struct Storage(Option<String>);
        impl eframe::Storage for Storage {
            fn get_string(&self, _key: &str) -> Option<String> {
                self.0.clone()
            }
            fn set_string(&mut self, key: &str, value: String) {
                assert_eq!(key, "ribber.session");
                self.0 = Some(value);
            }
            fn remove_string(&mut self, _key: &str) {
                self.0 = None;
            }
            fn flush(&mut self) {}
        }
        let previous: Session =
            serde_json::from_str(r#"{"source":"old code","path":"","volume":0.8}"#).unwrap();
        assert!(!previous.overlay_code);
        assert!(!previous.dc_blocker);
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.overlay_code = true;
        app.dc_blocker = true;
        app.controls.font = 19.0;
        app.preload.path = "preload.js".into();
        let mut storage = Storage::default();
        eframe::App::save(&mut app, &mut storage);
        let saved: Session = serde_json::from_str(storage.0.as_ref().unwrap()).unwrap();
        assert!(saved.overlay_code);
        assert!(saved.dc_blocker);
        assert_eq!(saved.source, app.source);
        assert_eq!(saved.editor_font, 19.0);
        assert_eq!(saved.preload, "preload.js");
    }
}
