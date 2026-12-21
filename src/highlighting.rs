use std::{
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
};

use eframe::egui::{self, text::LayoutJob};
use egui_extras::syntax_highlighting::{CodeTheme, highlight};

struct Request {
    revision: u64,
    source: String,
    style: Arc<egui::Style>,
    theme: CodeTheme,
}

#[derive(Default)]
struct State {
    pending: Option<Request>,
    completed: Option<(u64, LayoutJob)>,
    stopping: bool,
}

struct Key {
    source: String,
    theme: CodeTheme,
    font: egui::FontId,
}

pub struct BackgroundHighlighter {
    shared: Arc<(Mutex<State>, Condvar)>,
    thread: Option<JoinHandle<()>>,
    revision: u64,
    key: Option<Key>,
    job: Option<LayoutJob>,
    error: Option<String>,
}

impl BackgroundHighlighter {
    pub fn new(repaint: egui::Context) -> Result<Self, String> {
        let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let worker = shared.clone();
        let thread = thread::Builder::new()
            .name("ribber-highlighting".into())
            .spawn(move || {
                // Highlighting locks egui memory; never use the UI's context here.
                let ctx = egui::Context::default();
                loop {
                    let request = {
                        let (lock, wake) = &*worker;
                        let mut state = lock.lock().expect("Highlighting state is not poisoned");
                        while state.pending.is_none() && !state.stopping {
                            state = wake
                                .wait(state)
                                .expect("Highlighting state is not poisoned");
                        }
                        if state.stopping {
                            return;
                        }
                        state
                            .pending
                            .take()
                            .expect("A highlighting request is queued")
                    };
                    let mut job = None;
                    let _ = ctx.run_ui(Default::default(), |ui| {
                        job = Some(highlight(
                            ui.ctx(),
                            &request.style,
                            &request.theme,
                            &request.source,
                            "js",
                        ));
                    });
                    let mut state = worker.0.lock().expect("Highlighting state is not poisoned");
                    if state.stopping {
                        return;
                    }
                    state.completed = Some((
                        request.revision,
                        job.expect("Highlighting produces a layout job"),
                    ));
                    drop(state);
                    repaint.request_repaint();
                }
            })
            .map_err(|error| format!("Cannot start syntax highlighting: {error}"))?;
        Ok(Self {
            shared,
            thread: Some(thread),
            revision: 0,
            key: None,
            job: None,
            error: None,
        })
    }

    pub fn poll(&mut self) {
        if self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            self.error = Some("Syntax highlighting worker stopped; restart Ribber.".into());
        }
        let completed = self
            .shared
            .0
            .lock()
            .expect("Highlighting state is not poisoned")
            .completed
            .take();
        if let Some((revision, job)) = completed
            && revision == self.revision
        {
            self.job = Some(job);
        }
    }

    pub fn status(&self) -> Option<&str> {
        if let Some(error) = &self.error {
            Some(error)
        } else if self
            .key
            .as_ref()
            .is_some_and(|key| key.source.len() > 64 * 1024)
        {
            Some("Syntax highlighting paused: script exceeds 64 KiB.")
        } else if self.key.is_some() && self.job.is_none() {
            Some("Highlighting...")
        } else {
            None
        }
    }

    pub fn layout(
        &mut self,
        style: Arc<egui::Style>,
        theme: &CodeTheme,
        source: &str,
    ) -> LayoutJob {
        let font = style
            .override_font_id
            .clone()
            .unwrap_or_else(|| egui::TextStyle::Monospace.resolve(&style));
        if self
            .key
            .as_ref()
            .is_none_or(|key| key.source != source || key.theme != *theme || key.font != font)
        {
            self.revision += 1;
            self.key = Some(Key {
                source: source.to_owned(),
                theme: theme.clone(),
                font: font.clone(),
            });
            self.job = None;
            let (lock, wake) = &*self.shared;
            let mut state = lock.lock().expect("Highlighting state is not poisoned");
            state.pending = (source.len() <= 64 * 1024 && self.error.is_none()).then(|| Request {
                revision: self.revision,
                source: source.to_owned(),
                style: style.clone(),
                theme: theme.clone(),
            });
            wake.notify_one();
        }

        self.poll();
        self.job.clone().unwrap_or_else(|| {
            LayoutJob::simple(
                source.to_owned(),
                font,
                style.visuals.text_color(),
                f32::INFINITY,
            )
        })
    }
}

impl Drop for BackgroundHighlighter {
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        {
            let mut state = lock.lock().expect("Highlighting state is not poisoned");
            state.stopping = true;
            state.pending = None;
        }
        wake.notify_one();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            eprintln!("Syntax highlighting worker panicked.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn without_worker() -> BackgroundHighlighter {
        BackgroundHighlighter {
            shared: Arc::new((Mutex::new(State::default()), Condvar::new())),
            thread: None,
            revision: 0,
            key: None,
            job: None,
            error: None,
        }
    }

    #[test]
    fn edits_render_immediately_replace_pending_work_and_ignore_stale_results() {
        let mut highlighter = without_worker();
        let style = Arc::new(egui::Style::default());
        let theme = CodeTheme::from_style(&style);
        let source = "// background\n".repeat(4096);
        let job = highlighter.layout(style.clone(), &theme, &source);
        assert_eq!(job.text, source);
        assert_eq!(job.sections.len(), 1, "First paint must not run syntect");
        let old_revision = highlighter.revision;
        let next = "var caf\u{e9} = 2; // latest";
        highlighter.shared.0.lock().unwrap().completed = Some((old_revision, job));
        let job = highlighter.layout(style.clone(), &theme, next);
        assert_eq!(job.text, next);
        assert!(highlighter.job.is_none());
        let state = highlighter.shared.0.lock().unwrap();
        assert_eq!(state.pending.as_ref().unwrap().source, next);
        assert_eq!(
            state.pending.as_ref().unwrap().revision,
            highlighter.revision
        );
        drop(state);
        let too_large = "x".repeat(64 * 1024 + 1);
        assert_eq!(
            highlighter.layout(style, &theme, &too_large).text,
            too_large
        );
        assert!(highlighter.shared.0.lock().unwrap().pending.is_none());
        assert!(highlighter.status().unwrap().contains("exceeds 64 KiB"));
    }

    #[test]
    fn background_output_matches_syntect_and_refreshes_source_and_theme() {
        let ctx = egui::Context::default();
        let mut highlighter = BackgroundHighlighter::new(ctx.clone()).unwrap();
        let style = ctx.style_of(egui::Theme::Dark);
        for (source, theme) in [
            (
                "var caf\u{e9} = 'hello';\n// comment",
                CodeTheme::dark(12.0),
            ),
            ("Synth().note(2);", CodeTheme::light(16.0)),
        ] {
            highlighter.layout(style.clone(), &theme, source);
            let deadline = Instant::now() + Duration::from_secs(5);
            while highlighter.job.is_none() {
                assert!(
                    Instant::now() < deadline,
                    "Background highlighting timed out"
                );
                thread::sleep(Duration::from_millis(1));
                highlighter.poll();
            }
            let actual = highlighter.layout(style.clone(), &theme, source);
            let expected = highlight(&ctx, &style, &theme, source, "js");
            assert_eq!(actual, expected);
            assert!(highlighter.status().is_none());
        }
    }
}
