//! ZIPPOS Modo Apresentação — Overlay nativo Win32 transparente e click-through no PC do cliente.
//! Zero dependências externas extras (usa apenas user32/gdi32 + serde_json já presentes no RustDesk).
//! Recebe comandos JSON via canal da sessão remota (prefixo `__ZIPPOS_WB__:`) sem nunca abrir chat.

#![cfg(windows)]

use serde::Deserialize;
use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// ============================================================================
// Win32 FFI (user32 + gdi32)
// ============================================================================

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Size {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct BlendFunction {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [u32; 3],
}

#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: *mut c_void,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct Msg {
    hwnd: *mut c_void,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: *mut c_void,
        h_menu: *mut c_void,
        h_instance: *mut c_void,
        lp_param: *mut c_void,
    ) -> *mut c_void;
    fn DefWindowProcW(hwnd: *mut c_void, msg: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
    fn PeekMessageW(lp_msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(lp_msg: *const Msg) -> i32;
    fn DispatchMessageW(lp_msg: *const Msg) -> isize;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    fn UpdateLayeredWindow(
        hwnd: *mut c_void,
        hdc_dst: *mut c_void,
        ppt_dst: *const Point,
        psize: *const Size,
        hdc_src: *mut c_void,
        ppt_src: *const Point,
        cr_key: u32,
        pblend: *const BlendFunction,
        dw_flags: u32,
    ) -> i32;
    fn DrawTextW(hdc: *mut c_void, lpch_text: *const u16, cch_text: i32, lprc: *mut Rect, format: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut c_void,
        pbmi: *const BitmapInfo,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
    fn DeleteObject(ho: *mut c_void) -> i32;
    fn CreateFontW(
        c_height: i32,
        c_width: i32,
        c_escapement: i32,
        c_orientation: i32,
        c_weight: i32,
        b_italic: u32,
        b_underline: u32,
        b_strike_out: u32,
        i_char_set: u32,
        i_out_precision: u32,
        i_clip_precision: u32,
        i_quality: u32,
        i_pitch_and_family: u32,
        psz_face_name: *const u16,
    ) -> *mut c_void;
    fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
}

unsafe extern "system" fn wnd_proc(hwnd: *mut c_void, msg: u32, w: usize, l: isize) -> isize {
    DefWindowProcW(hwnd, msg, w, l)
}

// ============================================================================
// Modelo de comandos JSON recebidos do Técnico
// ============================================================================

#[derive(Clone, Debug, Deserialize)]
struct WbItem {
    kind: String, // "arrow" | "rect" | "circle" | "pen" | "highlighter" | "step" | "text" | "spotlight" | "check" | "cross"
    #[serde(default)]
    color: u32, // 0xRRGGBB
    #[serde(default)]
    x0: f32,
    #[serde(default)]
    y0: f32,
    #[serde(default)]
    x1: f32,
    #[serde(default)]
    y1: f32,
    #[serde(default)]
    pts: Vec<[f32; 2]>,
    #[serde(default)]
    num: u32,
    #[serde(default)]
    text: String,
}

#[derive(Debug, Deserialize)]
struct WbCommand {
    op: String, // "add" | "laser" | "undo" | "clear"
    #[serde(default)]
    item: Option<WbItem>,
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
    #[serde(default)]
    color: u32,
}

struct LaserPoint {
    x: f32,
    y: f32,
    color: u32,
    at: Instant,
}

struct WbState {
    items: Vec<WbItem>,
    laser: Vec<LaserPoint>,
    dirty: bool,
}

static STATE: OnceLock<Mutex<WbState>> = OnceLock::new();
static THREAD_STARTED: OnceLock<()> = OnceLock::new();

fn state() -> &'static Mutex<WbState> {
    STATE.get_or_init(|| {
        Mutex::new(WbState {
            items: Vec::new(),
            laser: Vec::new(),
            dirty: false,
        })
    })
}

fn ensure_overlay_thread() {
    THREAD_STARTED.get_or_init(|| {
        std::thread::spawn(overlay_thread_main);
    });
}

pub fn handle_wb_command(json_str: &str) {
    let Ok(cmd) = serde_json::from_str::<WbCommand>(json_str) else {
        return;
    };
    ensure_overlay_thread();
    if let Ok(mut st) = state().lock() {
        match cmd.op.as_str() {
            "add" => {
                if let Some(item) = cmd.item {
                    st.items.push(item);
                    st.dirty = true;
                }
            }
            "laser" => {
                st.laser.push(LaserPoint {
                    x: cmd.x,
                    y: cmd.y,
                    color: if cmd.color == 0 { 0xEF8123 } else { cmd.color },
                    at: Instant::now(),
                });
                if st.laser.len() > 45 {
                    let drop_n = st.laser.len() - 45;
                    st.laser.drain(0..drop_n);
                }
                st.dirty = true;
            }
            "undo" => {
                st.items.pop();
                st.dirty = true;
            }
            "clear" => {
                st.items.clear();
                st.laser.clear();
                st.dirty = true;
            }
            _ => {}
        }
    }
}

pub fn clear_all() {
    if let Some(m) = STATE.get() {
        if let Ok(mut st) = m.lock() {
            st.items.clear();
            st.laser.clear();
            st.dirty = true;
        }
    }
}

// ============================================================================
// Motor de desenho ARGB premultiplied + SDF anti-aliased
// ============================================================================

#[inline]
fn rgb_from_hex(hex: u32) -> (u8, u8, u8) {
    let c = if hex == 0 { 0xEF8123 } else { hex };
    (((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Compõe um pixel RGBA straight sobre buffer BGRA premultiplied (formato exigido por UpdateLayeredWindow).
#[inline]
fn blend_premul(buf: &mut [u8], w: i32, h: i32, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if x < 0 || y < 0 || x >= w || y >= h || a == 0 {
        return;
    }
    let idx = ((y * w + x) * 4) as usize;
    let sa = a as f32 / 255.0;
    let inv = 1.0 - sa;
    let sr = r as f32 * sa;
    let sg = g as f32 * sa;
    let sb = b as f32 * sa;

    buf[idx] = (sb + buf[idx] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 1] = (sg + buf[idx + 1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 2] = (sr + buf[idx + 2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 3] = (a as f32 + buf[idx + 3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
}

fn draw_disc_aa(buf: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, r: f32, col: (u8, u8, u8), alpha: u8) {
    let min_x = (cx - r - 2.0).floor().max(0.0) as i32;
    let max_x = (cx + r + 2.0).ceil().min((w - 1) as f32) as i32;
    let min_y = (cy - r - 2.0).floor().max(0.0) as i32;
    let max_y = (cy + r + 2.0).ceil().min((h - 1) as f32) as i32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - r;
            let cov = 1.0 - smoothstep(-0.75, 0.75, d);
            let a = (cov * alpha as f32) as u8;
            if a > 0 {
                blend_premul(buf, w, h, x, y, col.0, col.1, col.2, a);
            }
        }
    }
}

fn draw_segment_aa(buf: &mut [u8], w: i32, h: i32, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, col: (u8, u8, u8), alpha: u8) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    let pad = radius + 2.0;
    let min_x = (x0.min(x1) - pad).floor().max(0.0) as i32;
    let max_x = (x0.max(x1) + pad).ceil().min((w - 1) as f32) as i32;
    let min_y = (y0.min(y1) - pad).floor().max(0.0) as i32;
    let max_y = (y0.max(y1) + pad).ceil().min((h - 1) as f32) as i32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5 - x0;
            let py = y as f32 + 0.5 - y0;
            let t = if len2 > 0.001 { ((px * dx + py * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let d = (px - dx * t).hypot(py - dy * t) - radius;
            let cov = 1.0 - smoothstep(-0.75, 0.75, d);
            let a = (cov * alpha as f32) as u8;
            if a > 0 {
                blend_premul(buf, w, h, x, y, col.0, col.1, col.2, a);
            }
        }
    }
}

fn sd_triangle_local(u: f32, v: f32, tip_u: f32, base_u: f32, half_w: f32) -> f32 {
    let av = v.abs();
    let e0x = base_u - tip_u;
    let e0y = half_w;
    let px = u - tip_u;
    let py = av;
    let t0 = ((px * e0x + py * e0y) / (e0x * e0x + e0y * e0y).max(0.0001)).clamp(0.0, 1.0);
    let d0 = (px - e0x * t0).hypot(py - e0y * t0);
    let d1 = (u - base_u).hypot((av - half_w).max(0.0));
    let d = d0.min(d1);
    let inside = u <= tip_u && u >= base_u && av <= half_w * ((tip_u - u) / (tip_u - base_u).max(0.001));
    if inside { -d } else { d }
}

fn draw_arrow_sdf(buf: &mut [u8], w: i32, h: i32, x0: f32, y0: f32, x1: f32, y1: f32, col: (u8, u8, u8)) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = dx.hypot(dy);
    if len < 4.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let head_len = (36.0f32).min(len * 0.58);
    let head_hw = head_len * 0.50;
    let shaft_len = (len - head_len * 0.78).max(0.0);
    let pad = head_hw + 14.0;
    let min_x = (x0.min(x1) - pad).floor().max(0.0) as i32;
    let max_x = (x0.max(x1) + pad).ceil().min((w - 1) as f32) as i32;
    let min_y = (y0.min(y1) - pad).floor().max(0.0) as i32;
    let max_y = (y0.max(y1) + pad + 4.0).ceil().min((h - 1) as f32) as i32;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let rx = x as f32 + 0.5 - x0;
            let ry = y as f32 + 0.5 - y0;
            let u = rx * ux + ry * uy;
            let v = rx * nx + ry * ny;
            let t = if shaft_len > 0.1 { (u / shaft_len).clamp(0.0, 1.0) } else { 0.0 };
            let r_s = 3.0 + 3.5 * t;
            let d_shaft = (u - t * shaft_len).hypot(v) - r_s;
            let d_head = sd_triangle_local(u, v, len, len - head_len, head_hw);
            let d = d_shaft.min(d_head);
            if d > 4.5 {
                continue;
            }
            let out_a = ((1.0 - smoothstep(1.6, 3.2, d)) * 240.0) as u8;
            if out_a > 0 {
                blend_premul(buf, w, h, x, y, 255, 255, 255, out_a);
            }
            let fill_a = ((1.0 - smoothstep(-0.75, 0.75, d)) * 255.0) as u8;
            if fill_a > 0 {
                blend_premul(buf, w, h, x, y, col.0, col.1, col.2, fill_a);
            }
        }
    }
}

fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hx + r;
    let qy = (py - cy).abs() - hy + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn draw_rect_sdf(buf: &mut [u8], w: i32, h: i32, x0: f32, y0: f32, x1: f32, y1: f32, col: (u8, u8, u8)) {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0).abs() * 0.5).max(8.0);
    let hy = ((y1 - y0).abs() * 0.5).max(8.0);
    let rad = (10.0f32).min(hx.min(hy) * 0.45);
    let min_x = (cx - hx - 8.0).floor().max(0.0) as i32;
    let max_x = (cx + hx + 8.0).ceil().min((w - 1) as f32) as i32;
    let min_y = (cy - hy - 8.0).floor().max(0.0) as i32;
    let max_y = (cy + hy + 8.0).ceil().min((h - 1) as f32) as i32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, rad);
            if d < -3.0 {
                blend_premul(buf, w, h, x, y, col.0, col.1, col.2, 26);
                continue;
            }
            let ring = d.abs();
            if ring > 6.0 {
                continue;
            }
            let out_a = ((1.0 - smoothstep(3.6, 5.0, ring)) * 220.0) as u8;
            if out_a > 0 {
                blend_premul(buf, w, h, x, y, 255, 255, 255, out_a);
            }
            let fa = ((1.0 - smoothstep(2.0, 3.4, ring)) * 255.0) as u8;
            if fa > 0 {
                blend_premul(buf, w, h, x, y, col.0, col.1, col.2, fa);
            }
        }
    }
}

fn draw_circle_sdf(buf: &mut [u8], w: i32, h: i32, x0: f32, y0: f32, x1: f32, y1: f32, col: (u8, u8, u8)) {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let rx = ((x1 - x0).abs() * 0.5).max(10.0);
    let ry = ((y1 - y0).abs() * 0.5).max(10.0);
    let min_x = (cx - rx - 8.0).floor().max(0.0) as i32;
    let max_x = (cx + rx + 8.0).ceil().min((w - 1) as f32) as i32;
    let min_y = (cy - ry - 8.0).floor().max(0.0) as i32;
    let max_y = (cy + ry + 8.0).ceil().min((h - 1) as f32) as i32;
    let avg_r = (rx + ry) * 0.5;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let nx = (x as f32 + 0.5 - cx) / rx;
            let ny = (y as f32 + 0.5 - cy) / ry;
            let d = (nx.hypot(ny) - 1.0) * avg_r;
            if d < -3.0 {
                blend_premul(buf, w, h, x, y, col.0, col.1, col.2, 24);
                continue;
            }
            let ring = d.abs();
            if ring > 6.0 {
                continue;
            }
            let out_a = ((1.0 - smoothstep(3.6, 5.0, ring)) * 220.0) as u8;
            if out_a > 0 {
                blend_premul(buf, w, h, x, y, 255, 255, 255, out_a);
            }
            let fa = ((1.0 - smoothstep(2.0, 3.4, ring)) * 255.0) as u8;
            if fa > 0 {
                blend_premul(buf, w, h, x, y, col.0, col.1, col.2, fa);
            }
        }
    }
}

fn draw_spotlight(buf: &mut [u8], w: i32, h: i32, x0: f32, y0: f32, x1: f32, y1: f32) {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0).abs() * 0.5).max(24.0);
    let hy = ((y1 - y0).abs() * 0.5).max(24.0);
    let rad = (14.0f32).min(hx.min(hy) * 0.45);
    for y in 0..h {
        for x in 0..w {
            let d = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, rad);
            if d > 0.0 {
                let a = (smoothstep(0.0, 10.0, d) * 140.0) as u8;
                blend_premul(buf, w, h, x, y, 6, 16, 26, a);
            } else if d > -4.0 {
                let fa = ((1.0 - smoothstep(0.0, 3.5, d.abs())) * 245.0) as u8;
                blend_premul(buf, w, h, x, y, 239, 129, 35, fa);
            }
        }
    }
}

/// Renderiza texto nítido (suporta acentos PT-BR via Segoe UI Bold) usando GDI em buffer auxiliar
/// e compõe com alpha perfeito sobre o buffer premultiplied!
unsafe fn draw_gdi_text_box(
    buf: &mut [u8],
    w: i32,
    h: i32,
    cx: i32,
    cy: i32,
    text: &str,
    font_px: i32,
    box_bg: Option<(u8, u8, u8, u8)>,
    border_col: Option<(u8, u8, u8)>,
    text_col: (u8, u8, u8),
) {
    if text.is_empty() {
        return;
    }
    let bw = ((text.chars().count() as i32) * (font_px * 6 / 10) + 32).clamp(44, (w - 40).max(60));
    let bh = (font_px + 18).clamp(32, 120);
    let bx0 = (cx - bw / 2).clamp(4, (w - bw - 4).max(4));
    let by0 = (cy - bh / 2).clamp(4, (h - bh - 4).max(4));

    if let Some((br, bg, bb, ba)) = box_bg {
        let fcx = bx0 as f32 + bw as f32 * 0.5;
        let fcy = by0 as f32 + bh as f32 * 0.5;
        let fhx = bw as f32 * 0.5;
        let fhy = bh as f32 * 0.5;
        for y in (by0 - 2).max(0)..=(by0 + bh + 2).min(h - 1) {
            for x in (bx0 - 2).max(0)..=(bx0 + bw + 2).min(w - 1) {
                let d = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, fcx, fcy, fhx, fhy, 8.0);
                if d <= 0.0 {
                    blend_premul(buf, w, h, x, y, br, bg, bb, ba);
                }
                if let Some((or, og, ob)) = border_col {
                    if d.abs() < 2.2 {
                        let a = ((1.0 - smoothstep(1.0, 2.2, d.abs())) * 240.0) as u8;
                        blend_premul(buf, w, h, x, y, or, og, ob, a);
                    }
                }
            }
        }
    }

    let hdc_screen = GetDC(ptr::null_mut());
    if hdc_screen.is_null() {
        return;
    }
    let hdc_txt = CreateCompatibleDC(hdc_screen);
    let bmi = BitmapInfo {
        bmi_header: BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: bw,
            bi_height: -bh,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        bmi_colors: [0; 3],
    };
    let mut bits: *mut c_void = ptr::null_mut();
    let hbm = CreateDIBSection(hdc_txt, &bmi, 0, &mut bits, ptr::null_mut(), 0);
    if !hbm.is_null() && !bits.is_null() {
        let old_bm = SelectObject(hdc_txt, hbm);
        ptr::write_bytes(bits as *mut u8, 0, (bw * bh * 4) as usize);
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let hfont = CreateFontW(-font_px, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
        let old_f = SelectObject(hdc_txt, hfont);
        SetBkMode(hdc_txt, 1); // TRANSPARENT
        SetTextColor(hdc_txt, 0x00FFFFFF); // Branco sobre fundo preto -> luminância = alpha!
        let mut rc = Rect { left: 0, top: 0, right: bw, bottom: bh };
        let wtext: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(hdc_txt, wtext.as_ptr(), wtext.len() as i32, &mut rc, 0x25); // DT_CENTER | DT_VCENTER | DT_SINGLELINE

        let src = std::slice::from_raw_parts(bits as *const u8, (bw * bh * 4) as usize);
        for ty in 0..bh {
            for tx in 0..bw {
                let sidx = ((ty * bw + tx) * 4) as usize;
                let lum = src[sidx].max(src[sidx + 1]).max(src[sidx + 2]);
                if lum > 8 {
                    blend_premul(buf, w, h, bx0 + tx, by0 + ty, text_col.0, text_col.1, text_col.2, lum);
                }
            }
        }
        SelectObject(hdc_txt, old_f);
        DeleteObject(hfont);
        SelectObject(hdc_txt, old_bm);
        DeleteObject(hbm);
    }
    DeleteDC(hdc_txt);
    ReleaseDC(ptr::null_mut(), hdc_screen);
}

fn render_all(buf: &mut [u8], w: i32, h: i32, items: &[WbItem], laser: &[LaserPoint]) {
    buf.fill(0);
    let fw = w as f32;
    let fh = h as f32;

    // 1. Holofotes primeiro (escurecem o fundo antes das setas/textos)
    for it in items {
        if it.kind == "spotlight" {
            draw_spotlight(buf, w, h, it.x0 * fw, it.y0 * fh, it.x1 * fw, it.y1 * fh);
        }
    }

    // 2. Demais anotações
    for it in items {
        let col = rgb_from_hex(it.color);
        match it.kind.as_str() {
            "arrow" => draw_arrow_sdf(buf, w, h, it.x0 * fw, it.y0 * fh, it.x1 * fw, it.y1 * fh, col),
            "rect" => draw_rect_sdf(buf, w, h, it.x0 * fw, it.y0 * fh, it.x1 * fw, it.y1 * fh, col),
            "circle" => draw_circle_sdf(buf, w, h, it.x0 * fw, it.y0 * fh, it.x1 * fw, it.y1 * fh, col),
            "pen" => {
                for pair in it.pts.windows(2) {
                    draw_segment_aa(buf, w, h, pair[0][0] * fw, pair[0][1] * fh, pair[1][0] * fw, pair[1][1] * fh, 3.0, col, 255);
                }
            }
            "highlighter" => {
                for pair in it.pts.windows(2) {
                    draw_segment_aa(buf, w, h, pair[0][0] * fw, pair[0][1] * fh, pair[1][0] * fw, pair[1][1] * fh, 11.0, col, 105);
                }
            }
            "step" => {
                let cx = it.x0 * fw;
                let cy = it.y0 * fh;
                draw_disc_aa(buf, w, h, cx, cy, 20.0, (255, 255, 255), 245);
                draw_disc_aa(buf, w, h, cx, cy, 17.5, col, 255);
                unsafe {
                    draw_gdi_text_box(buf, w, h, cx as i32, cy as i32, &it.num.to_string(), 22, None, None, (255, 255, 255));
                }
            }
            "text" => {
                unsafe {
                    draw_gdi_text_box(
                        buf,
                        w,
                        h,
                        (it.x0 * fw) as i32,
                        (it.y0 * fh) as i32,
                        &it.text,
                        22,
                        Some((10, 31, 48, 230)),
                        Some(col),
                        (255, 255, 255),
                    );
                }
            }
            "check" => {
                let cx = it.x0 * fw;
                let cy = it.y0 * fh;
                draw_disc_aa(buf, w, h, cx, cy, 22.0, (255, 255, 255), 245);
                draw_disc_aa(buf, w, h, cx, cy, 19.0, (34, 197, 94), 255);
                draw_segment_aa(buf, w, h, cx - 8.0, cy + 1.0, cx - 2.0, cy + 7.0, 2.8, (255, 255, 255), 255);
                draw_segment_aa(buf, w, h, cx - 2.0, cy + 7.0, cx + 10.0, cy - 7.0, 2.8, (255, 255, 255), 255);
            }
            "cross" => {
                let cx = it.x0 * fw;
                let cy = it.y0 * fh;
                draw_disc_aa(buf, w, h, cx, cy, 22.0, (255, 255, 255), 245);
                draw_disc_aa(buf, w, h, cx, cy, 19.0, (239, 68, 68), 255);
                draw_segment_aa(buf, w, h, cx - 8.0, cy - 8.0, cx + 8.0, cy + 8.0, 2.8, (255, 255, 255), 255);
                draw_segment_aa(buf, w, h, cx + 8.0, cy - 8.0, cx - 8.0, cy + 8.0, 2.8, (255, 255, 255), 255);
            }
            _ => {}
        }
    }

    // 3. Ponteiro Laser com rastro que desaparece em 1.5s
    let now = Instant::now();
    for pair in laser.windows(2) {
        let age = now.saturating_duration_since(pair[1].at).as_secs_f32();
        let fade = (1.0 - age / 1.5).clamp(0.0, 1.0);
        if fade > 0.02 {
            let c = rgb_from_hex(pair[1].color);
            draw_segment_aa(buf, w, h, pair[0].x * fw, pair[0].y * fh, pair[1].x * fw, pair[1].y * fh, 5.0 * fade, c, (fade * 210.0) as u8);
        }
    }
    if let Some(last) = laser.last() {
        let age = now.saturating_duration_since(last.at).as_secs_f32();
        let fade = (1.0 - age / 1.5).clamp(0.0, 1.0);
        if fade > 0.02 {
            let c = rgb_from_hex(last.color);
            draw_disc_aa(buf, w, h, last.x * fw, last.y * fh, 13.0, c, (fade * 95.0) as u8);
            draw_disc_aa(buf, w, h, last.x * fw, last.y * fh, 6.5, (255, 255, 255), (fade * 255.0) as u8);
            draw_disc_aa(buf, w, h, last.x * fw, last.y * fh, 4.5, c, (fade * 255.0) as u8);
        }
    }
}

fn overlay_thread_main() {
    unsafe {
        let class_name: Vec<u16> = "ZipposWhiteboardOverlay\0".encode_utf16().collect();
        let wc = WndClassW {
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: ptr::null_mut(),
            h_icon: ptr::null_mut(),
            h_cursor: ptr::null_mut(),
            hbr_background: ptr::null_mut(),
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let w = GetSystemMetrics(0).max(640); // SM_CXSCREEN
        let h = GetSystemMetrics(1).max(480); // SM_CYSCREEN
        // WS_EX_LAYERED | WS_EX_TRANSPARENT (click-through!) | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
        let ex_style = 0x0008_0000 | 0x0000_0020 | 0x0000_0008 | 0x0000_0080 | 0x0800_0000;
        let style = 0x8000_0000u32; // WS_POPUP
        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            class_name.as_ptr(),
            style,
            0,
            0,
            w,
            h,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        if hwnd.is_null() {
            return;
        }

        let hdc_screen = GetDC(ptr::null_mut());
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: 0,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0; 3],
        };
        let mut bits_ptr: *mut c_void = ptr::null_mut();
        let hbm = CreateDIBSection(hdc_mem, &bmi, 0, &mut bits_ptr, ptr::null_mut(), 0);
        if hbm.is_null() || bits_ptr.is_null() {
            return;
        }
        SelectObject(hdc_mem, hbm);

        let mut visible = false;
        let mut msg = std::mem::zeroed::<Msg>();

        loop {
            while PeekMessageW(&mut msg, hwnd, 0, 0, 1) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let mut need_draw = false;
            let mut has_content = false;
            let mut snapshot_items: Vec<WbItem> = Vec::new();
            let mut snapshot_laser: Vec<LaserPoint> = Vec::new();

            if let Ok(mut st) = state().lock() {
                let now = Instant::now();
                let before = st.laser.len();
                st.laser.retain(|lp| now.saturating_duration_since(lp.at) < Duration::from_millis(1500));
                if !st.laser.is_empty() || st.laser.len() != before {
                    st.dirty = true;
                }
                if st.dirty {
                    st.dirty = false;
                    need_draw = true;
                    has_content = !st.items.is_empty() || !st.laser.is_empty();
                    if has_content {
                        snapshot_items = st.items.clone();
                        for lp in &st.laser {
                            snapshot_laser.push(LaserPoint {
                                x: lp.x,
                                y: lp.y,
                                color: lp.color,
                                at: lp.at,
                            });
                        }
                    }
                }
            }

            if need_draw {
                if has_content {
                    if !visible {
                        ShowWindow(hwnd, 8); // SW_SHOWNA (mostra sem roubar foco!)
                        visible = true;
                    }
                    let buf = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (w * h * 4) as usize);
                    render_all(buf, w, h, &snapshot_items, &snapshot_laser);
                    let pt_dst = Point { x: 0, y: 0 };
                    let sz = Size { cx: w, cy: h };
                    let pt_src = Point { x: 0, y: 0 };
                    let blend = BlendFunction {
                        blend_op: 0, // AC_SRC_OVER
                        blend_flags: 0,
                        source_constant_alpha: 255,
                        alpha_format: 1, // AC_SRC_ALPHA
                    };
                    UpdateLayeredWindow(hwnd, hdc_screen, &pt_dst, &sz, hdc_mem, &pt_src, 0, &blend, 2); // ULW_ALPHA
                } else if visible {
                    ShowWindow(hwnd, 0); // SW_HIDE
                    visible = false;
                }
            }

            std::thread::sleep(Duration::from_millis(if visible { 30 } else { 80 }));
        }
    }
}
