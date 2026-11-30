//! Temporary, real-renderer evidence for gpui-kit issue #4217.
//! Run the same fixture against the unchanged and patched Base source.

use std::{ops::Range, path::Path, rc::Rc, sync::Arc};

use gpui::{
    AppContext, Context, Entity, HeadlessAppContext, HighlightStyle, Hsla, IntoElement,
    ParentElement, Render, SharedString, Styled, Window, div, px, relative, rgb, size,
};
use gpui_base::input::{
    Diagnostic, DiagnosticColors, DiagnosticSeverity, DiagnosticTag, Editor, EditorState,
    FoldRange, HighlightStyleResolver, InputEdit, InputEditorStyle, InputHighlighter, Position,
    Rope,
};

const SOURCE: &str = "\
let ordinary_code = 0;  // No diagnostic\n\
let normal_hint = 1;    // Untagged Hint\n\
let unused_value = 2;   // Unnecessary Hint\n\
legacy_call();         // Deprecated Hint\n\
old_api();             // Deprecated Warning\n\
let old_unused = 3;     // Both tags, Hint\n\
let overlapped = 4;     // Three overlapping Unnecessary hints\n\
missing_value();       // Untagged Error";

/// Fixture-owned theme values. Base receives these through its normal seam.
#[derive(Clone, Copy)]
struct Palette {
    background: Hsla,
    foreground: Hsla,
    muted: Hsla,
    border: Hsla,
    keyword: Hsla,
    function: Hsla,
    number: Hsla,
    error: Hsla,
    warning: Hsla,
    hint: Hsla,
}

impl Palette {
    fn new(dark: bool) -> Self {
        let colors = if dark {
            [
                0x1e1e1e, 0xd4d4d4, 0x8b949e, 0x404040, 0xc586c0, 0xdcdcaa, 0xb5cea8, 0xf14c4c,
                0xcca700, 0x75beff,
            ]
        } else {
            [
                0xffffff, 0x24292f, 0x6e7781, 0xd0d7de, 0xaf00db, 0x795e26, 0x098658, 0xe51400,
                0xbf8803, 0x006ab1,
            ]
        };
        let [
            background,
            foreground,
            muted,
            border,
            keyword,
            function,
            number,
            error,
            warning,
            hint,
        ] = colors.map(|value| rgb(value).into());
        Self {
            background,
            foreground,
            muted,
            border,
            keyword,
            function,
            number,
            error,
            warning,
            hint,
        }
    }

    fn editor_style(self) -> InputEditorStyle {
        InputEditorStyle {
            foreground: self.foreground,
            muted_foreground: self.muted,
            background: self.background,
            border: self.border,
            diagnostics: DiagnosticColors {
                error: self.error,
                warning: self.warning,
                info: self.hint,
                hint: self.hint,
            },
            highlight_styles: Arc::new(self),
            ..Default::default()
        }
    }
}

impl HighlightStyleResolver for Palette {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        let color = match name {
            "keyword" => self.keyword,
            "function" => self.function,
            "number" => self.number,
            "comment" => self.muted,
            _ => return None,
        };
        Some(HighlightStyle {
            color: Some(color),
            ..Default::default()
        })
    }
}

/// A tiny deterministic syntax provider; diagnostics still pass through the
/// production Editor, DiagnosticSet, highlight composition and text renderer.
#[derive(Default)]
struct FixtureHighlighter {
    spans: Vec<(Range<usize>, &'static str)>,
}

impl InputHighlighter for FixtureHighlighter {
    fn language(&self) -> SharedString {
        "rust".into()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        let text = text.to_string();
        let bytes = text.as_bytes();
        self.spans.clear();
        let mut start = 0;
        while start < bytes.len() {
            let mut end = start + 1;
            let name = if bytes[start..].starts_with(b"//") {
                while end < bytes.len() && bytes[end] != b'\n' {
                    end += 1;
                }
                "comment"
            } else if bytes[start].is_ascii_digit() {
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                "number"
            } else if bytes[start].is_ascii_alphabetic() || bytes[start] == b'_' {
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                if &text[start..end] == "let" {
                    "keyword"
                } else if bytes.get(end) == Some(&b'(') {
                    "function"
                } else {
                    ""
                }
            } else {
                ""
            };
            self.spans.push((start..end, name));
            start = end;
        }
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        self.spans
            .iter()
            .filter_map(|(span, name)| {
                let clipped = span.start.max(range.start)..span.end.min(range.end);
                (!clipped.is_empty()).then(|| (clipped, resolver.style(name).unwrap_or_default()))
            })
            .collect()
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

struct Fixture {
    editor: Entity<EditorState>,
    palette: Palette,
    title: SharedString,
}

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_6()
            .gap_4()
            .bg(self.palette.background)
            .text_color(self.palette.foreground)
            .font_family("DejaVu Sans")
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(self.palette.muted)
                    .child("Existing LSP Diagnostic.tags on the production gpui-base Editor"),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .font_family("DejaVu Sans Mono")
                    .text_size(px(18.))
                    .line_height(relative(1.9))
                    .child(Editor::new(&self.editor)),
            )
    }
}

fn diagnostics() -> Vec<Diagnostic> {
    let make = |row: u32, end: u32, severity, tags: &[DiagnosticTag], message: &'static str| {
        let mut diagnostic =
            Diagnostic::new(Position::new(row, 0)..Position::new(row, end), message)
                .with_severity(severity);
        diagnostic.tags = (!tags.is_empty()).then(|| tags.to_vec());
        diagnostic
    };
    vec![
        make(1, 20, DiagnosticSeverity::Hint, &[], "Ordinary hint"),
        make(
            2,
            21,
            DiagnosticSeverity::Hint,
            &[DiagnosticTag::UNNECESSARY],
            "Unused value",
        ),
        make(
            3,
            11,
            DiagnosticSeverity::Hint,
            &[DiagnosticTag::DEPRECATED],
            "Deprecated call",
        ),
        make(
            4,
            7,
            DiagnosticSeverity::Warning,
            &[DiagnosticTag::DEPRECATED],
            "Deprecated API warning",
        ),
        make(
            5,
            19,
            DiagnosticSeverity::Hint,
            &[DiagnosticTag::UNNECESSARY, DiagnosticTag::DEPRECATED],
            "Deprecated and unused",
        ),
        make(
            6,
            19,
            DiagnosticSeverity::Hint,
            &[DiagnosticTag::UNNECESSARY],
            "Unused value, first provider",
        ),
        make(
            6,
            19,
            DiagnosticSeverity::Hint,
            &[DiagnosticTag::UNNECESSARY],
            "Unused value, second provider",
        ),
        make(
            6,
            19,
            DiagnosticSeverity::Hint,
            &[DiagnosticTag::UNNECESSARY],
            "Unused value, third provider",
        ),
        make(7, 13, DiagnosticSeverity::Error, &[], "Unknown function"),
    ]
}

fn capture(output: &Path, phase: &str, dark: bool) -> anyhow::Result<()> {
    let palette = Palette::new(dark);
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(gpui_base::init);
    let mut editor = None;
    let mode = if dark { "dark" } else { "light" };
    let title: SharedString = format!("Diagnostic tags — {phase} · {mode}").into();
    let handle = cx.open_window(size(px(1120.), px(440.)), |window, cx| {
        let state = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language("rust")
                .line_number(true)
                .folding(false)
                .soft_wrap(false)
                .default_value(SOURCE);
            state.set_editor_style(palette.editor_style());
            state.set_highlighter_factory(
                Rc::new(|_| Some(Box::new(FixtureHighlighter::default()))),
                cx,
            );
            state.set_readonly(true, cx);
            state
        });
        editor = Some(state.clone());
        let fixture = cx.new(|_| Fixture {
            editor: state,
            palette,
            title,
        });
        cx.new(|cx| gpui_base::Root::new(fixture, window, cx))
    })?;
    // Initialize the highlighter before installing diagnostics, exactly as an
    // LSP publishes its diagnostics after opening a document.
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    cx.run_until_parked();
    cx.update(|cx| {
        editor.unwrap().update(cx, |state, cx| {
            state.diagnostics_mut().unwrap().extend(diagnostics());
            assert_eq!(state.diagnostics().unwrap().len(), 9);
            cx.notify();
        });
    });
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    let path = output.join(format!("diagnostics-{phase}-{mode}.png"));
    cx.capture_screenshot(handle.into())?.save(&path)?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let phase = args.next().unwrap_or_else(|| "after".to_owned());
    let output = args.next().unwrap_or_else(|| "screenshots".to_owned());
    let output = Path::new(&output);
    std::fs::create_dir_all(output)?;
    for dark in [false, true] {
        capture(output, &phase, dark)?;
    }
    Ok(())
}
