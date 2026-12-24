use std::{
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::scripting::{Program, Runtime, ScriptCommand};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct ClockSnapshot {
    pub seconds: f64,
    pub position: f64,
    pub bpm: f64,
    pub volume: f64,
    pub running: bool,
    pub sample_rate: u32,
    #[serde(default)]
    pub analysis: Option<crate::analysis::Snapshot>,
}

impl Default for ClockSnapshot {
    fn default() -> Self {
        Self {
            seconds: 0.0,
            position: 0.0,
            bpm: 120.0,
            volume: 0.8,
            running: true,
            sample_rate: 48_000,
            analysis: None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Action {
    Evaluate {
        source: String,
        clock: Option<ClockSnapshot>,
    },
    Frame {
        clock: ClockSnapshot,
    },
}

#[derive(Deserialize, Serialize)]
struct Request {
    id: u64,
    action: Action,
    base_dir: PathBuf,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Response {
    Ready,
    Result {
        id: u64,
        commands: Vec<ScriptCommand>,
        has_onframe: bool,
        base_dir: PathBuf,
        error: Option<String>,
        frame: bool,
    },
}

pub struct Completion {
    pub program: Program,
    pub frame: bool,
}
enum Event {
    Ready,
    Complete {
        id: u64,
        result: Result<Box<Completion>, String>,
    },
    Failed(String),
}

pub struct Worker {
    child: Child,
    requests: Option<SyncSender<Request>>,
    events: Receiver<Event>,
    threads: Vec<JoinHandle<()>>,
    ready: bool,
    pending: Option<(u64, Instant)>,
    next_id: u64,
    created: Instant,
    timeout: Duration,
}

impl Worker {
    pub fn spawn(executable: &Path) -> Result<Self, String> {
        let mut child = Command::new(executable)
            .arg("--script-worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|error| format!("Cannot start JavaScript worker: {error}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or("JavaScript worker has no input pipe")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("JavaScript worker has no output pipe")?;
        let (request_tx, request_rx) = sync_channel::<Request>(1);
        let (event_tx, event_rx) = sync_channel(4);
        let writer_events = event_tx.clone();
        let writer = thread::spawn(move || {
            let mut output = BufWriter::new(stdin);
            while let Ok(request) = request_rx.recv() {
                let result = serde_json::to_writer(&mut output, &request)
                    .map_err(|error| format!("Cannot serialize worker request: {error}"))
                    .and_then(|()| {
                        output
                            .write_all(b"\n")
                            .and_then(|()| output.flush())
                            .map_err(|error| format!("Cannot write to JavaScript worker: {error}"))
                    });
                if let Err(error) = result {
                    if writer_events.send(Event::Failed(error)).is_err() {
                        return;
                    }
                    return;
                }
            }
        });
        let reader = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let event = match line {
                    Ok(line) if line.len() <= 2 * 1024 * 1024 => match serde_json::from_str::<
                        Response,
                    >(&line)
                    {
                        Ok(Response::Ready) => Event::Ready,
                        Ok(Response::Result {
                            id,
                            commands,
                            has_onframe,
                            base_dir,
                            error,
                            frame,
                        }) => {
                            let result = match error {
                                Some(error) => Err(error),
                                None => Program::from_commands(commands, &base_dir, has_onframe)
                                    .map(|program| Box::new(Completion { program, frame })),
                            };
                            Event::Complete { id, result }
                        }
                        Err(error) => {
                            Event::Failed(format!("Invalid JavaScript worker response: {error}"))
                        }
                    },
                    Ok(_) => Event::Failed("JavaScript worker response exceeds 2 MiB".into()),
                    Err(error) => {
                        Event::Failed(format!("Cannot read JavaScript worker output: {error}"))
                    }
                };
                if event_tx.send(event).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            child,
            requests: Some(request_tx),
            events: event_rx,
            threads: vec![writer, reader],
            ready: false,
            pending: None,
            next_id: 0,
            created: Instant::now(),
            timeout: Duration::from_secs(2),
        })
    }
    pub fn ready(&self) -> bool {
        self.ready
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn submit(&mut self, source: String, base_dir: PathBuf) -> Result<(), String> {
        if source.len() > 64 * 1024 {
            return Err("Scripts must be at most 64 KiB".into());
        }
        self.request(
            Action::Evaluate {
                source,
                clock: None,
            },
            base_dir,
        )
    }
    pub fn submit_with_clock(
        &mut self,
        source: String,
        base_dir: PathBuf,
        clock: ClockSnapshot,
    ) -> Result<(), String> {
        if source.len() > 64 * 1024 {
            return Err("Scripts must be at most 64 KiB".into());
        }
        self.request(
            Action::Evaluate {
                source,
                clock: Some(clock),
            },
            base_dir,
        )
    }
    pub fn frame(&mut self, clock: ClockSnapshot, base_dir: PathBuf) -> Result<(), String> {
        self.request(Action::Frame { clock }, base_dir)
    }
    fn request(&mut self, action: Action, base_dir: PathBuf) -> Result<(), String> {
        if !self.ready {
            return Err("JavaScript worker is not ready".into());
        }
        if self.busy() {
            return Err("JavaScript is busy; Stop cancels the current evaluation".into());
        }
        let id = self.next_id;
        self.next_id += 1;
        self.requests
            .as_ref()
            .ok_or("JavaScript worker was cancelled")?
            .try_send(Request {
                id,
                action,
                base_dir,
            })
            .map_err(|error| format!("Cannot submit JavaScript: {error}"))?;
        self.pending = Some((id, Instant::now()));
        Ok(())
    }
    pub fn poll(&mut self) -> Result<Option<Completion>, String> {
        for _ in 0..4 {
            match self.events.try_recv() {
                Ok(Event::Ready) => self.ready = true,
                Ok(Event::Complete { id, result }) => {
                    if self.pending.as_ref().is_none_or(|pending| pending.0 != id) {
                        return Err("JavaScript worker returned an unexpected job".into());
                    }
                    self.pending = None;
                    return result.map(|completion| Some(*completion));
                }
                Ok(Event::Failed(error)) => return Err(error),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    return Err("JavaScript worker event channel closed".into());
                }
            }
        }
        if let Some(status) = self
            .child
            .try_wait()
            .map_err(|error| format!("Cannot inspect JavaScript worker: {error}"))?
        {
            return Err(format!("JavaScript worker exited unexpectedly: {status}"));
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.1.elapsed() > self.timeout)
            || (!self.ready && self.created.elapsed() > self.timeout)
        {
            self.cancel()?;
            return Err("JavaScript exceeded its 2-second deadline; evaluation cancelled".into());
        }
        Ok(None)
    }
    pub fn cancel(&mut self) -> Result<(), String> {
        self.requests.take();
        self.ready = false;
        self.pending = None;
        if self
            .child
            .try_wait()
            .map_err(|error| format!("Cannot inspect JavaScript worker: {error}"))?
            .is_none()
            && let Err(error) = self.child.kill()
            && self
                .child
                .try_wait()
                .map_err(|error| format!("Cannot inspect cancelled worker: {error}"))?
                .is_none()
        {
            return Err(format!("Cannot cancel JavaScript worker: {error}"));
        }
        self.child
            .wait()
            .map_err(|error| format!("Cannot reap JavaScript worker: {error}"))?;
        Ok(())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Err(error) = self.cancel() {
            eprintln!("{error}");
        }
        // File decoding may still be finishing; never wait for filesystem I/O on the UI thread.
        for handle in self.threads.drain(..) {
            if handle.is_finished()
                && let Err(error) = handle.join()
            {
                eprintln!("JavaScript IPC thread failed: {error:?}");
            }
        }
    }
}

fn respond(writer: &mut impl Write, response: &Response) -> Result<(), String> {
    let encoded = serde_json::to_vec(response)
        .map_err(|error| format!("Cannot serialize JavaScript response: {error}"))?;
    if encoded.len() > 2 * 1024 * 1024 {
        return Err("JavaScript response exceeds 2 MiB".into());
    }
    writer
        .write_all(&encoded)
        .and_then(|()| writer.write_all(b"\n"))
        .and_then(|()| writer.flush())
        .map_err(|error| format!("Cannot send JavaScript response: {error}"))
}

pub fn serve() -> Result<(), String> {
    run_engine_thread(|| {
        serve_requests(
            std::io::stdin().lock(),
            &mut BufWriter::new(std::io::stdout().lock()),
        )
    })
}

fn run_engine_thread(
    run: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    thread::Builder::new()
        .name("ribber-javascript".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(run)
        .map_err(|error| format!("Cannot start JavaScript engine thread: {error}"))?
        .join()
        .map_err(|error| format!("JavaScript engine thread failed: {error:?}"))?
}

fn serve_requests(reader: impl BufRead, writer: &mut impl Write) -> Result<(), String> {
    let mut runtime = Runtime::new()?;
    respond(writer, &Response::Ready)?;
    for line in reader.lines() {
        let line = line.map_err(|error| format!("Cannot read JavaScript request: {error}"))?;
        if line.len() > 512 * 1024 {
            return Err("JavaScript request exceeds 512 KiB".into());
        }
        let request: Request = serde_json::from_str(&line)
            .map_err(|error| format!("Invalid JavaScript request: {error}"))?;
        let frame = matches!(&request.action, Action::Frame { .. });
        runtime.set_base_dir(request.base_dir.clone());
        let result = match request.action {
            Action::Evaluate { source, clock } => {
                if let Some(clock) = clock {
                    runtime.set_sample_rate(clock.sample_rate)?;
                    runtime.set_analysis_snapshot(clock.analysis)?;
                    runtime.sync_clock(
                        clock.seconds,
                        clock.position,
                        clock.bpm,
                        clock.volume,
                        clock.running,
                    )?;
                }
                runtime.evaluate_raw(&source)
            }
            Action::Frame { clock } => {
                runtime.set_sample_rate(clock.sample_rate)?;
                runtime.set_analysis_snapshot(clock.analysis)?;
                runtime.frame(
                    clock.seconds,
                    clock.position,
                    clock.bpm,
                    clock.volume,
                    clock.running,
                )
            }
        };
        let (commands, has_onframe, error) = match result {
            Ok((commands, has_onframe)) => (commands, has_onframe, None),
            Err(error) => (Vec::new(), false, Some(error)),
        };
        respond(
            writer,
            &Response::Result {
                id: request.id,
                commands,
                has_onframe,
                base_dir: request.base_dir,
                error,
                frame,
            },
        )?;
    }
    Ok(())
}

pub fn evaluate(executable: &Path, source: String, base_dir: PathBuf) -> Result<Program, String> {
    let mut worker = Worker::spawn(executable)?;
    while !worker.ready() {
        worker.poll()?;
        thread::sleep(Duration::from_millis(2));
    }
    worker.submit(source, base_dir)?;
    loop {
        if let Some(completion) = worker.poll()? {
            return Ok(completion.program);
        }
        thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_requests_work_from_a_small_main_thread_stack() {
        thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(|| {
                run_engine_thread(|| {
                    let sources = [
                        include_str!("../examples/demo.js"),
                        "Synth().note.seq([],1/4);",
                    ];
                    let mut input = Vec::new();
                    for (id, source) in sources.iter().enumerate() {
                        serde_json::to_writer(
                            &mut input,
                            &Request {
                                id: id as u64,
                                action: Action::Evaluate {
                                    source: (*source).into(),
                                    clock: None,
                                },
                                base_dir: PathBuf::from("."),
                            },
                        )
                        .unwrap();
                        input.push(b'\n');
                    }
                    let mut output = Vec::new();
                    serve_requests(std::io::Cursor::new(input), &mut output)?;
                    let responses: Vec<Response> = output
                        .split(|byte| *byte == b'\n')
                        .filter(|line| !line.is_empty())
                        .map(|line| serde_json::from_slice(line).unwrap())
                        .collect();
                    assert!(matches!(responses[0], Response::Ready));
                    match &responses[1] {
                        Response::Result {
                            commands, error, ..
                        } => {
                            assert!(error.is_none(), "{error:?}");
                            assert!(!commands.is_empty());
                        }
                        _ => panic!("Expected script result"),
                    }
                    match &responses[2] {
                        Response::Result {
                            commands, error, ..
                        } => {
                            assert!(commands.is_empty());
                            assert!(error.as_ref().unwrap().contains("patterns must contain"));
                        }
                        _ => panic!("Expected validation error"),
                    }
                    Ok(())
                })
                .unwrap();
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
