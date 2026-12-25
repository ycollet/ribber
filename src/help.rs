use std::cmp::Reverse;

use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

const SEARCH_ID: &str = "ribber.help.search";

struct Section {
    title: &'static str,
    body: &'static str,
    title_lower: String,
    text_lower: String,
}

impl Section {
    fn new(title: &'static str, body: &'static str) -> Self {
        Self {
            title,
            body,
            title_lower: title.to_lowercase(),
            text_lower: format!("{title}\n{body}").to_lowercase(),
        }
    }
}

pub struct HelpViewer {
    open: bool,
    focus_search: bool,
    query: String,
    selected: usize,
    sections: Vec<Section>,
    markdown_cache: CommonMarkCache,
    document_links: Vec<(&'static str, usize)>,
}

impl Default for HelpViewer {
    fn default() -> Self {
        let mut viewer = Self::new(include_str!("../DOCUMENTATION.md"));
        viewer.document_links.push(("DOCUMENTATION.md", 0));
        viewer.markdown_cache.add_link_hook("DOCUMENTATION.md");
        for (index, section) in viewer.sections.iter().enumerate() {
            if section.title == "Run" {
                viewer.document_links.push(("DOCUMENTATION.md#run", index));
                viewer.markdown_cache.add_link_hook("DOCUMENTATION.md#run");
            }
        }
        for (path, title, body) in [
            ("README.md", "Quick start", include_str!("../README.md")),
            ("LICENSE", "MIT license", include_str!("../LICENSE")),
            (
                "compatibility/upstream.toml",
                "Upstream reference",
                concat!(
                    "```toml\n",
                    include_str!("../compatibility/upstream.toml"),
                    "\n```"
                ),
            ),
            (
                ".github/workflows/build.yml",
                "Build workflow",
                concat!(
                    "```yaml\n",
                    include_str!("../.github/workflows/build.yml"),
                    "\n```"
                ),
            ),
        ] {
            viewer.document_links.push((path, viewer.sections.len()));
            viewer.sections.push(Section::new(title, body));
            viewer.markdown_cache.add_link_hook(path);
        }
        viewer
    }
}

impl HelpViewer {
    fn new(document: &'static str) -> Self {
        let sections = document
            .split("\n## ")
            .map(|text| {
                let (title, body) = text.split_once('\n').unwrap_or((text, ""));
                let title = title.trim_start_matches("# ").trim();
                Section::new(title, body.trim())
            })
            .collect();
        Self {
            open: false,
            focus_search: false,
            query: String::new(),
            selected: 0,
            sections,
            markdown_cache: CommonMarkCache::default(),
            document_links: Vec::new(),
        }
    }

    pub fn open(&mut self, ctx: &egui::Context) {
        self.open = true;
        self.focus_search = true;
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::new(SEARCH_ID)));
    }

    pub fn handle_shortcut(&mut self, ctx: &egui::Context) -> bool {
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.open(ctx);
            true
        } else {
            false
        }
    }

    pub fn search_has_focus(&self, ctx: &egui::Context) -> bool {
        self.open && ctx.memory(|memory| memory.has_focus(egui::Id::new(SEARCH_ID)))
    }

    fn matches(&self) -> Vec<usize> {
        let query = self.query.to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        let mut matches: Vec<_> = self
            .sections
            .iter()
            .enumerate()
            .filter(|(_, section)| terms.iter().all(|term| section.text_lower.contains(term)))
            .map(|(index, _)| index)
            .collect();
        matches.sort_by_key(|&index| {
            Reverse(
                terms
                    .iter()
                    .filter(|term| self.sections[index].title_lower.contains(**term))
                    .count(),
            )
        });
        matches
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Ribber help")
            .id(egui::Id::new("ribber.help.window"))
            .open(&mut open)
            .collapsible(false)
            .default_size([760.0, 560.0])
            .min_size([460.0, 280.0])
            .show(ctx, |ui| {
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .id(egui::Id::new(SEARCH_ID))
                        .hint_text("Search help topics and contents...")
                        .char_limit(256)
                        .desired_width(f32::INFINITY),
                );
                if self.focus_search {
                    search.request_focus();
                    ctx.move_to_top(ui.layer_id());
                    self.focus_search = false;
                }
                let matches = self.matches();
                let Some(&first) = matches.first() else {
                    ui.label("No matching help topics. Try fewer or different words.");
                    ui.allocate_space(ui.available_size());
                    return;
                };
                if search.changed() || !matches.contains(&self.selected) {
                    self.selected = first;
                }
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("ribber.help.topics")
                        .selected_text(self.sections[self.selected].title)
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for &index in &matches {
                                ui.selectable_value(
                                    &mut self.selected,
                                    index,
                                    self.sections[index].title,
                                );
                            }
                        });
                    ui.label(format!("{} matching topics", matches.len()));
                });
                ui.separator();
                let section = &self.sections[self.selected];
                egui::ScrollArea::vertical()
                    .id_salt(("ribber.help.body", self.selected))
                    .auto_shrink([false; 2])
                    .max_height(ui.available_height().max(160.0))
                    .show(ui, |ui| {
                        ui.heading(section.title);
                        show_body(ui, &mut self.markdown_cache, section.body);
                    });
            });
        self.open = open;
        for &(path, index) in &self.document_links {
            if self.markdown_cache.get_link_hook(path) == Some(true) {
                self.query.clear();
                self.selected = index;
                break;
            }
        }
    }
}

fn show_body(ui: &mut egui::Ui, cache: &mut CommonMarkCache, body: &str) {
    ui.style_mut().url_in_tooltip = true;
    CommonMarkViewer::new().show(ui, cache, body);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered_text(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
        fn collect(shape: &egui::Shape, text: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(label) => text.push((
                    label.galley.text().to_owned(),
                    label.galley.mesh_bounds.translate(label.pos.to_vec2()),
                )),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect(shape, text);
                    }
                }
                _ => {}
            }
        }
        let mut text = Vec::new();
        for shape in &output.shapes {
            collect(&shape.shape, &mut text);
        }
        text
    }

    #[test]
    fn markdown_renders_inline_formatting_tables_and_fenced_code() {
        let ctx = egui::Context::default();
        let mut cache = CommonMarkCache::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                show_body(ui, &mut cache, "**Strong** and *emphasis* with `inline()` and [documentation](https://example.org).\n\n| Name | Value |\n| --- | --- |\n| Synth | 16 |\n\n- List entry\n\n```javascript\nvar value = 42;\n```");
            });
        });
        let labels = rendered_text(&output);
        let text = labels
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for expected in [
            "Strong",
            "emphasis",
            "inline()",
            "documentation",
            "List entry",
            "var value = 42;",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        for marker in [
            "**Strong**",
            "*emphasis*",
            "`inline()`",
            "[documentation](",
            "```",
            "| --- |",
        ] {
            assert!(!text.contains(marker), "{text}");
        }
        for cell in ["Name", "Value", "Synth", "16"] {
            assert!(labels.iter().any(|(text, _)| text == cell), "{labels:?}");
        }
    }

    #[test]
    fn relative_links_open_embedded_documents() {
        for (topic, link, destination, expected) in [
            (
                "License",
                "MIT licensed",
                "MIT license",
                "Permission is hereby granted",
            ),
            (
                "Quick start",
                "native build prerequisites",
                "Run",
                "sudo apt-get install",
            ),
        ] {
            let ctx = egui::Context::default();
            let mut viewer = HelpViewer::default();
            viewer.open(&ctx);
            viewer.selected = viewer
                .sections
                .iter()
                .position(|section| section.title == topic)
                .unwrap();
            let mut draw = |events| {
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1000.0, 800.0),
                        )),
                        ..Default::default()
                    },
                    |ui| viewer.show(ui.ctx()),
                )
            };
            draw(vec![]);
            let output = draw(vec![]);
            let pos = rendered_text(&output)
                .into_iter()
                .find(|(text, _)| text == link)
                .expect("document hyperlink should be rendered")
                .1
                .center();
            draw(vec![egui::Event::PointerMoved(pos)]);
            draw(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }]);
            let output = draw(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            assert!(
                !output
                    .platform_output
                    .commands
                    .iter()
                    .any(|command| { matches!(command, egui::OutputCommand::OpenUrl(_)) })
            );
            assert_eq!(viewer.sections[viewer.selected].title, destination);
            assert!(viewer.sections[viewer.selected].body.contains(expected));
        }
    }

    #[test]
    fn default_help_search_includes_the_detailed_documentation() {
        let mut viewer = HelpViewer::default();
        for (query, topic) in [
            ("sampler trigger", "Audio and patterns"),
            ("onframe quality", "Graphics and animation"),
            ("--seconds --output", "Headless validation and recording"),
            ("brace prerequisites", "Native tutorial guidance"),
        ] {
            viewer.query = query.into();
            assert!(
                viewer
                    .matches()
                    .iter()
                    .any(|&index| viewer.sections[index].title == topic),
                "{query}"
            );
        }
    }

    fn frame(
        ctx: &egui::Context,
        viewer: &mut HelpViewer,
        events: Vec<egui::Event>,
        focus_editor: bool,
    ) {
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                viewer.handle_shortcut(ui.ctx());
                egui::CentralPanel::default().show(ui, |ui| {
                    let mut source = String::from("Synth()");
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut source).id(egui::Id::new("test.editor")),
                    );
                    if focus_editor {
                        response.request_focus();
                    }
                });
                viewer.show(ui.ctx());
            },
        );
    }

    fn f1() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::F1,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn f1_opens_help_and_focuses_search_even_when_help_is_already_open() {
        let ctx = egui::Context::default();
        let mut viewer = HelpViewer::default();
        frame(&ctx, &mut viewer, vec![], true);
        frame(&ctx, &mut viewer, vec![f1()], false);
        assert!(viewer.open);
        assert!(viewer.search_has_focus(&ctx));
        frame(
            &ctx,
            &mut viewer,
            vec![egui::Event::Text("sampler".into())],
            false,
        );
        assert_eq!(viewer.query, "sampler");
        frame(&ctx, &mut viewer, vec![], true);
        assert!(!viewer.search_has_focus(&ctx));
        frame(&ctx, &mut viewer, vec![f1()], false);
        assert!(viewer.search_has_focus(&ctx));
        assert_eq!(viewer.query, "sampler");
    }

    #[test]
    fn toolbar_open_and_reopen_focus_search() {
        let ctx = egui::Context::default();
        let mut viewer = HelpViewer::default();
        viewer.open(&ctx);
        frame(&ctx, &mut viewer, vec![], false);
        assert!(viewer.search_has_focus(&ctx));
        viewer.open = false;
        frame(&ctx, &mut viewer, vec![], true);
        viewer.open(&ctx);
        frame(&ctx, &mut viewer, vec![], false);
        assert!(viewer.search_has_focus(&ctx));
    }

    #[test]
    fn window_resizes_vertically_with_short_topics_and_no_matches() {
        let ctx = egui::Context::default();
        let mut viewer = HelpViewer::new("# Brief\nShort help.");
        viewer.open(&ctx);
        let window_id = egui::Id::new("ribber.help.window");
        for query in ["", "missing"] {
            viewer.query = query.into();
            for _ in 0..3 {
                frame(&ctx, &mut viewer, vec![], false);
            }
            for delta in [80.0, -80.0] {
                let before = ctx.memory(|memory| memory.area_rect(window_id).unwrap());
                let start = egui::pos2(before.center().x, before.bottom());
                let end = start + egui::vec2(0.0, delta);
                for events in [
                    vec![egui::Event::PointerMoved(start)],
                    vec![egui::Event::PointerButton {
                        pos: start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    vec![egui::Event::PointerMoved(end)],
                    vec![egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    vec![],
                    vec![],
                ] {
                    frame(&ctx, &mut viewer, events, false);
                }
                let after = ctx.memory(|memory| memory.area_rect(window_id).unwrap());
                assert!(
                    (after.height() - before.height() - delta).abs() < 4.0,
                    "query={query:?}, delta={delta}, before={before:?}, after={after:?}"
                );
            }
        }
    }

    #[test]
    fn search_matches_all_words_in_titles_and_contents_and_prioritizes_titles() {
        let mut viewer = HelpViewer::new(
            "# Guide\nAudio and graphics.\n\n## Audio\nDelay effects.\n\n## Graphics\nCamera controls.",
        );
        viewer.query = " AuDiO  DELAY ".into();
        assert_eq!(viewer.matches(), vec![1]);
        viewer.query = "audio".into();
        assert_eq!(viewer.matches(), vec![1, 0]);
        viewer.query = "missing".into();
        assert!(viewer.matches().is_empty());
        viewer.query.clear();
        assert_eq!(viewer.matches(), vec![0, 1, 2]);
    }
}
