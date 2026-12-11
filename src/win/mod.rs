mod desktop;
mod gfx;
pub mod image;
mod tray;

use crate::cli::Args;
use crate::config::{self, SnowConfig, SnowLayer};
use crate::sim::{Cursor, Decor, Scene};
use crate::sprites::Sprites;
use clap::Parser;
use desktop::{Desktop, Monitor};
use gfx::{Frame, Graphics, Overlay, SpriteCache};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateMutexW, CreateWaitableTimerExW, INFINITE,
    SetWaitableTimer, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, TranslateMessage, WM_QUIT,
};
use windows::core::{PCWSTR, w};

pub static PAUSED: AtomicBool = AtomicBool::new(false);
pub static LOCKED: AtomicBool = AtomicBool::new(false);
pub static REFRESH: AtomicBool = AtomicBool::new(true);
pub static QUIT: AtomicBool = AtomicBool::new(false);
pub static ASLEEP: AtomicBool = AtomicBool::new(false);

const MAX_STEP: f32 = 0.05;
const PILE_REDRAW: Duration = Duration::from_millis(250);
const WORLD_INTERVAL: Duration = Duration::from_millis(150);
const IDLE_WORLD_INTERVAL: Duration = Duration::from_secs(1);
const POINTER_GAP: Duration = Duration::from_millis(500);
const GRAPHICS_RETRY: Duration = Duration::from_secs(2);
const QUIT_POLL: Duration = Duration::from_millis(200);

type Geometry = (i32, i32, i32, i32);

struct Output {
    name: String,
    geometry: Geometry,
    scale: f32,
    overlay: Option<Overlay>,
    scene: Scene,
    piles_stale: bool,
    piles_drawn: Instant,
}

#[derive(Default)]
struct Pointer {
    position: Option<(f32, f32)>,
    velocity: (f32, f32),
    seen: Option<Instant>,
}

impl Pointer {
    fn sample(&mut self, now: Instant) -> Option<(f32, f32, f32, f32)> {
        let (x, y) = desktop::cursor()?;
        let (x, y) = (x as f32, y as f32);
        let gap = self.seen.map(|seen| now.duration_since(seen));
        self.velocity = match (self.position, gap) {
            (Some(last), Some(gap)) if gap <= POINTER_GAP => {
                let elapsed = gap.as_secs_f32().max(0.005);
                let fresh = ((x - last.0) / elapsed, (y - last.1) / elapsed);
                (
                    self.velocity.0 * 0.4 + fresh.0 * 0.6,
                    self.velocity.1 * 0.4 + fresh.1 * 0.6,
                )
            }
            _ => (0.0, 0.0),
        };
        self.position = Some((x, y));
        self.seen = Some(now);
        Some((x, y, self.velocity.0, self.velocity.1))
    }
}

struct App {
    config: SnowConfig,
    sprites: Sprites,
    cache: SpriteCache,
    gfx: Option<Graphics>,
    gfx_retry: Instant,
    outputs: Vec<Output>,
    desktop: Desktop,
    decor: Decor,
    pointer: Pointer,
    hidden: bool,
    last_tick: Instant,
    time: f64,
    seed: u64,
}

fn topmost(config: &SnowConfig) -> bool {
    !matches!(config.layer, SnowLayer::Background | SnowLayer::Bottom)
}

impl App {
    fn new(config: SnowConfig) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |elapsed| elapsed.as_nanos() as u64);
        Self {
            sprites: Sprites::new(&config),
            config,
            cache: SpriteCache::default(),
            gfx: None,
            gfx_retry: Instant::now(),
            outputs: Vec::new(),
            desktop: Desktop::default(),
            decor: Decor {
                border: 0.0,
                rounding: desktop::corner_rounding(),
            },
            pointer: Pointer::default(),
            hidden: false,
            last_tick: Instant::now(),
            time: 0.0,
            seed,
        }
    }

    fn animating(&self) -> bool {
        !self.hidden && self.outputs.iter().any(|output| output.scene.active())
    }

    fn wants(&self, index: usize, monitor: &Monitor) -> bool {
        let number = (index + 1).to_string();
        self.config.monitors.is_empty()
            || self
                .config
                .monitors
                .iter()
                .any(|wanted| wanted.eq_ignore_ascii_case(&monitor.name) || *wanted == number)
    }

    fn set_hidden(&mut self, hidden: bool) {
        if hidden == self.hidden {
            return;
        }
        self.hidden = hidden;
        self.last_tick = Instant::now();
        for overlay in self
            .outputs
            .iter()
            .filter_map(|output| output.overlay.as_ref())
        {
            overlay.show(!hidden);
        }
    }

    fn look(&mut self, force: bool) {
        let desktop = desktop::snapshot();
        for overlay in self
            .outputs
            .iter()
            .filter_map(|output| output.overlay.as_ref())
        {
            if !overlay.floats() {
                overlay.settle();
            }
        }
        let complete = self.outputs.iter().all(|output| output.overlay.is_some());
        if !force && complete && desktop == self.desktop {
            return;
        }
        self.desktop = desktop;
        self.sync();
    }

    fn sync(&mut self) {
        if self.gfx.is_none() && Instant::now() >= self.gfx_retry {
            self.gfx = Graphics::new().ok();
            self.gfx_retry = Instant::now() + GRAPHICS_RETRY;
        }

        let wanted: Vec<Monitor> = self
            .desktop
            .monitors
            .iter()
            .enumerate()
            .filter(|(index, monitor)| self.wants(*index, monitor))
            .map(|(_, monitor)| monitor.clone())
            .collect();
        self.outputs
            .retain(|output| wanted.iter().any(|monitor| monitor.name == output.name));

        for monitor in &wanted {
            let geometry = (monitor.left, monitor.top, monitor.width, monitor.height);
            let (width, height) = (
                monitor.width as f32 / monitor.scale,
                monitor.height as f32 / monitor.scale,
            );
            let index = match self
                .outputs
                .iter()
                .position(|output| output.name == monitor.name)
            {
                Some(index) => index,
                None => {
                    self.seed = self.seed.wrapping_add(0x9e37_79b9);
                    self.outputs.push(Output {
                        name: monitor.name.clone(),
                        geometry,
                        scale: monitor.scale,
                        overlay: None,
                        scene: Scene::new((0.0, 0.0), width, height, &self.config, self.seed),
                        piles_stale: true,
                        piles_drawn: Instant::now(),
                    });
                    self.outputs.len() - 1
                }
            };
            let output = &mut self.outputs[index];
            if output.geometry != geometry || output.scale != monitor.scale {
                output.geometry = geometry;
                output.scale = monitor.scale;
                output.overlay = None;
                output.scene.resize(width, height, &self.config);
            }
            if output.overlay.is_none()
                && let Some(gfx) = &self.gfx
            {
                output.overlay =
                    Overlay::new(gfx, geometry, monitor.scale, topmost(&self.config)).ok();
                if let Some(overlay) = &output.overlay {
                    overlay.show(!self.hidden);
                }
                output.piles_stale = true;
            }
            output
                .scene
                .set_shown(self.config.show_on_fullscreen || !monitor.fullscreen);
            output.scene.set_windows(
                &monitor.windows,
                &self.desktop.alive,
                self.decor,
                monitor.reserved_bottom,
                &self.config,
            );
        }
    }

    fn apply_config(&mut self, config: SnowConfig) {
        let old = std::mem::replace(&mut self.config, config);
        if old.color != self.config.color || old.image_paths != self.config.image_paths {
            self.sprites = Sprites::new(&self.config);
            self.cache.clear();
        }
        for output in &mut self.outputs {
            output.scene.apply_config(&old, &self.config);
            output.piles_stale = true;
            if topmost(&old) != topmost(&self.config) {
                output.overlay = None;
            }
        }
        self.sync();
    }

    fn tick(&mut self, now: Instant) {
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(MAX_STEP);
        self.last_tick = now;
        if dt <= 0.0 {
            return;
        }
        self.time += dt as f64;

        let pointer = self
            .config
            .cursor
            .then(|| self.pointer.sample(now))
            .flatten();

        for output in &mut self.outputs {
            let (left, top, _, _) = output.geometry;
            let scale = output.scale;
            let cursor = pointer.map(|(x, y, vx, vy)| Cursor {
                x: (x - left as f32) / scale,
                y: (y - top as f32) / scale,
                vx: vx / scale,
                vy: vy / scale,
                radius: self.config.cursor_radius,
            });
            let scene = &output.scene;
            let fading = (scene.visibility > 0.0 && scene.visibility < 1.0)
                || scene
                    .piles
                    .iter()
                    .any(|pile| pile.present && pile.reveal < 1.0);
            output.scene.step(dt, self.time, &self.config, cursor);

            let due = now.saturating_duration_since(output.piles_drawn) >= PILE_REDRAW;
            if output.scene.piles_changed || fading || (due && output.scene.piles_drifted()) {
                output.scene.piles_changed = false;
                output.piles_stale = true;
                output.piles_drawn = now;
            }
        }
    }

    fn draw(&mut self) {
        let Some(gfx) = &self.gfx else {
            return;
        };
        let mut lost = false;
        for output in &mut self.outputs {
            let Some(overlay) = &mut output.overlay else {
                continue;
            };
            let frame = Frame {
                scene: &output.scene,
                sprites: &self.sprites,
                config: &self.config,
                time: self.time,
            };
            let drawn = overlay.draw(gfx, &mut self.cache, &frame, &mut output.piles_stale);
            lost |= drawn.is_err();
        }
        if lost {
            for output in &mut self.outputs {
                output.overlay = None;
            }
            self.cache.clear();
            self.gfx = None;
            self.gfx_retry = Instant::now() + GRAPHICS_RETRY;
        }
    }
}

struct Timer(Option<HANDLE>);

impl Timer {
    fn new() -> Self {
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        };
        Self(handle.ok())
    }

    fn wait_until(&self, deadline: Instant) {
        let wait = deadline.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            return;
        }
        unsafe {
            let armed = self.0.filter(|handle| {
                let due = -((wait.as_nanos() / 100).max(1) as i64);
                SetWaitableTimer(*handle, &due, 0, None, None, false).is_ok()
            });
            match armed {
                Some(handle) => {
                    MsgWaitForMultipleObjectsEx(
                        Some(&[handle]),
                        INFINITE,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
                None => {
                    MsgWaitForMultipleObjectsEx(
                        None,
                        (wait.as_millis() as u32).max(1),
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
            }
        }
    }
}

fn pump() -> bool {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            if message.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    true
}

fn refresh_rate() -> u32 {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let known = unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    if known.as_bool() && mode.dmDisplayFrequency > 1 {
        mode.dmDisplayFrequency
    } else {
        60
    }
}

fn frame_interval(config: &SnowConfig, native: u32) -> Duration {
    let fps = if config.fps == 0 { native } else { config.fps };
    Duration::from_secs_f64(1.0 / fps.clamp(1, 1000) as f64)
}

fn single_instance() -> Option<HANDLE> {
    unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\RentecSnow.Instance")).ok()?;
        (GetLastError() != ERROR_ALREADY_EXISTS).then_some(handle)
    }
}

pub fn run() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
    let args = Args::parse();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if args.quit {
        std::process::exit(if tray::quit_running() { 0 } else { 1 });
    }
    if let Some(choice) = &args.start_with_windows {
        tray::set_autostart(choice == "on");
        return;
    }
    if args.debug_desktop {
        print!("{}", desktop::describe(&desktop::snapshot()));
        return;
    }
    let Some(_instance) = single_instance() else {
        return;
    };
    if let Some(directory) = config::config_path().parent() {
        let _ = std::fs::create_dir_all(directory);
    }
    let config = config::load(args);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    gfx::register_class();
    tray::spawn();
    let changes = config::changes();
    let timer = Timer::new();
    let native = refresh_rate();
    let mut app = App::new(config);
    let mut next_world = Instant::now();
    let mut next_frame = Instant::now();

    while pump() && !QUIT.load(Ordering::Relaxed) {
        while let Ok(config) = changes.try_recv() {
            app.apply_config(config);
        }
        for problem in config::PROBLEMS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
        {
            tray::warn(&problem);
        }
        app.set_hidden(
            PAUSED.load(Ordering::Relaxed)
                || LOCKED.load(Ordering::Relaxed)
                || ASLEEP.load(Ordering::Relaxed),
        );

        let now = Instant::now();
        let force = REFRESH.swap(false, Ordering::Relaxed);
        if force || now >= next_world {
            app.look(force);
            next_world = now
                + if app.animating() {
                    WORLD_INTERVAL
                } else {
                    IDLE_WORLD_INTERVAL
                };
        }

        let animating = app.animating();
        if animating && now >= next_frame {
            app.tick(now);
            app.draw();
            let frame = frame_interval(&app.config, native);
            next_frame += frame;
            if next_frame < now {
                next_frame = now + frame;
            }
        }
        let deadline = if animating {
            next_frame.min(next_world)
        } else {
            next_world.min(now + QUIT_POLL)
        };
        timer.wait_until(deadline);
    }
}
