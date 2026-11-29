use crate::battery::{Charge, Reading};
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
            CreateCompatibleDC, CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DeleteDC,
            DeleteObject, FW_SEMIBOLD, GdiFlush, GetMonitorInfoW, HBITMAP, HDC, HFONT, HGDIOBJ,
            MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow, SelectObject, SetBkMode,
            SetTextColor, TRANSPARENT, TextOutW,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, GA_ROOT,
                GetAncestor, GetClassNameW, GetWindowRect, HTTRANSPARENT, IsWindow,
                IsWindowVisible, MA_NOACTIVATE, MONITORINFOF_PRIMARY, RegisterClassW, SW_HIDE,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos,
                ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_MOUSEACTIVATE, WM_NCHITTEST,
                WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
                WS_POPUP, WindowFromPoint,
            },
        },
    },
    core::w,
};

const CLASS: *const u16 = w!("MadHubBatteryStrip");
const SETTLE: Duration = Duration::from_millis(350);

#[derive(Default)]
pub struct Strip {
    owner: HWND,
    surface: Surface,
}

#[derive(Default)]
struct Surface {
    hwnd: HWND,
    frame: Option<Frame>,
    stability: Stability,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Placement {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    dpi: u32,
}

#[derive(Default)]
struct Stability {
    covered_since: Option<Instant>,
    candidate: Option<(Placement, Instant)>,
}

impl Stability {
    fn should_hide(&mut self, observed: bool, now: Instant) -> bool {
        if observed {
            self.covered_since = None;
            return false;
        }
        self.candidate = None;
        now.duration_since(*self.covered_since.get_or_insert(now)) >= SETTLE
    }

    fn accepts(&mut self, current: Option<Placement>, next: Placement, now: Instant) -> bool {
        if current.is_none() || current == Some(next) {
            self.candidate = None;
            return true;
        }
        if let Some((candidate, first)) = self.candidate
            && candidate == next
        {
            return now.duration_since(first) >= SETTLE;
        }
        self.candidate = Some((next, now));
        false
    }
}

#[cfg(test)]
#[test]
fn transient_taskbar_changes_leave_the_strip_in_place() {
    let start = Instant::now();
    let mut state = Stability::default();
    assert!(!state.should_hide(false, start));
    assert!(!state.should_hide(false, start + Duration::from_millis(200)));
    assert!(!state.should_hide(true, start + Duration::from_millis(260)));
    assert!(!state.should_hide(false, start + Duration::from_millis(300)));
    assert!(state.should_hide(false, start + Duration::from_millis(660)));

    let current = Placement {
        x: 100,
        y: 800,
        width: 135,
        height: 26,
        dpi: 96,
    };
    let shift = Placement { x: 102, ..current };
    assert!(!state.accepts(Some(current), shift, start));
    assert!(state.accepts(Some(current), current, start + Duration::from_millis(200)));
    let second = start + Duration::from_secs(1);
    assert!(!state.accepts(Some(current), shift, second));
    assert!(state.accepts(Some(current), shift, second + SETTLE));
}

#[derive(Clone, PartialEq, Eq)]
struct Item {
    charge: Charge,
    stale: bool,
    disconnected: bool,
    glyph: Glyph,
}

impl Item {
    fn text(&self) -> String {
        match self.charge {
            Charge::Level { level, .. } => format!("{level}%"),
            Charge::Usb => "USB".into(),
            Charge::Unavailable => "—".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Glyph {
    Kysona,
    Delux,
    Other,
}

#[derive(PartialEq, Eq)]
struct Frame {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    dpi: u32,
    light: bool,
    compact: bool,
    items: Vec<Item>,
}

impl Frame {
    fn placement(&self) -> Placement {
        Placement {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            dpi: self.dpi,
        }
    }
}

impl Strip {
    pub fn update(&mut self, readings: &[Reading]) {
        let items: Vec<_> = readings
            .iter()
            .map(|reading| Item {
                charge: reading.charge,
                stale: reading.taskbar_stale(),
                disconnected: reading.connection == "Desconectado",
                glyph: match reading.id.as_str() {
                    "kysona-m600" => Glyph::Kysona,
                    "delux-m800" => Glyph::Delux,
                    _ => Glyph::Other,
                },
            })
            .collect();
        let taskbar = preferred_taskbar();
        if taskbar != self.owner {
            self.surface = Surface::default();
            self.owner = taskbar;
        }
        self.surface
            .update(taskbar, layout(taskbar, &items, lights_on()));
    }
}

fn preferred_taskbar() -> HWND {
    unsafe {
        let mut previous = null_mut();
        loop {
            let secondary =
                FindWindowExW(null_mut(), previous, w!("Shell_SecondaryTrayWnd"), null());
            if secondary.is_null() || secondary == previous {
                break;
            }
            if monitor_info(secondary)
                .is_some_and(|monitor| monitor.dwFlags & MONITORINFOF_PRIMARY == 0)
                && IsWindowVisible(secondary) != 0
            {
                return secondary;
            }
            previous = secondary;
        }
        FindWindowExW(null_mut(), null_mut(), w!("Shell_TrayWnd"), null())
    }
}

fn monitor_info(window: HWND) -> Option<MONITORINFO> {
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONULL) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    (!monitor.is_null() && unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then_some(info)
}

impl Surface {
    fn update(&mut self, taskbar: HWND, frame: Option<Frame>) {
        let now = Instant::now();
        if self.stability.should_hide(frame.is_some(), now) {
            if !self.hwnd.is_null() && unsafe { IsWindowVisible(self.hwnd) } != 0 {
                unsafe {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            return;
        }
        let Some(frame) = frame else {
            return;
        };
        if self.hwnd.is_null() || unsafe { IsWindow(self.hwnd) } == 0 {
            self.hwnd = create(taskbar);
            self.frame = None;
        }
        if self.hwnd.is_null() {
            return;
        }
        if !self.stability.accepts(
            self.frame.as_ref().map(Frame::placement),
            frame.placement(),
            now,
        ) {
            return;
        }
        if self.frame.as_ref() != Some(&frame) {
            if !render(self.hwnd, &frame) {
                return;
            }
            self.frame = Some(frame);
        }
        if unsafe { IsWindowVisible(self.hwnd) } == 0 {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_SHOWWINDOW,
                );
            }
        }
    }

    fn destroy(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
            self.hwnd = null_mut();
        }
        self.frame = None;
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.destroy();
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn create(taskbar: HWND) -> HWND {
    // Let Windows keep each strip in front of its own taskbar when Explorer
    // changes the stacking order during clicks or focus switches.
    unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: module,
            lpszClassName: CLASS,
            lpfnWndProc: Some(procedure),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
            CLASS,
            w!("Bateria dos periféricos"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            taskbar,
            null_mut(),
            module,
            null(),
        )
    }
}

#[cfg(test)]
#[test]
fn raising_either_owner_keeps_the_battery_in_front() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GW_OWNER, GetWindow, HWND_TOPMOST,
    };

    let mut pairs = Vec::new();
    for _ in 0..2 {
        let owner = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                320,
                40,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        assert!(!owner.is_null());
        let strip = Surface {
            hwnd: create(owner),
            frame: None,
            stability: Stability::default(),
        };
        pairs.push((owner, strip));
    }
    let results: Vec<_> = [1, 0, 1, 0]
        .into_iter()
        .map(|index| unsafe {
            let (owner, strip) = &pairs[index];
            let raised = SetWindowPos(
                *owner,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            ) != 0;
            let owner_matches = GetWindow(strip.hwnd, GW_OWNER) == *owner;
            let mut previous = GetWindow(*owner, GW_HWNDPREV);
            for _ in 0..128 {
                if previous == strip.hwnd || previous.is_null() {
                    break;
                }
                previous = GetWindow(previous, GW_HWNDPREV);
            }
            raised && owner_matches && !strip.hwnd.is_null() && previous == strip.hwnd
        })
        .collect();
    for (owner, strip) in pairs {
        drop(strip);
        unsafe {
            DestroyWindow(owner);
        }
    }
    assert!(results.into_iter().all(|paired| paired));
}

fn rect(window: HWND) -> Option<RECT> {
    let mut bounds = RECT::default();
    (!window.is_null()
        && unsafe { IsWindowVisible(window) != 0 && GetWindowRect(window, &mut bounds) != 0 })
    .then_some(bounds)
}

fn scale(dpi: u32, px: i32) -> i32 {
    (px * dpi as i32 + 48) / 96
}

fn pill_width(compact: bool) -> i32 {
    if compact { 56 } else { 65 }
}

fn strip_width(dpi: u32, count: usize, compact: bool) -> i32 {
    scale(dpi, pill_width(compact)) * count as i32 + scale(dpi, 5) * count.saturating_sub(1) as i32
}

fn layout(parent: HWND, source: &[Item], light: bool) -> Option<Frame> {
    let mut items = source.to_vec();
    let taskbar = rect(parent)?;
    let dpi = unsafe { GetDpiForWindow(parent) }.clamp(96, 384);
    let px = |value| scale(dpi, value);
    let height = taskbar.bottom - taskbar.top;
    if !(px(26)..=px(110)).contains(&height) || taskbar.right <= taskbar.left {
        return None;
    }
    let screen = monitor_info(parent)?.rcMonitor;
    if taskbar.top < screen.top || taskbar.bottom > screen.bottom {
        return None;
    }

    let child = |class| rect(unsafe { FindWindowExW(parent, null_mut(), class, null()) });
    let tray_left = child(w!("TrayNotifyWnd"))
        .or_else(|| child(w!("ClockButton")))
        .filter(|bounds| {
            bounds.left > taskbar.left && bounds.left < taskbar.right && bounds.top < taskbar.bottom
        })
        .map_or_else(|| taskbar.right - px(104), |bounds| bounds.left);
    let right = tray_left - px(5);
    let left = child(w!("ReBarWindow32"))
        .or_else(|| child(w!("WorkerW")))
        .filter(|bounds| bounds.right > bounds.left && bounds.right < right)
        .map_or(taskbar.left, |bounds| bounds.right)
        + px(8);

    let compact = strip_width(dpi, items.len().min(2), false) > right - left;
    let mut width = strip_width(dpi, items.len(), compact);
    while width > right - left && !items.is_empty() {
        items.pop();
        width = strip_width(dpi, items.len(), compact);
    }
    if items.is_empty() {
        return None;
    }
    let strip_height = px(26);
    let y = taskbar.top + (height - strip_height) / 2;
    // A tooltip or menu can briefly cover one point while the taskbar is still up.
    let shell_visible = [
        taskbar.left + px(16),
        taskbar.left + (taskbar.right - taskbar.left) / 2,
        right - width / 2,
        taskbar.right - px(18),
    ]
    .into_iter()
    .any(|x| {
        let point = POINT {
            x,
            y: y + strip_height / 2,
        };
        let top = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
        top == parent || (!top.is_null() && is_strip(top))
    });
    if !shell_visible {
        return None;
    }
    Some(Frame {
        x: right - width,
        y,
        width,
        height: strip_height,
        dpi,
        light,
        compact,
        items,
    })
}

fn is_strip(window: HWND) -> bool {
    let mut name = [0u16; 32];
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    length > 0 && String::from_utf16_lossy(&name[..length as usize]) == "MadHubBatteryStrip"
}

fn lights_on() -> bool {
    let mut value = 0u32;
    let mut bytes = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut bytes,
        );
    }
    value == 1
}

struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    old_bitmap: HGDIOBJ,
    old_font: HGDIOBJ,
    pixels: *mut u8,
}

impl Canvas {
    fn new(frame: &Frame) -> Option<Self> {
        let mut canvas = Self {
            dc: unsafe { CreateCompatibleDC(null_mut()) },
            bitmap: null_mut(),
            font: null_mut(),
            old_bitmap: null_mut(),
            old_font: null_mut(),
            pixels: null_mut(),
        };
        if canvas.dc.is_null() {
            return None;
        }
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: frame.width,
                    biHeight: -frame.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = null_mut();
            canvas.bitmap =
                CreateDIBSection(canvas.dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if canvas.bitmap.is_null() || pixels.is_null() {
                return None;
            }
            canvas.old_bitmap = SelectObject(canvas.dc, canvas.bitmap);
            canvas.pixels = pixels.cast();
            canvas
                .pixels
                .write_bytes(0, (frame.width * frame.height * 4) as usize);
            canvas.font = CreateFontW(
                -scale(frame.dpi, 12),
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                1,
                0,
                0,
                u32::from(ANTIALIASED_QUALITY),
                0,
                w!("Consolas"),
            );
            if canvas.font.is_null() {
                return None;
            }
            canvas.old_font = SelectObject(canvas.dc, canvas.font);
            SetTextColor(canvas.dc, 0x00ffffff);
            SetBkMode(canvas.dc, TRANSPARENT as i32);
        }
        Some(canvas)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if !self.old_font.is_null() {
                SelectObject(self.dc, self.old_font);
            }
            if !self.old_bitmap.is_null() {
                SelectObject(self.dc, self.old_bitmap);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

pub(crate) fn rounded_distance(
    [x, y]: [f32; 2],
    [left, top, width, height]: [f32; 4],
    radius: f32,
) -> f32 {
    let dx = (x - left - width / 2.0).abs() - (width / 2.0 - radius);
    let dy = (y - top - height / 2.0).abs() - (height / 2.0 - radius);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
}

pub(crate) fn line_distance([x, y]: [f32; 2], [ax, ay]: [f32; 2], [bx, by]: [f32; 2]) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - ax - t * dx).hypot(y - ay - t * dy)
}

fn over(pixel: &mut [u8], rgb: [u8; 3], coverage: f32) {
    let alpha = (coverage.clamp(0.0, 1.0) * 255.0).round() as u16;
    let inverse = 255 - alpha;
    for (channel, color) in pixel.iter_mut().take(3).zip(rgb.into_iter().rev()) {
        *channel = ((u16::from(color) * alpha + u16::from(*channel) * inverse + 127) / 255) as u8;
    }
    pixel[3] = (alpha + (u16::from(pixel[3]) * inverse + 127) / 255) as u8;
}

fn paint_pill(row: &mut [u8], y: f32, factor: f32, item: &Item, compact: bool, light: bool) {
    let width = pill_width(compact) as f32;
    let accent = match item.glyph {
        Glyph::Kysona => [122, 192, 255],
        Glyph::Delux => [157, 213, 133],
        Glyph::Other => [193, 202, 211],
    };
    let muted = if item.disconnected {
        0.48
    } else if item.stale {
        0.59
    } else if item.charge == Charge::Unavailable {
        0.67
    } else {
        1.0
    };
    let edge = |distance: f32| (0.5 - distance / factor).clamp(0.0, 1.0);
    let graphite = if light { [40, 45, 50] } else { [35, 39, 44] };
    let level = match item.charge {
        Charge::Level { level, .. } => Some(f32::from(level.min(100)) / 100.0),
        _ => None,
    };
    let charging = matches!(item.charge, Charge::Level { charging: true, .. });
    let track_width = width - 27.0;
    for (column, pixel) in row.chunks_exact_mut(4).enumerate() {
        let point = [(column as f32 + 0.5) * factor, y];
        let mask = f32::from(pixel[0]) / 255.0;
        pixel.fill(0);
        over(
            pixel,
            graphite,
            0.84 * edge(rounded_distance(point, [0.0, 0.6, width, 24.8], 10.0)),
        );
        let glyph = match item.glyph {
            Glyph::Other => rounded_distance(point, [6.5, 8.3, 10.0, 7.0], 1.8).abs() - 0.60,
            _ => rounded_distance(point, [6.8, 5.0, 10.2, 14.0], 4.8).abs() - 0.60,
        };
        over(pixel, accent, muted * edge(glyph));
        if item.glyph != Glyph::Other && !item.disconnected {
            over(
                pixel,
                accent,
                muted * edge(line_distance(point, [11.9, 6.4], [11.9, 9.5]) - 0.57),
            );
        }
        if item.disconnected {
            over(
                pixel,
                accent,
                muted * edge(line_distance(point, [6.0, 18.7], [17.8, 5.3]) - 0.56),
            );
        }
        if let Some(level) = level {
            over(
                pixel,
                [111, 122, 135],
                0.39 * edge(rounded_distance(point, [21.0, 20.7, track_width, 1.6], 0.8)),
            );
            let fill = level * track_width;
            if fill > 0.0 {
                over(
                    pixel,
                    accent,
                    muted
                        * edge(rounded_distance(
                            point,
                            [21.0, 20.7, fill, 1.6],
                            (fill / 2.0).min(0.8),
                        )),
                );
            }
        }
        if charging {
            let x = width - 6.3;
            let a = [x + 0.8, 6.4];
            let b = [x - 2.5, 12.1];
            let c = [x + 1.1, 11.6];
            let d = [x - 1.0, 16.3];
            let bolt = line_distance(point, a, b)
                .min(line_distance(point, b, c))
                .min(line_distance(point, c, d));
            over(pixel, accent, muted * edge(bolt - 0.66));
        }
        over(pixel, [247, 249, 251], mask * muted);
    }
}

#[cfg(test)]
#[test]
fn capsule_track_shows_half_charge_and_unavailable_leaves_it_empty() {
    let mut item = Item {
        charge: Charge::Level {
            level: 50,
            charging: false,
        },
        stale: false,
        disconnected: false,
        glyph: Glyph::Kysona,
    };
    let mut row = vec![0; pill_width(false) as usize * 4];
    paint_pill(&mut row, 21.5, 1.0, &item, false, false);
    assert!(row[24 * 4] > row[47 * 4] + 60);
    item.charge = Charge::Unavailable;
    item.disconnected = true;
    row.fill(0);
    paint_pill(&mut row, 21.5, 1.0, &item, false, false);
    assert_eq!(&row[24 * 4..25 * 4], &row[47 * 4..48 * 4]);
}

fn render(window: HWND, frame: &Frame) -> bool {
    let Some(canvas) = Canvas::new(frame) else {
        return false;
    };
    let px = |value| scale(frame.dpi, value);
    let width = px(pill_width(frame.compact));
    let stride = width + px(5);
    unsafe {
        for (index, item) in frame.items.iter().enumerate() {
            let text = item.text().encode_utf16().collect::<Vec<_>>();
            TextOutW(
                canvas.dc,
                index as i32 * stride + px(21),
                px(3),
                text.as_ptr(),
                text.len() as i32,
            );
        }
        GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(
            canvas.pixels,
            (frame.width * frame.height * 4) as usize,
        );
        let factor = 96.0 / frame.dpi as f32;
        for (y, row) in pixels
            .chunks_exact_mut(frame.width as usize * 4)
            .enumerate()
        {
            for (index, item) in frame.items.iter().enumerate() {
                let start = index * stride as usize * 4;
                paint_pill(
                    &mut row[start..start + width as usize * 4],
                    (y as f32 + 0.5) * factor,
                    factor,
                    item,
                    frame.compact,
                    frame.light,
                );
            }
        }
        let point = POINT {
            x: frame.x,
            y: frame.y,
        };
        let size = SIZE {
            cx: frame.width,
            cy: frame.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            window,
            null_mut(),
            &point,
            &size,
            canvas.dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}
