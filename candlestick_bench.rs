//! A headless benchmark of a real CandlestickChart view and GPUI frame.
//!
//! `Window::draw(...).clear(...)` includes model cloning, component construction,
//! layout, prepaint, tooltip/axis construction, painting, scene finalization and
//! arena cleanup. It does not present a frame or execute a GPU renderer.
//!
//! The ordinary build uses the ordinary allocator and no callback counters:
//! cargo test --release -p gpui-component --test candlestick_bench -- --ignored --nocapture --test-threads=1
//!
//! For a SEPARATE instrumentation binary, compile only this target with:
//! cargo rustc --release -p gpui-component --test candlestick_bench -- --cfg candle_counts
//! Do not use its durations for performance comparisons. No RUSTFLAGS are needed.
//!
//! Environment: CANDLE_VARIANT, CANDLE_SIZES (40,1000,10000), CANDLE_LABELS
//! (budget10,story5,none), CANDLE_SCENARIOS (redraw,hover,update,resize,appear-half),
//! CANDLE_WARMUP (32), CANDLE_FRAMES (300). Output records start with CANDLE_JSON.
#![allow(unexpected_cfgs)]

#[cfg(feature = "gpui-fast")]
extern crate gpui_fast as gpui;

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, Context, InputEvent as _, IntoElement, Modifiers, MouseMoveEvent,
    ParentElement as _, Render, SharedString, Styled as _, TestAppContext, Window, WindowHandle,
    div, point, px, size,
};
use gpui_component::chart::CandlestickChart;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Tooltip rows built since the last reset, to tell hovered frames apart.
static TOOLTIP_ROWS: AtomicUsize = AtomicUsize::new(0);

fn candle(i: usize) -> Candle {
    data(i + 1).pop().unwrap()
}

#[cfg_attr(not(candle_counts), derive(Clone))]
struct Candle {
    date: SharedString,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
}

#[cfg(candle_counts)]
impl Clone for Candle {
    fn clone(&self) -> Self {
        counts::datum_clone();
        Self {
            date: self.date.clone(),
            open: self.open,
            high: self.high,
            low: self.low,
            close: self.close,
        }
    }
}

fn data(len: usize) -> Vec<Candle> {
    (0..len)
        .map(|i| {
            let open = 100. + (i as f64 * 0.17).sin() * 8.;
            Candle {
                date: format!(
                    "{:04}-{:02}-{:02}",
                    2000 + i / 336,
                    i / 28 % 12 + 1,
                    i % 28 + 1
                )
                .into(),
                open,
                high: open + 2.,
                low: open - 2.,
                close: open + if i % 2 == 0 { 0.75 } else { -0.75 },
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Labels {
    Budget10,
    Story5,
    None,
}

impl Labels {
    fn name(self) -> &'static str {
        match self {
            Self::Budget10 => "budget10",
            Self::Story5 => "story5",
            Self::None => "none",
        }
    }

    fn tick_margin(self, len: usize) -> usize {
        match self {
            Self::Budget10 => (len / 10).max(1),
            Self::Story5 => 5,
            Self::None => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Redraw,
    Hover,
    Update,
    Resize,
    AppearHalf,
    HoverResize,
    HoverUpdate,
    HoverAppear,
    HoverScale,
    HoverTheme,
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Redraw => "redraw",
            Self::Hover => "hover",
            Self::Update => "update",
            Self::Resize => "resize",
            Self::AppearHalf => "appear-half",
            Self::HoverResize => "hover-resize",
            Self::HoverUpdate => "hover-update",
            Self::HoverAppear => "hover-appear",
            Self::HoverScale => "hover-scale",
            Self::HoverTheme => "hover-theme",
        }
    }
}

struct CandleView {
    data: Vec<Candle>,
    labels: Labels,
    scenario: Scenario,
}

impl Render for CandleView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        #[cfg(candle_counts)]
        counts::render();

        // Match the story's ownership and accessor pattern, including SharedString.
        let chart = CandlestickChart::new(self.data.clone())
            .id("bench-candlestick")
            .x(|d| {
                #[cfg(candle_counts)]
                counts::x();
                d.date.clone()
            })
            .open(|d| d.open)
            .high(|d| d.high)
            .low(|d| d.low)
            .close(|d| d.close)
            .tick_margin(self.labels.tick_margin(self.data.len()))
            .x_axis(self.labels != Labels::None)
            .grid(self.labels != Labels::None)
            .appear(matches!(
                self.scenario,
                Scenario::AppearHalf | Scenario::HoverAppear
            ))
            .tooltip_value(|_, _, value| {
                TOOLTIP_ROWS.fetch_add(1, Ordering::Relaxed);
                format!("${value:.2}").into()
            });

        #[cfg(candle_counts)]
        let chart = counts::Observed(chart);

        div().size_full().child(chart)
    }
}

fn mouse(window: &mut Window, cx: &mut App, x: f32, y: f32) {
    window.dispatch_event(
        MouseMoveEvent {
            position: point(px(x), px(y)),
            modifiers: Modifiers::none(),
            pressed_button: None,
        }
        .to_platform_input(),
        cx,
    );
}

fn prepare(
    cx: &mut TestAppContext,
    handle: WindowHandle<CandleView>,
    scenario: Scenario,
    frame: usize,
) {
    if scenario == Scenario::HoverAppear {
        cx.executor().advance_clock(Duration::from_millis(30));
    }
    if scenario == Scenario::HoverScale {
        cx.simulate_window_scale_factor_change(handle.into(), [1., 1.5, 2.][frame % 3]);
    }
    if matches!(scenario, Scenario::Resize | Scenario::HoverResize) {
        cx.simulate_window_resize(
            handle.into(),
            size(px(1000. + (frame % 2) as f32 * 40.), px(400.)),
        );
    }
    handle
        .update(cx, |view, window, cx| {
            // A real platform frame delivers these before drawing. Without
            // this, an in-progress appear accumulates callbacks forever in a
            // manually driven test window and pollutes allocation measurements.
            window.simulate_next_frame(cx);
            match scenario {
                Scenario::Hover => {
                    // A genuine input event invalidates the plot's owning view. Do
                    // not force-refresh it here: the counts build verifies rendering.
                    mouse(window, cx, 20. + ((frame * 37) % 960) as f32, 180.);
                }
                Scenario::Update => {
                    let last = view.data.last_mut().unwrap();
                    last.close = last.open + 0.5 + (frame % 2) as f64 * 0.25;
                    cx.notify();
                }
                Scenario::Resize => {
                    // TestWindow's resize callback re-reads its platform cursor
                    // (0,0), so restore the scenario's outside pointer explicitly.
                    mouse(window, cx, -20., -20.);
                    window.refresh();
                }
                Scenario::Redraw | Scenario::AppearHalf => {
                    window.refresh();
                }
                Scenario::HoverResize | Scenario::HoverAppear | Scenario::HoverScale => {
                    mouse(window, cx, 20. + ((frame * 37) % 960) as f32, 180.);
                    window.refresh();
                }
                Scenario::HoverUpdate => {
                    // Every other frame adds a candle, so the x domain changes.
                    if frame % 2 == 0 {
                        let next = candle(view.data.len());
                        view.data.push(next);
                    } else {
                        let last = view.data.last_mut().unwrap();
                        last.close = last.open + 0.5;
                    }
                    mouse(window, cx, 20. + ((frame * 37) % 960) as f32, 180.);
                    cx.notify();
                }
                Scenario::HoverTheme => {
                    let mode = if frame % 2 == 0 {
                        gpui_component::ThemeMode::Dark
                    } else {
                        gpui_component::ThemeMode::Light
                    };
                    gpui_component::Theme::change(mode, None, cx);
                    mouse(window, cx, 20. + ((frame * 37) % 960) as f32, 180.);
                    window.refresh();
                }
            }
        })
        .unwrap();
}

fn run_case(
    cx: &mut TestAppContext,
    len: usize,
    labels: Labels,
    scenario: Scenario,
    warmup: usize,
    frames: usize,
) {
    // Eliminate hover fade/spring timing from cross-variant geometry checks.
    // The optional animation case freezes the real appear lifecycle halfway.
    cx.update(|cx| {
        gpui_base::Theme::global_mut(cx).plot = gpui_base::PlotTheme::new().with_motion(
            gpui_base::PlotMotion::default().with_appear(
                gpui_base::motion::Transition::new(Duration::from_millis(480))
                    .easing(gpui_base::motion::Easing::Linear),
            ),
        );
    });
    let handle = cx.open_window(size(px(1000.), px(400.)), move |_, _| CandleView {
        data: data(len),
        labels,
        scenario,
    });
    cx.update_window(handle.into(), |_, window, cx| {
        mouse(window, cx, -20., -20.);
        window.refresh();
        window.draw(cx).clear(cx);
    })
    .unwrap();
    if scenario == Scenario::AppearHalf {
        cx.executor().advance_clock(Duration::from_millis(240));
    }

    let verify_quads = std::env::var_os("CANDLE_VERIFY_QUADS").is_some();
    let mut elapsed_ns = Vec::with_capacity(frames);
    let mut frame_fps: Vec<String> = Vec::new();
    let mut tooltip_frames = 0usize;
    #[cfg(candle_counts)]
    let mut counters = counts::Snapshot::default();

    for frame in 0..warmup + frames {
        prepare(cx, handle, scenario, frame);
        cx.update_window(handle.into(), |_, window, cx| {
            #[cfg(candle_counts)]
            let before = counts::snapshot();
            TOOLTIP_ROWS.store(0, Ordering::Relaxed);
            let start = Instant::now();
            window.draw(cx).clear(cx);
            let elapsed = start.elapsed().as_nanos() as u64;
            #[cfg(candle_counts)]
            let delta = counts::snapshot() - before;
            if frame >= warmup {
                elapsed_ns.push(elapsed);
                if verify_quads {
                    let mut hasher = DefaultHasher::new();
                    format!("{:?}", window.painted_quads()).hash(&mut hasher);
                    frame_fps.push(format!("{:016x}", hasher.finish()));
                }
                tooltip_frames += usize::from(TOOLTIP_ROWS.load(Ordering::Relaxed) > 0);
                #[cfg(candle_counts)]
                {
                    assert_eq!(
                        delta.renders, 1,
                        "each measured frame must rebuild the view"
                    );
                    assert_eq!(
                        delta.clones, len as u64,
                        "the story-style data clone must run"
                    );
                    assert_eq!(delta.paint, 1, "the real chart must paint once");
                    assert_eq!(delta.tooltip, u64::from(scenario == Scenario::Hover));
                    assert_eq!(
                        delta.appear_half,
                        u64::from(scenario == Scenario::AppearHalf)
                    );
                    counters += delta;
                }
            }
        })
        .unwrap();
    }

    // Cloning scene quads and hashing diagnostics are deliberately outside every
    // measured interval. They verify actual GPUI output, not an assumed 2n loop.
    let (quad_count, quad_fingerprint) = cx
        .update_window(handle.into(), |_, window, _| {
            let quads = window.painted_quads();
            if labels == Labels::None && scenario == Scenario::Redraw {
                // Device-pixel snapping can erase subpixel candle bodies.
                // All fixture wicks remain visible, but not every body does.
                assert!((len..=len * 2).contains(&quads.len()));
                if len == 40 {
                    assert_eq!(quads.len(), len * 2);
                }
            }
            if labels == Labels::None && scenario == Scenario::AppearHalf {
                assert!(
                    quads.len() > 0 && quads.len() < len * 2,
                    "half-reveal must clip scene quads"
                );
            }
            if let Ok(dir) = std::env::var("CANDLE_DUMP_DIR") {
                std::fs::create_dir_all(&dir).expect("create CANDLE_DUMP_DIR");
                let path = format!("{dir}/{len}-{}-{}.txt", labels.name(), scenario.name());
                let body: String = quads.iter().map(|q| format!("{q:?}\n")).collect();
                std::fs::write(path, body).expect("write quad dump");
            }
            let mut hasher = DefaultHasher::new();
            format!("{quads:?}").hash(&mut hasher);
            (quads.len(), format!("{:016x}", hasher.finish()))
        })
        .unwrap();

    let mut sorted = elapsed_ns.clone();
    sorted.sort_unstable();
    let mut record = serde_json::json!({
        "variant": std::env::var("CANDLE_VARIANT").unwrap_or_else(|_| "unspecified".into()),
        "instrumented": cfg!(candle_counts),
        "n": len,
        "labels": labels.name(),
        "tick_margin": labels.tick_margin(len),
        "scenario": scenario.name(),
        "logical_width": 1000,
        "logical_height": 400,
        "warmup": warmup,
        "frames": frames,
        "median_ns": sorted[sorted.len() / 2],
        "p95_ns": sorted[sorted.len() * 95 / 100],
        "quads": quad_count,
        "quad_fingerprint": quad_fingerprint,
        "draw_ns": elapsed_ns,
        "frame_fps": frame_fps,
        "tooltip_frames": tooltip_frames,
    });
    #[cfg(candle_counts)]
    {
        record["counts"] = counters.json();
    }
    // The ordinary binary has no counters to add.
    #[cfg(not(candle_counts))]
    let _ = &mut record;
    println!("CANDLE_JSON {record}");

    cx.update_window(handle.into(), |_, window, _| window.remove_window())
        .unwrap();
}

fn env_usize(key: &str, fallback: usize) -> usize {
    std::env::var(key)
        .ok()
        .map(|value| value.parse().expect("an unsigned integer"))
        .unwrap_or(fallback)
}

#[gpui::test]
#[ignore = "real CPU frame benchmark; run release with --ignored --nocapture"]
fn bench_candlestick_frames(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let sizes = std::env::var("CANDLE_SIZES").unwrap_or_else(|_| "40,1000,10000".into());
    let labels = std::env::var("CANDLE_LABELS").unwrap_or_else(|_| "budget10".into());
    let scenarios = std::env::var("CANDLE_SCENARIOS")
        .unwrap_or_else(|_| "redraw,hover,update,resize,appear-half".into());
    let warmup = env_usize("CANDLE_WARMUP", 32);
    let frames = env_usize("CANDLE_FRAMES", 300);
    assert!(frames > 0);
    for len in sizes.split(',').map(|s| s.parse::<usize>().unwrap()) {
        assert!(len > 0);
        for label in labels.split(',') {
            let label = match label {
                "budget10" => Labels::Budget10,
                "story5" => Labels::Story5,
                "none" => Labels::None,
                _ => panic!("unknown CANDLE_LABELS value: {label}"),
            };
            for scenario in scenarios.split(',') {
                let scenario = match scenario {
                    "redraw" => Scenario::Redraw,
                    "hover" => Scenario::Hover,
                    "update" => Scenario::Update,
                    "resize" => Scenario::Resize,
                    "appear-half" => Scenario::AppearHalf,
                    "hover-resize" => Scenario::HoverResize,
                    "hover-update" => Scenario::HoverUpdate,
                    "hover-appear" => Scenario::HoverAppear,
                    "hover-scale" => Scenario::HoverScale,
                    "hover-theme" => Scenario::HoverTheme,
                    _ => panic!("unknown CANDLE_SCENARIOS value: {scenario}"),
                };
                run_case(cx, len, label, scenario, warmup, frames);
            }
        }
    }
}

#[cfg(candle_counts)]
mod counts {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        cell::Cell,
        ops::{AddAssign, Sub},
        sync::atomic::{AtomicU64, Ordering},
    };

    use gpui::{
        AnyElement, App, Bounds, ElementId, IntoElement, Pixels, Point, SharedString, Window,
    };
    use gpui_component::plot::{Plot, PlotAppear, PlotElement, PlotHover, TooltipState};

    struct CountingAlloc;
    static ALLOCS: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);

    unsafe impl GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAlloc = CountingAlloc;

    #[derive(Clone, Copy, Default)]
    pub struct Snapshot {
        pub renders: u64,
        pub clones: u64,
        pub paint: u64,
        pub tooltip: u64,
        pub appear_half: u64,
        x: [u64; 4],
        allocs: u64,
        bytes: u64,
    }

    thread_local! {
        static COUNTS: Cell<Snapshot> = Cell::new(Snapshot::default());
        static PHASE: Cell<usize> = const { Cell::new(3) };
    }

    fn change(f: impl FnOnce(&mut Snapshot)) {
        COUNTS.with(|cell| {
            let mut value = cell.get();
            f(&mut value);
            cell.set(value);
        });
    }

    pub fn render() {
        change(|c| c.renders += 1);
    }
    pub fn datum_clone() {
        change(|c| c.clones += 1);
    }
    pub fn x() {
        change(|c| c.x[PHASE.get()] += 1);
    }

    pub fn snapshot() -> Snapshot {
        let mut value = COUNTS.get();
        value.allocs = ALLOCS.load(Ordering::Relaxed);
        value.bytes = BYTES.load(Ordering::Relaxed);
        value
    }

    impl Sub for Snapshot {
        type Output = Self;
        fn sub(self, rhs: Self) -> Self {
            Self {
                renders: self.renders - rhs.renders,
                clones: self.clones - rhs.clones,
                paint: self.paint - rhs.paint,
                tooltip: self.tooltip - rhs.tooltip,
                appear_half: self.appear_half - rhs.appear_half,
                x: std::array::from_fn(|i| self.x[i] - rhs.x[i]),
                allocs: self.allocs - rhs.allocs,
                bytes: self.bytes - rhs.bytes,
            }
        }
    }

    impl AddAssign for Snapshot {
        fn add_assign(&mut self, rhs: Self) {
            self.renders += rhs.renders;
            self.clones += rhs.clones;
            self.paint += rhs.paint;
            self.tooltip += rhs.tooltip;
            self.appear_half += rhs.appear_half;
            for (sum, next) in self.x.iter_mut().zip(rhs.x) {
                *sum += next;
            }
            self.allocs += rhs.allocs;
            self.bytes += rhs.bytes;
        }
    }

    impl Snapshot {
        pub fn json(self) -> serde_json::Value {
            serde_json::json!({
                "renders": self.renders, "datum_clones": self.clones,
                "paint_calls": self.paint, "tooltip_calls": self.tooltip,
                "appear_half_calls": self.appear_half,
                "x_prepaint": self.x[0], "x_tooltip_state": self.x[1],
                "x_tooltip": self.x[2], "x_paint": self.x[3],
                "allocation_calls": self.allocs, "allocated_bytes": self.bytes,
            })
        }
    }

    fn phase<R>(next: usize, f: impl FnOnce() -> R) -> R {
        let old = PHASE.replace(next);
        let result = f();
        PHASE.set(old);
        result
    }

    // Forward every lifecycle hook, including prepaint, so instrumentation
    // does not change the scale lifetime under examination.
    pub struct Observed<P>(pub P);

    impl<P: Plot + 'static> IntoElement for Observed<P> {
        type Element = PlotElement<Self>;
        fn into_element(self) -> Self::Element {
            PlotElement::new(self)
        }
    }

    impl<P: Plot + 'static> Plot for Observed<P> {
        fn id(&self) -> Option<ElementId> {
            self.0.id()
        }
        fn accessibility_label(&self) -> Option<SharedString> {
            self.0.accessibility_label()
        }
        fn interactive(&self) -> bool {
            self.0.interactive()
        }
        fn appear_generation(&self) -> Option<u64> {
            self.0.appear_generation()
        }
        fn appear(&mut self, appear: PlotAppear, window: &mut Window, cx: &mut App) {
            if appear.is_appearing() && (appear.progress() - 0.5).abs() < 1e-6 {
                change(|c| c.appear_half += 1);
            }
            self.0.appear(appear, window, cx);
        }
        fn hover(&mut self, hover: Option<&PlotHover>, window: &mut Window, cx: &mut App) {
            self.0.hover(hover, window, cx);
        }
        fn prepaint(
            &mut self,
            bounds: Bounds<Pixels>,
            window: &mut Window,
            cx: &mut App,
        ) -> Vec<AnyElement> {
            phase(0, || self.0.prepaint(bounds, window, cx))
        }
        fn tooltip_state(
            &self,
            position: Point<Pixels>,
            bounds: Bounds<Pixels>,
            cx: &App,
        ) -> Option<TooltipState> {
            phase(1, || self.0.tooltip_state(position, bounds, cx))
        }
        fn tooltip(
            &self,
            state: &TooltipState,
            cursor: Point<Pixels>,
            bounds: Bounds<Pixels>,
            window: &mut Window,
            cx: &mut App,
        ) -> Option<AnyElement> {
            change(|c| c.tooltip += 1);
            phase(2, || self.0.tooltip(state, cursor, bounds, window, cx))
        }
        fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
            change(|c| c.paint += 1);
            phase(3, || self.0.paint(bounds, window, cx));
        }
    }
}
