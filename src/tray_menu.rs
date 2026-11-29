use crate::{mice::Tab, settings::Profile};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DT_END_ELLIPSIS, DT_LEFT,
            DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint,
            FillRect, GetMonitorInfoW, HDC, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{SetFocus, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW,
                HWND_TOPMOST, RegisterClassW, SW_HIDE, SWP_SHOWWINDOW, SetForegroundWindow,
                SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_KEYDOWN,
                WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    core::w,
};

pub struct Notice {
    hwnd: HWND,
    text: Box<RefCell<String>>,
    expires: Option<Instant>,
}

impl Notice {
    pub fn new() -> Option<Self> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{WS_EX_NOACTIVATE, WS_EX_TRANSPARENT};
        let text = Box::new(RefCell::new(String::new()));
        let hwnd = unsafe {
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: module,
                lpszClassName: w!("MadHubProfileNotice"),
                lpfnWndProc: Some(notice_proc),
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                class.lpszClassName,
                w!("Perfil aplicado ao AK680 MAX"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                (&*text as *const RefCell<String>) as isize,
            );
        }
        Some(Self {
            hwnd,
            text,
            expires: None,
        })
    }

    pub fn profile(&mut self, name: &str) {
        use windows_sys::Win32::UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                FindWindowW, GA_ROOT, GetAncestor, GetWindowRect, IsWindowVisible, SWP_NOACTIVATE,
                WindowFromPoint,
            },
        };
        let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), null()) };
        let mut bounds = RECT::default();
        if taskbar.is_null()
            || unsafe { IsWindowVisible(taskbar) == 0 || GetWindowRect(taskbar, &mut bounds) == 0 }
        {
            return;
        }
        let point = POINT {
            x: bounds.right - 32,
            y: (bounds.top + bounds.bottom) / 2,
        };
        if unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) } != taskbar {
            return;
        }
        let dpi = unsafe { GetDpiForWindow(taskbar) }.clamp(96, 384);
        let px = |value| (value * dpi as i32 + 48) / 96;
        let (width, height) = (px(315), px(62));
        *self.text.borrow_mut() = name.into();
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                bounds.right - width - px(18),
                bounds.top - height - px(10),
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.hwnd, null(), 0);
        }
        self.expires = Some(Instant::now() + Duration::from_secs(3));
    }

    pub fn tick(&mut self) {
        if self.expires.is_some_and(|time| Instant::now() >= time) {
            self.expires = None;
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn notice_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, HTTRANSPARENT, WM_NCHITTEST};
    if message == WM_NCHITTEST {
        return HTTRANSPARENT as LRESULT;
    }
    let name =
        unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<String>).as_ref() };
    if message != WM_PAINT || name.is_none() {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    let mut paint = PAINTSTRUCT::default();
    let mut bounds = RECT::default();
    let dc = unsafe {
        GetClientRect(hwnd, &mut bounds);
        BeginPaint(hwnd, &mut paint)
    };
    if !dc.is_null() {
        fill(dc, bounds, rgb(64, 84, 83));
        fill(
            dc,
            rectangle(1, 1, bounds.right - 1, bounds.bottom - 1),
            rgb(14, 19, 20),
        );
        let dx = bounds.bottom / 4;
        fill(
            dc,
            rectangle(0, 1, (bounds.bottom / 14).max(2), bounds.bottom - 1),
            rgb(119, 217, 205),
        );
        let (font, previous) = unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
            let font = CreateFontW(
                -bounds.bottom / 4,
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                u32::from(DEFAULT_CHARSET),
                0,
                0,
                0,
                0,
                w!("Segoe UI"),
            );
            let previous = if font.is_null() {
                null_mut()
            } else {
                SelectObject(dc, font)
            };
            (font, previous)
        };
        text(
            dc,
            rectangle(dx, 3, bounds.right - dx, bounds.bottom / 2 + 1),
            &name.unwrap().borrow(),
            rgb(243, 249, 247),
            DT_LEFT,
        );
        text(
            dc,
            rectangle(
                dx,
                bounds.bottom / 2 - 1,
                bounds.right - dx,
                bounds.bottom - 3,
            ),
            "Perfil aplicado ao AK680 MAX",
            rgb(171, 204, 198),
            DT_LEFT,
        );
        unsafe {
            if !previous.is_null() {
                SelectObject(dc, previous);
            }
            if !font.is_null() {
                DeleteObject(font);
            }
            EndPaint(hwnd, &paint);
        }
    }
    0
}

#[derive(Clone, Copy)]
pub enum Action {
    Open(Tab),
    Profile(u64),
    Exit,
}

struct Row {
    label: String,
    binding: String,
    action: Action,
    marker: u32,
}

struct State {
    rows: Vec<Row>,
    selected: Option<usize>,
    action: Option<Action>,
    dpi: u32,
}

impl State {
    fn scale(&self, pixels: i32) -> i32 {
        (pixels * self.dpi as i32 + 48) / 96
    }
    fn width(&self) -> i32 {
        self.scale(302)
    }
    fn row_height(&self) -> i32 {
        self.scale(32)
    }
    fn row_top(&self) -> i32 {
        self.scale(36)
    }
    fn height(&self) -> i32 {
        self.row_top() + self.row_height() * self.rows.len() as i32 + self.scale(6)
    }
    fn hit(&self, position: LPARAM) -> Option<usize> {
        let x = position as i16 as i32;
        let y = (position >> 16) as i16 as i32 - self.row_top();
        if x < 0 || x >= self.width() || y < 0 {
            return None;
        }
        let index = (y / self.row_height()) as usize;
        (index < self.rows.len()).then_some(index)
    }
}

pub struct Menu {
    hwnd: HWND,
    state: Box<RefCell<State>>,
}

impl Menu {
    pub fn new() -> Option<Self> {
        let state = Box::new(RefCell::new(State {
            rows: vec![],
            selected: None,
            action: None,
            dpi: 96,
        }));
        let hwnd = unsafe {
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: module,
                lpszClassName: w!("MadHubTrayMenu"),
                lpfnWndProc: Some(procedure),
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("Atalhos do Hub"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                (&*state as *const RefCell<State>) as isize,
            );
        }
        Some(Self { hwnd, state })
    }

    pub fn show(&self, point: POINT, profiles: &[Profile]) {
        let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut dpi = 96;
        let mut dpi_y = 96;
        if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return;
        }
        unsafe {
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        }
        let (width, height) = {
            let mut state = self.state.borrow_mut();
            state.dpi = dpi.clamp(96, 384);
            state.selected = None;
            state.rows.clear();
            for (tab, marker) in [
                (Tab::Overview, rgb(180, 191, 190)),
                (Tab::Keyboard, rgb(119, 217, 205)),
                (Tab::Delux, rgb(157, 213, 133)),
            ] {
                state.rows.push(Row {
                    label: if tab == Tab::Overview {
                        "Abrir hub"
                    } else {
                        tab.label()
                    }
                    .into(),
                    binding: String::new(),
                    action: Action::Open(tab),
                    marker,
                });
            }
            for profile in profiles
                .iter()
                .filter(|profile| !profile.bind.is_empty())
                .take(6)
            {
                state.rows.push(Row {
                    label: profile.name.clone(),
                    binding: profile.bind.clone(),
                    action: Action::Profile(profile.id),
                    marker: rgb(119, 217, 205),
                });
            }
            state.rows.push(Row {
                label: "Sair do hub".into(),
                binding: String::new(),
                action: Action::Exit,
                marker: rgb(247, 132, 136),
            });
            (state.width(), state.height())
        };
        let work = info.rcWork;
        let x = (point.x - width / 2).clamp(work.left, (work.right - width).max(work.left));
        let y = (point.y - height - 8).clamp(work.top, (work.bottom - height).max(work.top));
        unsafe {
            SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, width, height, SWP_SHOWWINDOW);
            SetForegroundWindow(self.hwnd);
            SetFocus(self.hwnd);
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    pub fn take_action(&self) -> Option<Action> {
        self.state.borrow_mut().action.take()
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
        }
    }
}

fn invoke(hwnd: HWND, state: &RefCell<State>, index: Option<usize>) {
    {
        let mut state = state.borrow_mut();
        state.action = index
            .and_then(|index| state.rows.get(index))
            .map(|row| row.action);
    }
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state =
        unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<State>).as_ref() };
    let Some(state) = state else {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    match message {
        WM_PAINT => paint(hwnd, &state.borrow()),
        WM_MOUSEMOVE => {
            let index = state.borrow().hit(lparam);
            state.borrow_mut().selected = index;
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_LBUTTONUP => {
            let index = state.borrow().hit(lparam);
            invoke(hwnd, state, index);
        }
        WM_KEYDOWN => match wparam as u16 {
            VK_ESCAPE => unsafe {
                ShowWindow(hwnd, SW_HIDE);
            },
            VK_RETURN => {
                let index = state.borrow().selected;
                invoke(hwnd, state, index);
            }
            VK_UP | VK_DOWN => {
                let mut state = state.borrow_mut();
                let len = state.rows.len();
                if len != 0 {
                    state.selected = Some(match (state.selected, wparam as u16) {
                        (Some(index), VK_UP) => (index + len - 1) % len,
                        (Some(index), _) => (index + 1) % len,
                        (None, VK_UP) => len - 1,
                        (None, _) => 0,
                    });
                }
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            _ => (),
        },
        WM_ACTIVATE if wparam as u32 & 0xffff == WA_INACTIVE => unsafe {
            ShowWindow(hwnd, SW_HIDE);
        },
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    0
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}

fn rectangle(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

fn fill(dc: HDC, bounds: RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        if !brush.is_null() {
            FillRect(dc, &bounds, brush);
            DeleteObject(brush);
        }
    }
}

fn text(dc: HDC, mut bounds: RECT, value: &str, color: u32, alignment: u32) {
    let value: Vec<u16> = value.encode_utf16().collect();
    unsafe {
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            value.as_ptr(),
            value.len() as i32,
            &mut bounds,
            alignment | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }
}

fn paint(hwnd: HWND, state: &State) {
    let mut paint = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut paint) };
    if dc.is_null() {
        return;
    }
    let px = |pixels| state.scale(pixels);
    let width = state.width();
    let height = state.height();
    fill(dc, rectangle(0, 0, width, height), rgb(58, 65, 66));
    fill(dc, rectangle(1, 1, width - 1, height - 1), rgb(12, 13, 14));
    let (font, previous) = unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        let font = CreateFontW(
            -px(14),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            0,
            0,
            0,
            0,
            w!("Segoe UI"),
        );
        let previous = if font.is_null() {
            null_mut()
        } else {
            SelectObject(dc, font)
        };
        (font, previous)
    };
    text(
        dc,
        rectangle(px(14), 0, width - px(12), px(33)),
        "HUB DE PERIFÉRICOS",
        rgb(158, 179, 178),
        DT_LEFT,
    );
    fill(
        dc,
        rectangle(px(10), px(32), width - px(10), px(32) + 1),
        rgb(42, 48, 49),
    );
    for (index, row) in state.rows.iter().enumerate() {
        let top = state.row_top() + index as i32 * state.row_height();
        let bottom = top + state.row_height();
        if state.selected == Some(index) {
            fill(
                dc,
                rectangle(px(5), top, width - px(5), bottom),
                rgb(33, 48, 48),
            );
        } else if matches!(row.action, Action::Exit) {
            fill(
                dc,
                rectangle(px(10), top, width - px(10), top + 1),
                rgb(42, 48, 49),
            );
        }
        fill(
            dc,
            rectangle(px(14), top + px(8), px(17), bottom - px(8)),
            row.marker,
        );
        let right = if row.binding.is_empty() {
            width - px(12)
        } else {
            width - px(111)
        };
        text(
            dc,
            rectangle(px(26), top, right, bottom),
            &row.label,
            rgb(242, 246, 246),
            DT_LEFT,
        );
        if !row.binding.is_empty() {
            text(
                dc,
                rectangle(right, top, width - px(12), bottom),
                &row.binding,
                rgb(166, 190, 189),
                DT_RIGHT,
            );
        }
    }
    unsafe {
        if !previous.is_null() {
            SelectObject(dc, previous);
        }
        if !font.is_null() {
            DeleteObject(font);
        }
        EndPaint(hwnd, &paint);
    }
}
