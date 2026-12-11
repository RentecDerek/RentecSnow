use super::desktop;
use super::image::Handle;
use crate::config::SnowConfig;
use crate::sim::{BIN, Flake, Kind, Pile, Scene, State, noise3};
use crate::sprites::Sprites;
use std::collections::HashMap;
use std::ffi::c_void;
use windows::Win32::Foundation::{
    COLORREF, E_FAIL, GENERIC_READ, HMODULE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
    D2D1_COLOR_SPACE_SRGB, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext, ID2D1Factory1, ID2D1Image,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIOutput,
    IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HTTRANSPARENT, LWA_ALPHA, RegisterClassW,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes,
    SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Error, HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

const FEATHER: f32 = 1.6;
const SHADE_DEPTH: f32 = 14.0;
const SPARKLE_SPACING: f32 = 56.0;
const CLASS: PCWSTR = w!("RentecSnowOverlay");
const CLEAR: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};
const PIXEL_FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};

pub struct Graphics {
    d3d: ID3D11Device,
    dxgi: IDXGIFactory2,
    factory: ID2D1Factory1,
    dc: ID2D1DeviceContext,
    composition: IDCompositionDevice,
    imaging: Option<IWICImagingFactory>,
}

impl Graphics {
    pub fn new() -> Result<Self> {
        unsafe {
            let mut d3d = None;
            let mut created = Err(Error::from(E_FAIL));
            for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                created = D3D11CreateDevice(
                    None::<&IDXGIAdapter>,
                    driver,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                );
                if created.is_ok() {
                    break;
                }
            }
            created?;
            let d3d: ID3D11Device = d3d.ok_or_else(|| Error::from(E_FAIL))?;
            let device: IDXGIDevice = d3d.cast()?;
            let dxgi: IDXGIFactory2 = device.GetAdapter()?.GetParent()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc = factory
                .CreateDevice(&device)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&device)?;
            let imaging =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
            Ok(Self {
                d3d,
                dxgi,
                factory,
                dc,
                composition,
                imaging,
            })
        }
    }
}

pub fn register_class() {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(overlay_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
    }
}

unsafe extern "system" fn overlay_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_CLOSE => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

#[derive(Default)]
pub struct SpriteCache {
    bitmaps: HashMap<usize, Option<ID2D1Bitmap1>>,
}

impl SpriteCache {
    pub fn clear(&mut self) {
        self.bitmaps.clear();
    }

    fn get(&mut self, gfx: &Graphics, handle: &Handle) -> Option<&ID2D1Bitmap1> {
        self.bitmaps
            .entry(handle as *const Handle as usize)
            .or_insert_with(|| unsafe { load(gfx, handle) }.ok())
            .as_ref()
    }
}

unsafe fn load(gfx: &Graphics, handle: &Handle) -> Result<ID2D1Bitmap1> {
    unsafe {
        match handle {
            Handle::Rgba {
                width,
                height,
                pixels,
            } => {
                let mut data = Vec::with_capacity(pixels.len());
                for pixel in pixels.chunks_exact(4) {
                    let alpha = pixel[3] as u32;
                    let scaled = |channel: u8| ((channel as u32 * alpha + 127) / 255) as u8;
                    data.extend_from_slice(&[
                        scaled(pixel[2]),
                        scaled(pixel[1]),
                        scaled(pixel[0]),
                        pixel[3],
                    ]);
                }
                let properties = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: PIXEL_FORMAT,
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                gfx.dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: *width,
                        height: *height,
                    },
                    Some(data.as_ptr() as *const c_void),
                    width * 4,
                    &properties,
                )
            }
            Handle::Path(path) => {
                let imaging = gfx.imaging.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
                let decoder = imaging.CreateDecoderFromFilename(
                    &HSTRING::from(path.as_os_str()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )?;
                let frame = decoder.GetFrame(0)?;
                let converter = imaging.CreateFormatConverter()?;
                converter.Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )?;
                gfx.dc.CreateBitmapFromWicBitmap(&converter, None)
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub scene: &'a Scene,
    pub sprites: &'a Sprites,
    pub config: &'a SnowConfig,
    pub time: f64,
}

pub struct Overlay {
    window: Window,
    swapchain: IDXGISwapChain1,
    target: ID2D1Bitmap1,
    piles: ID2D1Bitmap1,
    _composition: (IDCompositionTarget, IDCompositionVisual),
    width: f32,
    height: f32,
    scale: f32,
    topmost: bool,
    piles_fresh: bool,
    blank: bool,
}

impl Overlay {
    pub fn new(
        gfx: &Graphics,
        (left, top, width, height): (i32, i32, i32, i32),
        scale: f32,
        topmost: bool,
    ) -> Result<Self> {
        unsafe {
            let layer = if topmost {
                WS_EX_TOPMOST
            } else {
                WINDOW_EX_STYLE(0)
            };
            let window = Window(CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | layer,
                CLASS,
                w!("RentecSnow"),
                WS_POPUP,
                left,
                top,
                width,
                height,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?);
            let _ = SetLayeredWindowAttributes(window.0, COLORREF(0), 255, LWA_ALPHA);

            let description = DXGI_SWAP_CHAIN_DESC1 {
                Width: width as u32,
                Height: height as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swapchain = gfx.dxgi.CreateSwapChainForComposition(
                &gfx.d3d,
                &description,
                None::<&IDXGIOutput>,
            )?;

            let dpi = 96.0 * scale;
            let surface: IDXGISurface = swapchain.GetBuffer(0)?;
            let target = gfx.dc.CreateBitmapFromDxgiSurface(
                &surface,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: PIXEL_FORMAT,
                    dpiX: dpi,
                    dpiY: dpi,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )?;
            let piles = gfx.dc.CreateBitmap(
                D2D_SIZE_U {
                    width: width as u32,
                    height: height as u32,
                },
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: PIXEL_FORMAT,
                    dpiX: dpi,
                    dpiY: dpi,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                },
            )?;

            let composition_target = gfx.composition.CreateTargetForHwnd(window.0, true)?;
            let visual = gfx.composition.CreateVisual()?;
            visual.SetContent(&swapchain)?;
            composition_target.SetRoot(&visual)?;
            gfx.composition.Commit()?;

            let overlay = Self {
                window,
                swapchain,
                target,
                piles,
                _composition: (composition_target, visual),
                width: width as f32 / scale,
                height: height as f32 / scale,
                scale,
                topmost,
                piles_fresh: false,
                blank: false,
            };
            overlay.show(true);
            overlay.settle();
            Ok(overlay)
        }
    }

    pub fn show(&self, visible: bool) {
        let command = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        unsafe {
            let _ = ShowWindow(self.window.0, command);
        }
    }

    pub fn settle(&self) {
        let after = if self.topmost {
            desktop::taskbar()
        } else {
            desktop::above_desktop(self.window.0)
        };
        let Some(after) = after else {
            return;
        };
        unsafe {
            let _ = SetWindowPos(
                self.window.0,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn floats(&self) -> bool {
        self.topmost
    }

    pub fn draw(
        &mut self,
        gfx: &Graphics,
        cache: &mut SpriteCache,
        frame: &Frame,
        piles_stale: &mut bool,
    ) -> Result<()> {
        let Frame {
            scene,
            sprites,
            config,
            time,
        } = *frame;
        let opacity = scene.visibility * config.max_opacity;
        if opacity <= 0.0 && self.blank {
            return Ok(());
        }
        let dc = &gfx.dc;
        let mut painter = Painter {
            gfx,
            cache,
            sprites,
            config,
            time,
            scale: self.scale,
            width: self.width,
            height: self.height,
        };
        unsafe {
            dc.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            dc.SetTransform(&Matrix3x2::identity());

            if opacity > 0.0 && (*piles_stale || !self.piles_fresh) {
                dc.SetTarget(&self.piles);
                dc.BeginDraw();
                dc.Clear(Some(&CLEAR));
                dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                let mut painted = Ok(());
                for pile in scene.piles.iter().filter(|pile| pile.present) {
                    painted = painted.and(painter.pile(pile, opacity * pile.reveal * 0.96));
                }
                dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                let ended = dc.EndDraw(None, None);
                dc.SetTarget(None::<&ID2D1Image>);
                ended?;
                painted?;
                self.piles_fresh = true;
                *piles_stale = false;
            }

            dc.SetTarget(&self.target);
            dc.BeginDraw();
            dc.Clear(Some(&CLEAR));
            if opacity > 0.0 {
                let (distant, nearby) = scene.flakes.split_at(scene.distant_count);
                painter.flakes(distant, opacity);
                dc.SetTransform(&Matrix3x2::identity());
                dc.DrawBitmap(
                    &self.piles,
                    None,
                    1.0,
                    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                    None,
                );
                painter.flakes(nearby, opacity);
                for clump in &scene.debris {
                    painter.sprite(
                        Kind::Dot,
                        (clump.x, clump.y),
                        clump.radius,
                        0.0,
                        clump.opacity(time) * opacity,
                    );
                }
                for pile in scene.piles.iter().filter(|pile| pile.present) {
                    painter.sparkles(pile, opacity * pile.reveal);
                }
                dc.SetTransform(&Matrix3x2::identity());
            }
            let ended = dc.EndDraw(None, None);
            dc.SetTarget(None::<&ID2D1Image>);
            ended?;
            self.swapchain.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        self.blank = opacity <= 0.0;
        Ok(())
    }
}

struct Painter<'a> {
    gfx: &'a Graphics,
    cache: &'a mut SpriteCache,
    sprites: &'a Sprites,
    config: &'a SnowConfig,
    time: f64,
    scale: f32,
    width: f32,
    height: f32,
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn turned(angle: f32, x: f32, y: f32) -> Matrix3x2 {
    let (sin, cos) = angle.sin_cos();
    Matrix3x2 {
        M11: cos,
        M12: sin,
        M21: -sin,
        M22: cos,
        M31: x - x * cos + y * sin,
        M32: y - x * sin - y * cos,
    }
}

impl Painter<'_> {
    fn flakes(&mut self, flakes: &[Flake], opacity: f32) {
        for flake in flakes {
            let squash = if matches!(flake.state, State::Landed { .. }) {
                0.85
            } else {
                1.0
            };
            let rotation = match flake.kind {
                Kind::Image(_) => flake.lean(),
                _ => flake.rotation,
            };
            self.sprite(
                flake.kind,
                (flake.x, flake.y),
                flake.radius * squash,
                rotation,
                flake.opacity(self.time) * opacity,
            );
        }
    }

    fn sprite(&mut self, kind: Kind, (x, y): (f32, f32), radius: f32, rotation: f32, opacity: f32) {
        let sprites = self.sprites;
        let Some((handle, half)) = sprites.flake(kind, radius, self.scale) else {
            return;
        };
        if x + half < 0.0 || x - half > self.width || y + half < 0.0 || y - half > self.height {
            return;
        }
        self.image(handle, (x, y), half, rotation, opacity);
    }

    fn image(
        &mut self,
        handle: &Handle,
        (x, y): (f32, f32),
        half: f32,
        rotation: f32,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let gfx = self.gfx;
        let Some(bitmap) = self.cache.get(gfx, handle) else {
            return;
        };
        let transform = if rotation == 0.0 {
            Matrix3x2::identity()
        } else {
            turned(rotation, x, y)
        };
        let bounds = D2D_RECT_F {
            left: x - half,
            top: y - half,
            right: x + half,
            bottom: y + half,
        };
        unsafe {
            gfx.dc.SetTransform(&transform);
            gfx.dc.DrawBitmap(
                bitmap,
                Some(&bounds),
                opacity.min(1.0),
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }

    fn sparkles(&mut self, pile: &Pile, opacity: f32) {
        let cells = (pile.width / SPARKLE_SPACING).ceil() as usize;
        for cell in 0..cells {
            let seed = (cell as f32 * 7.31 + pile.x * 0.013 + pile.y * 0.71) as f64;
            let clock = self.time * 0.35 + (noise3(seed, 1.5, 0.5) as f64 + 1.0) * 4.0;
            let cycle = clock.floor();
            let glow = (1.0 - ((clock - cycle) as f32 * 6.0 - 1.0).abs()).max(0.0);
            if glow <= 0.0 {
                continue;
            }
            let offset = (noise3(seed, cycle * 0.37, 9.5) + 1.0) * 0.5;
            let x = pile.x + (cell as f32 + offset) * SPARKLE_SPACING;
            let height = pile.height_at(x);
            if height < 2.5 || !pile.is_open_at(x) {
                continue;
            }
            let size = 5.0 + 4.0 * glow;
            let sprites = self.sprites;
            self.image(
                sprites.glint(),
                (x, pile.y - height + 1.5),
                size / 2.0,
                0.0,
                glow * opacity,
            );
        }
    }

    fn pile(&mut self, pile: &Pile, opacity: f32) -> Result<()> {
        let [r, g, b] = self.config.color.map(|channel| channel as f32 / 255.0);
        let lit = D2D1_COLOR_F {
            r,
            g,
            b,
            a: opacity,
        };
        let shaded = D2D1_COLOR_F {
            r: r * 0.78,
            g: g * 0.86,
            b: b * 0.97,
            a: opacity,
        };
        let span = SHADE_DEPTH + FEATHER;
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { a: 0.0, ..lit },
            },
            D2D1_GRADIENT_STOP {
                position: FEATHER / span,
                color: lit,
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: shaded,
            },
        ];
        let dc = &self.gfx.dc;
        let brush = unsafe {
            let collection = dc.CreateGradientStopCollection(
                &stops,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            )?;
            dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point(0.0, 0.0),
                    endPoint: point(0.0, span),
                },
                None,
                &collection,
            )?
        };

        let beyond = |i: usize| if pile.walled() { pile.bins[i] } else { 0.0 };
        let height = |i: usize| {
            let at = |j: usize| if pile.open[j] { pile.bins[j] } else { 0.0 };
            let before = if i > 0 { at(i - 1) } else { beyond(i) };
            let after = if i + 1 < pile.bins.len() {
                at(i + 1)
            } else {
                beyond(i)
            };
            0.25 * before + 0.5 * at(i) + 0.25 * after
        };

        let count = pile.bins.len();
        let base = pile.y + 0.5;
        let mut start = 0;
        while start < count {
            if !pile.open[start] {
                start += 1;
                continue;
            }
            let mut end = start;
            while end < count && pile.open[end] {
                end += 1;
            }

            let end_height = |i: usize| if pile.walled() { height(i) } else { 0.0 };
            let mut points = Vec::with_capacity((end - start) / 2 + 3);
            points.push((pile.x + start as f32 * BIN, pile.y - end_height(start)));
            for i in (start..end).step_by(2) {
                let (x, surface) = if i + 1 < end {
                    ((i + 1) as f32 * BIN, (height(i) + height(i + 1)) / 2.0)
                } else {
                    ((i as f32 + 0.5) * BIN, height(i))
                };
                points.push((pile.x + x, pile.y - surface));
            }
            points.push((
                (pile.x + end as f32 * BIN).min(pile.x + pile.width),
                pile.y - end_height(end - 1),
            ));

            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if pile.y - a.1 < 0.05 && pile.y - b.1 < 0.05 {
                    continue;
                }
                let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                let length = (ex * ex + ey * ey).sqrt().max(0.001);
                let (nx, ny) = (-ey / length, ex / length);
                let top_a = (a.0 - nx * FEATHER * 0.5, a.1 - ny * FEATHER * 0.5);
                let top_b = (b.0 - nx * FEATHER * 0.5, b.1 - ny * FEATHER * 0.5);
                unsafe {
                    brush.SetStartPoint(point(top_a.0, top_a.1));
                    brush.SetEndPoint(point(top_a.0 + nx * span, top_a.1 + ny * span));
                    let quad = self.gfx.factory.CreatePathGeometry()?;
                    let sink = quad.Open()?;
                    sink.BeginFigure(point(top_a.0, top_a.1), D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddLines(&[point(top_b.0, top_b.1), point(b.0, base), point(a.0, base)]);
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close()?;
                    dc.FillGeometry(&quad, &brush, None::<&ID2D1Brush>);
                }
            }
            start = end;
        }
        Ok(())
    }
}
