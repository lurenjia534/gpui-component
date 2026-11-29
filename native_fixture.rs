use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::component::{
    ActiveTheme, StyledExt, Theme, ThemeMode, chart::CandlestickChart, h_flex, v_flex,
};
use gpui_kit::*;

#[derive(Clone)]
struct Bar {
    date: SharedString,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
}

fn make_bars(len: usize) -> Vec<Bar> {
    (0..len)
        .map(|i| {
            let wave = (i as f64 * 0.23).sin() * 9.5 + (i as f64 * 0.07).cos() * 4.0;
            let open = 140.0 + wave;
            let delta = if i % 3 == 0 {
                -3.4
            } else if i % 2 == 0 {
                4.1
            } else {
                -1.8
            };
            let close = open + delta;
            let high = open.max(close) + 2.6 + (i % 4) as f64 * 0.7;
            let low = open.min(close) - 2.3 - (i % 3) as f64 * 0.8;
            Bar {
                date: format!(
                    "2026-{:02}-{:02}",
                    (i / 28) % 12 + 1,
                    (i % 28) + 1
                )
                .into(),
                open,
                high,
                low,
                close,
            }
        })
        .collect()
}

struct NativeChartFixture {
    scene: String,
    daily: Vec<Bar>,
    dense: Vec<Bar>,
    appear_epoch: usize,
    bench_frame: usize,
    bench_last: Option<Instant>,
    bench_redraw_ns: Vec<u64>,
    bench_hover_ns: Vec<u64>,
}

impl NativeChartFixture {
    fn new(scene: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut daily = make_bars(if scene == "bench-10000" { 10_000 } else { 40 });
        let dense = make_bars(28);
        let mut appear_epoch = 1usize;

        if scene == "dark-zoom-updated" {
            // Append new sessions and update the latest close to exercise post-update x-scale layout.
            let extra = make_bars(48);
            daily.extend_from_slice(&extra[40..48]);
            if let Some(last) = daily.last_mut() {
                last.close = last.open + 5.25;
                last.high = last.close + 1.8;
            }
            appear_epoch = 2;
        }

        let this = Self {
            scene: scene.clone(),
            daily,
            dense,
            appear_epoch,
            bench_frame: 0,
            bench_last: None,
            bench_redraw_ns: Vec::new(),
            bench_hover_ns: Vec::new(),
        };

        if scene == "bench-10000" {
            Self::schedule_bench_step(window, cx);
        }
        this
    }

    fn schedule_bench_step(window: &mut Window, cx: &mut Context<Self>) {
        window.on_next_frame(move |window, cx| {
            // Driven from main's entity handle via global or window refresh; see below.
            let _ = (window, cx);
        });
        let _ = cx;
    }

    fn step_bench(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        const WARMUP: usize = 24;
        const REDRAW_FRAMES: usize = 80;
        const HOVER_FRAMES: usize = 80;
        const TOTAL: usize = WARMUP + REDRAW_FRAMES + HOVER_FRAMES;

        let now = Instant::now();
        if let Some(prev) = self.bench_last {
            let dt = now.duration_since(prev).as_nanos() as u64;
            if self.bench_frame > WARMUP && self.bench_frame <= WARMUP + REDRAW_FRAMES {
                self.bench_redraw_ns.push(dt);
            } else if self.bench_frame > WARMUP + REDRAW_FRAMES {
                self.bench_hover_ns.push(dt);
            }
        }
        self.bench_last = Some(now);
        self.bench_frame += 1;

        if self.bench_frame > TOTAL {
            let mut r = self.bench_redraw_ns.clone();
            let mut h = self.bench_hover_ns.clone();
            r.sort_unstable();
            h.sort_unstable();
            let out = format!(
                "{{\"redraw_median_ms\":{:.3},\"redraw_p95_ms\":{:.3},\"hover_median_ms\":{:.3},\"hover_p95_ms\":{:.3},\"redraw_frames\":{},\"hover_frames\":{}}}\n",
                r[r.len() / 2] as f64 / 1e6,
                r[r.len() * 95 / 100] as f64 / 1e6,
                h[h.len() / 2] as f64 / 1e6,
                h[h.len() * 95 / 100] as f64 / 1e6,
                r.len(),
                h.len(),
            );
            if let Ok(path) = std::env::var("CANDLE_NATIVE_OUT") {
                std::fs::write(path, &out).expect("write CANDLE_NATIVE_OUT");
            }
            print!("NATIVE_BENCH_JSON {out}");
            cx.quit();
            return;
        }

        if self.bench_frame > WARMUP + REDRAW_FRAMES {
            let step = self.bench_frame - (WARMUP + REDRAW_FRAMES);
            let x = 48.0 + ((step * 37) % 920) as f32;
            window.dispatch_event(
                MouseMoveEvent {
                    position: point(px(x), px(220.0)),
                    modifiers: Modifiers::none(),
                    pressed_button: None,
                }
                .to_platform_input(),
                cx,
            );
        } else {
            // Mutate minor open/close jitter or notify so GPUI Fast cannot skip full view render.
            if let Some(last) = self.daily.last_mut() {
                last.close = last.open + if self.bench_frame % 2 == 0 { 1.25 } else { 1.26 };
            }
            cx.notify();
        }

        let entity = cx.entity();
        window.on_next_frame(move |window, cx| {
            entity.update(cx, |this, cx| this.step_bench(window, cx));
        });
    }
}

impl Render for NativeChartFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearing = self.scene == "reveal-half";

        if self.scene == "bench-10000" {
            let tick_margin = (self.daily.len() / 10).max(1);
            return v_flex()
                .size_full()
                .p_4()
                .gap_2()
                .bg(cx.theme().background)
                .text_color(cx.theme().foreground)
                .child(div().text_sm().child("ACME · 10,000 sessions native frame benchmark"))
                .child(
                    div().flex_1().w_full().child(
                        CandlestickChart::new(self.daily.clone())
                            .id("native-bench-10k")
                            .x(|d| d.date.clone())
                            .open(|d| d.open)
                            .high(|d| d.high)
                            .low(|d| d.low)
                            .close(|d| d.close)
                            .tick_margin(tick_margin)
                            .appear(false)
                            .tooltip_value(|_, _, v| format!("${v:.2}").into()),
                    ),
                );
        }

        let card_border = cx.theme().border;
        let card_bg = cx.theme().background;
        let muted = cx.theme().muted_foreground;

        v_flex()
            .size_full()
            .p_5()
            .gap_4()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child(format!("CandlestickChart native check · {}", self.scene)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{} daily candles · 28 overlapping candles", self.daily.len())),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .p_4()
                    .gap_2()
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .rounded(cx.theme().radius_lg)
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .child("Standard spacing · axes, dashed grid, hover band & tooltip shadow"),
                    )
                    .child(
                        div().flex_1().w_full().child(
                            CandlestickChart::new(self.daily.clone())
                                .id("native-standard")
                                .x(|d| d.date.clone())
                                .open(|d| d.open)
                                .high(|d| d.high)
                                .low(|d| d.low)
                                .close(|d| d.close)
                                .tick_margin(6)
                                .appear(appearing)
                                .appear_key(self.appear_epoch)
                                .tooltip_value(|_, _, v| format!("${v:.2}").into()),
                        ),
                    ),
            )
            .child(
                v_flex()
                    .h(px(230.))
                    .p_4()
                    .gap_2()
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .rounded(cx.theme().radius_lg)
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .child("Overlapping bodies (body_width_ratio = 1.35) · wick & neighbor draw order"),
                    )
                    .child(
                        div().flex_1().w_full().child(
                            CandlestickChart::new(self.dense.clone())
                                .id("native-overlap")
                                .x(|d| d.date.clone())
                                .open(|d| d.open)
                                .high(|d| d.high)
                                .low(|d| d.low)
                                .close(|d| d.close)
                                .body_width_ratio(1.35)
                                .tick_margin(5)
                                .appear(appearing)
                                .appear_key(self.appear_epoch)
                                .tooltip_value(|_, _, v| format!("${v:.2}").into()),
                        ),
                    ),
            )
    }
}

fn main() {
    let scene = std::env::var("CANDLE_NATIVE_SCENE").unwrap_or_else(|_| "hover".into());
    let win_size = if scene == "dark-zoom-updated" {
        size(px(1200.), px(720.))
    } else {
        size(px(1040.), px(680.))
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);

            if scene == "dark-zoom-updated" {
                Theme::change(ThemeMode::Dark, None, cx);
                Theme::update(cx, |theme| theme.font_size = px(18.));
            }

            let motion = if scene == "reveal-half" {
                gpui_kit::base::PlotMotion::default().with_appear(
                    gpui_kit::base::motion::Transition::new(Duration::from_secs(60))
                        .easing(gpui_kit::base::motion::Easing::Custom(Rc::new(|_| 0.55))),
                )
            } else {
                gpui_kit::base::PlotMotion::default()
            };
            gpui_kit::base::Theme::global_mut(cx).plot =
                gpui_kit::base::PlotTheme::new().with_motion(motion);

            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(40.), px(40.)),
                    win_size,
                ))),
                ..WindowOptions::default()
            };

            let scene_for_view = scene.clone();
            let (window_handle, entity) = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| NativeChartFixture::new(scene_for_view, window, cx))
            })
            .expect("Failed to open window");

            if scene == "bench-10000" {
                let _ = window_handle.update(cx, |_, window, cx| {
                    let entity = entity.clone();
                    window.on_next_frame(move |window, cx| {
                        entity.update(cx, |this, cx| this.step_bench(window, cx));
                    });
                    window.refresh();
                });
            }
        });
}
