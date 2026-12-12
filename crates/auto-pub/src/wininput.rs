//! 探针用的 Win32 输入与取证辅助：向自身窗口投递鼠标/键盘消息（不移动用户
//! 光标、不抢前台）、读取窗口 DPI、操作本线程的系统文件对话框、截取窗口内容。
//! 窗口句柄以 `isize` 传递，便于跨线程共享。非 Windows 平台提供同签名的
//! 空实现，便于逻辑模块保持可编译。

#[cfg(windows)]
pub use imp::*;

#[cfg(windows)]
mod imp {

    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_UNAWARE};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, SetActiveWindow, MapVirtualKeyW, SetKeyboardState, MAPVK_VK_TO_VSC};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumThreadWindows, EnumWindows, GetClassNameW, GetClientRect, GetDlgCtrlID,
        BM_CLICK, GetGUIThreadInfo, GetParent, GetWindowThreadProcessId, GetWindowTextW, GUITHREADINFO, IsWindowVisible,
        PostMessageW, SendMessageW, GetWindowRect, SetWindowPos, IsZoomed, ShowWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SW_RESTORE,
    };

    pub struct Rect {
        pub width: i32,
        pub height: i32,
    }

    fn hwnd(raw: isize) -> HWND {
        HWND(raw as *mut core::ffi::c_void)
    }

    fn class_name(window: HWND) -> String {
        let mut buffer = [0u16; 128];
        let len = unsafe { GetClassNameW(window, &mut buffer) } as usize;
        String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
    }

    // 枚举回调必须是裸函数指针，上下文经静态量传递（同一时刻只有一个线程调用）。
    static TARGET_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static FOUND: std::sync::Mutex<Option<isize>> = std::sync::Mutex::new(None);

    unsafe extern "system" fn main_window_cb(window: HWND, _: LPARAM) -> BOOL {
        let mut owner = 0u32;
        GetWindowThreadProcessId(window, Some(&mut owner));
        // winit 的渲染窗口类名固定为 "Window Class"；同线程还有事件目标等 0×0 辅助窗口。
        if owner == TARGET_PID.load(std::sync::atomic::Ordering::SeqCst) && IsWindowVisible(window).as_bool() && class_name(window) == "Window Class" {
            let mut rect = RECT::default();
            let _ = GetClientRect(window, &mut rect);
            if rect.right > 0 && rect.bottom > 0 {
                if let Ok(mut slot) = FOUND.lock() {
                    *slot = Some(window.0 as isize);
                }
                return false.into();
            }
        }
        true.into()
    }

    static WINDOWS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    // 窗口过程子类钩子：统计消息，并让"投递的消息"等价于真实输入——
    // ① 真实光标不在窗口上时系统会在 TrackMouseEvent 后补发 WM_MOUSELEAVE，吞掉它；
    // ② winit 用线程键盘状态判定修饰键，投递 Ctrl 组合键期间临时置位 Ctrl。
    pub static SEEN_MOUSE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    pub static SEEN_KEY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    pub static SEEN_LEAVE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static CTRL_ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static SHIFT_ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static SUBCLASS_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    pub fn active_modifiers() -> (bool, bool) {
        (
            CTRL_ARMED.load(std::sync::atomic::Ordering::SeqCst),
            SHIFT_ARMED.load(std::sync::atomic::Ordering::SeqCst),
        )
    }

    unsafe extern "system" fn subclass_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
        match msg {
            0x0200 => {
                SEEN_MOUSE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            0x0100 => {
                SEEN_KEY.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            0x02A3 => {
                SEEN_LEAVE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                return LRESULT(0);
            }
            _ => {}
        }
        let key = matches!(msg, 0x0100 | 0x0101);
        let ctrl = key && wparam.0 != 0xA2 && CTRL_ARMED.load(std::sync::atomic::Ordering::SeqCst);
        let shift = key && wparam.0 != 0xA0 && SHIFT_ARMED.load(std::sync::atomic::Ordering::SeqCst);
        let mut saved = [0u8; 256];
        if ctrl || shift {
            unsafe {
                let _ = GetKeyboardState(&mut saved);
                let mut state = saved;
                if ctrl {
                    state[0x11] |= 0x80;
                    state[0xA2] |= 0x80;
                }
                if shift {
                    state[0x10] |= 0x80;
                    state[0xA0] |= 0x80;
                }
                let _ = SetKeyboardState(&state);
            }
        }
        let result = unsafe { DefSubclassProc(window, msg, wparam, lparam) };
        if ctrl || shift {
            unsafe { let _ = SetKeyboardState(&saved); }
        }
        if msg == 0x0101 && wparam.0 == 0xA2 {
            CTRL_ARMED.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        result
    }

    /// 给窗口过程装钩子（须在窗口所属线程调用），对同一窗口幂等，返回是否成功。
    pub fn install_counter(raw: isize) -> bool {
        if raw != 0 && SUBCLASS_HWND.load(std::sync::atomic::Ordering::SeqCst) == raw {
            return true;
        }
        let ok = unsafe { SetWindowSubclass(hwnd(raw), Some(subclass_proc), 1, 0) }.as_bool();
        if ok && raw != 0 {
            SUBCLASS_HWND.store(raw, std::sync::atomic::Ordering::SeqCst);
        }
        ok
    }

    /// 投递一组 Ctrl 组合键：置位线程键盘状态的 Ctrl，再投递按键。
    pub fn post_ctrl_key(raw: isize, vk: u16) {
        CTRL_ARMED.store(true, std::sync::atomic::Ordering::SeqCst);
        post_key(raw, vk, true);
        // 等待窗口过程处理完配对的左 Ctrl 抬起消息后再放行。
        let started = std::time::Instant::now();
        while CTRL_ARMED.load(std::sync::atomic::Ordering::SeqCst) {
            if started.elapsed() >= std::time::Duration::from_secs(5) {
                CTRL_ARMED.store(false, std::sync::atomic::Ordering::SeqCst);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }

    pub fn post_ctrl_shift_key(raw: isize, key: u16) {
        SHIFT_ARMED.store(true, std::sync::atomic::Ordering::SeqCst);
        post_ctrl_key(raw, key);
        SHIFT_ARMED.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn post_shift_keys(raw: isize, keys: &[u16]) {
        SHIFT_ARMED.store(true, std::sync::atomic::Ordering::SeqCst);
        post_vk(raw, 0xA0, false);
        for &key in keys {
            post_key(raw, key, false);
        }
        post_vk(raw, 0xA0, true);
        std::thread::sleep(std::time::Duration::from_millis(400));
        SHIFT_ARMED.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn seen_counts() -> (u32, u32, u32) {
        (SEEN_MOUSE.load(std::sync::atomic::Ordering::SeqCst), SEEN_KEY.load(std::sync::atomic::Ordering::SeqCst), SEEN_LEAVE.load(std::sync::atomic::Ordering::SeqCst))
    }

    unsafe extern "system" fn list_cb(window: HWND, _: LPARAM) -> BOOL {
        let mut owner = 0u32;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner == TARGET_PID.load(std::sync::atomic::Ordering::SeqCst) {
            let mut rect = RECT::default();
            let _ = GetClientRect(window, &mut rect);
            WINDOWS.lock().map(|mut w| w.push(format!("{} #{:?} visible={} {:?} thread={}", class_name(window), window.0, IsWindowVisible(window).as_bool(), (rect.right, rect.bottom), GetWindowThreadProcessId(window, None)))).ok();
            let _ = EnumChildWindows(window, Some(child_cb), LPARAM(0));
        }
        true.into()
    }

    unsafe extern "system" fn child_cb(child: HWND, _: LPARAM) -> BOOL {
        let mut rect = RECT::default();
        let _ = GetClientRect(child, &mut rect);
        WINDOWS.lock().map(|mut w| w.push(format!("  child {} #{:?} visible={} {:?} thread={}", class_name(child), child.0, IsWindowVisible(child).as_bool(), (rect.right, rect.bottom), GetWindowThreadProcessId(child, None)))).ok();
        true.into()
    }

    /// 本进程全部顶层窗口的类名、可见性、客户区与线程（诊断用）。
    pub fn list_windows() -> Vec<String> {
        TARGET_PID.store(std::process::id(), std::sync::atomic::Ordering::SeqCst);
        WINDOWS.lock().map(|mut w| w.clear()).ok();
        unsafe { let _ = EnumWindows(Some(list_cb), LPARAM(0)); }
        WINDOWS.lock().map(|w| w.clone()).unwrap_or_default()
    }

    unsafe extern "system" fn dialog_cb(window: HWND, _: LPARAM) -> BOOL {
        if IsWindowVisible(window).as_bool() && class_name(window) == "#32770" {
            if let Ok(mut slot) = FOUND.lock() {
                *slot = Some(window.0 as isize);
            }
            return false.into();
        }
        true.into()
    }

    /// 本进程的可见顶层窗口（排除对话框类）。
    pub fn find_main_window() -> Option<isize> {
        TARGET_PID.store(std::process::id(), std::sync::atomic::Ordering::SeqCst);
        *FOUND.lock().ok()? = None;
        unsafe { let _ = EnumWindows(Some(main_window_cb), LPARAM(0)); }
        *FOUND.lock().ok()?
    }

    /// 让进程按 DPI 不感知运行：系统按 96 DPI 虚拟化，用于取得 100% DPI 证据。
    pub fn set_dpi_unaware() -> bool {
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE).is_ok() }
    }

    pub fn window_dpi(raw: isize) -> u32 {
        unsafe { GetDpiForWindow(hwnd(raw)) }
    }

    pub fn thread_of(raw: isize) -> u32 {
        unsafe { GetWindowThreadProcessId(hwnd(raw), None) }
    }

    pub fn client_size(raw: isize) -> Rect {
        let mut rect = RECT::default();
        unsafe { let _ = GetClientRect(hwnd(raw), &mut rect); };
        Rect { width: rect.right, height: rect.bottom }
    }

    /// 把客户区调整为 `width` × `height` 物理像素（不激活、不置顶、不移动）。
    pub fn set_client_size(raw: isize, width: i32, height: i32) -> bool {
        let mut window = RECT::default();
        let mut client = RECT::default();
        unsafe {
            // 最大化的窗口会忽略尺寸调整，先还原。
            if IsZoomed(hwnd(raw)).as_bool() {
                let _ = ShowWindow(hwnd(raw), SW_RESTORE);
            }
            if GetWindowRect(hwnd(raw), &mut window).is_err() || GetClientRect(hwnd(raw), &mut client).is_err() {
                return false;
            }
            let (extra_w, extra_h) = (window.right - window.left - client.right, window.bottom - window.top - client.bottom);
            SetWindowPos(hwnd(raw), None, 0, 0, width + extra_w, height + extra_h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE).is_ok()
        }
    }

    fn at(x: i32, y: i32) -> LPARAM {
        LPARAM(((y as isize) << 16) | (x as isize & 0xFFFF))
    }

    /// 鼠标移动（客户区物理像素）；返回投递是否成功。
    pub fn post_mouse_move(raw: isize, x: i32, y: i32) -> Result<(), String> {
        unsafe { PostMessageW(hwnd(raw), 0x0200, WPARAM(0), at(x, y)) }.map_err(|e| format!("{e}"))
    }

    /// 左键按下并抬起（客户区物理像素）。
    pub fn post_click(raw: isize, x: i32, y: i32) {
        unsafe {
            PostMessageW(hwnd(raw), 0x0201, WPARAM(1), at(x, y)).ok();
            PostMessageW(hwnd(raw), 0x0202, WPARAM(0), at(x, y)).ok();
        }
    }

    pub fn post_horizontal_drag(raw: isize, from: i32, to: i32, y: i32) {
        let _ = post_mouse_move(raw, from, y);
        std::thread::sleep(std::time::Duration::from_millis(100));
        unsafe { PostMessageW(hwnd(raw), 0x0201, WPARAM(1), at(from, y)).ok() };
        for x in [(from + to) / 2, to] {
            std::thread::sleep(std::time::Duration::from_millis(100));
            unsafe { PostMessageW(hwnd(raw), 0x0200, WPARAM(1), at(x, y)).ok() };
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        unsafe { PostMessageW(hwnd(raw), 0x0202, WPARAM(0), at(to, y)).ok() };
    }

    fn key_lparam(vk: u16, up: bool) -> isize {
        let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as isize;
        let mut value = 1 | (scan << 16);
        // winit distinguishes navigation keys from the numeric keypad using
        // the extended scan bit. A VK alone can look like Numpad6 or Numpad7.
        if matches!(vk, 0x21..=0x28 | 0x2D | 0x2E) {
            value |= 1 << 24;
        }
        if up {
            value |= 3 << 30;
        }
        value
    }

    fn post_vk(raw: isize, vk: u16, up: bool) {
        unsafe {
            PostMessageW(hwnd(raw), if up { 0x0101 } else { 0x0100 }, WPARAM(vk as usize), LPARAM(key_lparam(vk, up))).ok();
        }
    }

    /// 投递一次按键；`ctrl` 时先按下再松开左 Ctrl。
    pub fn post_key(raw: isize, vk: u16, ctrl: bool) {
        if ctrl {
            post_vk(raw, 0xA2, false);
        }
        post_vk(raw, vk, false);
        post_vk(raw, vk, true);
        if ctrl {
            post_vk(raw, 0xA2, true);
        }
    }

    /// 在窗口所属线程上查找类为 `#32770` 的可见对话框。
    pub fn find_dialog(thread: u32) -> Option<isize> {
        *FOUND.lock().ok()? = None;
        unsafe { let _ = EnumThreadWindows(thread, Some(dialog_cb), LPARAM(0)); }
        *FOUND.lock().ok()?
    }

    static EDITS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
    static COMBOS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
    static WANTED_ID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

    unsafe extern "system" fn children_cb(child: HWND, _: LPARAM) -> BOOL {
        let name = class_name(child);
        if name == "Edit" {
            EDITS.lock().map(|mut s| s.push(child.0 as isize)).ok();
        } else if name == "ComboBox" || name == "ComboBoxEx32" {
            COMBOS.lock().map(|mut s| s.push(child.0 as isize)).ok();
        } else if name == "Button" && GetDlgCtrlID(child) == WANTED_ID.load(std::sync::atomic::Ordering::SeqCst) {
            if let Ok(mut slot) = FOUND.lock() {
                *slot = Some(child.0 as isize);
            }
            return false.into();
        }
        true.into()
    }

    /// 对话框里的文件名输入框（位于组合框内的 Edit）。
    fn filename_edit(dialog: HWND) -> Option<HWND> {
        EDITS.lock().ok()?.clear();
        COMBOS.lock().ok()?.clear();
        unsafe { let _ = EnumChildWindows(dialog, Some(children_cb), LPARAM(0)); }
        let combos = COMBOS.lock().ok()?;
        EDITS.lock().ok()?.iter().find(|edit| combos.iter().any(|combo| unsafe { GetParent(hwnd(**edit)) } == Ok(hwnd(*combo)))).map(|e| hwnd(*e))
    }

    fn button_with_id(dialog: HWND, id: i32) -> Option<HWND> {
        *FOUND.lock().ok()? = None;
        WANTED_ID.store(id, std::sync::atomic::Ordering::SeqCst);
        unsafe { let _ = EnumChildWindows(dialog, Some(children_cb), LPARAM(0)); }
        (*FOUND.lock().ok()?).map(hwnd)
    }

    /// 向窗口投递滚轮消息：`delta` 为滚轮格数 ×120，正值向上、负值向下。
    pub fn post_wheel(raw: isize, delta: i32) {
        unsafe { PostMessageW(hwnd(raw), 0x020A, WPARAM(((delta as isize & 0xFFFF) << 16) as usize), LPARAM(0)).ok() };
    }

    /// 把脚本线程的输入队列附着到对话框线程，激活对话框后同步点击指定 id 的按钮。
    /// 系统对话框只有处于活动状态时才会处理确定/取消。
    pub fn click_dialog_button(thread: u32, id: i32) -> String {
        let Some(dialog) = find_dialog(thread).map(hwnd) else { return "not-found".into() };
        let me = unsafe { GetCurrentThreadId() };
        let attached = unsafe { AttachThreadInput(me, thread, true) }.as_bool();
        unsafe {
            let _ = SetActiveWindow(dialog);
        }
        let clicked = button_with_id(dialog, id).is_some_and(|button| unsafe { SendMessageW(button, BM_CLICK, WPARAM(0), LPARAM(0)) }.0 == 0);
        if attached {
            unsafe { let _ = AttachThreadInput(me, thread, false); };
        }
        if clicked { format!("clicked-{id}") } else { format!("button-{id}-missing") }
    }

    /// 让窗口认为自己获得了系统焦点（真实输入时由系统发送 WM_SETFOCUS）。
    pub fn post_set_focus(raw: isize) {
        unsafe { PostMessageW(hwnd(raw), 0x0007, WPARAM(0), LPARAM(0)).ok() };
    }

    /// 指定界面线程当前拥有键盘焦点的控件。
    pub fn focus_of_thread(thread: u32) -> Option<isize> {
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        unsafe { GetGUIThreadInfo(thread, &mut info) }.ok()?;
        (info.hwndFocus.0 as isize != 0).then_some(info.hwndFocus.0 as isize)
    }

    /// 向控件投递一个字符（WM_CHAR）。
    pub fn post_char(raw: isize, ch: char) {
        let mut units = [0u16; 2];
        for unit in ch.encode_utf16(&mut units) {
            unsafe { PostMessageW(hwnd(raw), 0x0102, WPARAM(*unit as usize), LPARAM(1)).ok() };
        }
    }

    /// 向控件投递一次回车（按键按下并抬起）。
    pub fn post_enter(raw: isize) {
        post_vk(raw, 0x0D, false);
        post_vk(raw, 0x0D, true);
    }

    static DESCRIBED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    static HEADER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

    unsafe extern "system" fn text_cb(child: HWND, _: LPARAM) -> BOOL {
        let mut text = [0u16; 160];
        let len = GetWindowTextW(child, &mut text) as usize;
        let text = String::from_utf16_lossy(&text[..len.min(text.len())]);
        if !text.trim().is_empty() {
            DESCRIBED.lock().map(|mut d| d.push(format!("{} {:?}", class_name(child), text.trim()))).ok();
        }
        true.into()
    }

    unsafe extern "system" fn describe_cb(window: HWND, _: LPARAM) -> BOOL {
        if class_name(window) != "#32770" {
            return true.into();
        }
        DESCRIBED.lock().map(|mut d| d.push(format!("dialog #{:?} visible={} {}", window.0, IsWindowVisible(window).as_bool(), HEADER.lock().map(|h| h.clone()).unwrap_or_default()))).ok();
        let _ = EnumChildWindows(window, Some(text_cb), LPARAM(0));
        true.into()
    }

    /// 列出线程上的对话框及其带文字的子控件（诊断）。
    pub fn describe_dialogs(thread: u32) -> Vec<String> {
        DESCRIBED.lock().map(|mut d| d.clear()).ok();
        HEADER.lock().map(|mut h| *h = String::new()).ok();
        unsafe { let _ = EnumThreadWindows(thread, Some(describe_cb), LPARAM(0)); }
        DESCRIBED.lock().map(|d| d.clone()).unwrap_or_default()
    }

    /// 向 id 对应按钮的父窗口投递 BN_CLICKED，等价于用户点击。
    fn click_button(dialog: HWND, id: i32) -> bool {
        let Some(button) = button_with_id(dialog, id) else { return false };
        let parent = unsafe { GetParent(button) }.unwrap_or(dialog);
        unsafe { PostMessageW(parent, 0x0111, WPARAM(id as usize), LPARAM(button.0 as isize)).ok() };
        true
    }

    /// 回应系统文件对话框。确认时向对话框里的文件名输入框键入路径并回车；
    /// 对话框未关闭时依次尝试点击确定、点击取消、发送关闭消息，保证界面线程
    /// 不会卡在模态对话框里。返回实际使用的收尾方式。
    pub fn answer_dialog(thread: u32, accept: bool, filename: Option<&str>) -> String {
        let Some(dialog) = find_dialog(thread).map(hwnd) else { return "not-found".into() };
        if accept {
            let target = filename_edit(dialog).map(|e| e.0 as isize).or_else(|| focus_of_thread(thread));
            let Some(target) = target else { return "no-filename-edit".into() };
            if let Some(filename) = filename.map(|f| f.replace('/', "\\")) {
                for ch in filename.chars() {
                    post_char(target, ch);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
            post_enter(target);
            for _ in 0..30 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if find_dialog(thread).is_none() {
                    return "typed+enter".into();
                }
            }
            let still = describe_dialogs(thread);
            let outcome = click_dialog_button(thread, 1);
            if find_dialog(thread).is_none() {
                return format!("{outcome} (before: {still:?})");
            }
        }
        if find_dialog(thread).map(hwnd).map(|d| click_button(d, 2)) == Some(true) {
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if find_dialog(thread).is_none() {
                    return if accept { "fell-back-to-cancel".into() } else { "cancel-button".into() };
                }
            }
        }
        if let Some(d) = find_dialog(thread).map(hwnd) {
            unsafe { PostMessageW(d, 0x0010, WPARAM(0), LPARAM(0)).ok() };
            return "wm-close".into();
        }
        "unknown".into()
    }

    /// 回应「文件已存在，是否替换」的保存对话框：键入路径并回车后出现确认提示，
    /// `confirm` 为真点击「是」(IDYES)，否则点击「否」(IDNO)，原文件保持不变。
    /// 返回 (`overwritePromptSeen`, 收尾方式)。
    pub fn answer_save_dialog(thread: u32, filename: &str, confirm: bool) -> (bool, String) {
        let Some(main) = find_dialog(thread) else { return (false, "not-found".into()) };
        let Some(target) = filename_edit(hwnd(main)).map(|e| e.0 as isize).or_else(|| focus_of_thread(thread)) else { return (false, "no-filename-edit".into()) };
        for ch in filename.replace('/', "\\").chars() {
            post_char(target, ch);
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        post_enter(target);
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if find_dialog(thread).is_none() {
                return (false, "typed+enter".into());
            }
        }
        // 回车后对话框仍在：出现了覆盖确认提示（「是 / 否」两个按钮的任务对话框）。
        let described = describe_dialogs(thread);
        let outcome = if confirm { click_button_by_text(thread, &["是", "Yes"]) } else { click_button_by_text(thread, &["否", "No"]) };
        std::thread::sleep(std::time::Duration::from_millis(700));
        let mut outcome = outcome;
        if confirm {
            for _ in 0..20 {
                if find_dialog(thread).is_none() {
                    return (true, format!("{outcome}; {described:?}"));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        } else if find_dialog(thread).is_some() {
            // 选「否」后保存对话框仍在，取消它，磁盘目标保持不变。
            outcome = format!("{outcome}; then-{}", click_dialog_button(thread, 2));
        }
        (true, format!("{outcome}; {described:?}"))
    }

    static BUTTONS: std::sync::Mutex<Vec<(isize, String)>> = std::sync::Mutex::new(Vec::new());

    unsafe extern "system" fn buttons_cb(child: HWND, _: LPARAM) -> BOOL {
        if class_name(child) == "Button" {
            let mut text = [0u16; 160];
            let len = GetWindowTextW(child, &mut text) as usize;
            BUTTONS.lock().map(|mut b| b.push((child.0 as isize, String::from_utf16_lossy(&text[..len.min(text.len())])))).ok();
        }
        true.into()
    }

    /// 在线程的对话框里按文字找按钮并点击（覆盖确认提示的按钮没有固定的命令 id）。
    pub fn click_button_by_text(thread: u32, labels: &[&str]) -> String {
        for dialog in all_dialog_windows(thread) {
            BUTTONS.lock().ok().map(|mut b| b.clear());
            unsafe { let _ = EnumChildWindows(hwnd(dialog), Some(buttons_cb), LPARAM(0)); }
            let buttons = BUTTONS.lock().map(|b| b.clone()).unwrap_or_default();
            for (button, label) in buttons {
                if !labels.iter().any(|l| label.trim().starts_with(l)) {
                    continue;
                }
                let me = unsafe { GetCurrentThreadId() };
                let attached = unsafe { AttachThreadInput(me, thread, true) }.as_bool();
                unsafe {
                    let _ = SetActiveWindow(hwnd(dialog));
                };
                let clicked = unsafe { SendMessageW(hwnd(button), BM_CLICK, WPARAM(0), LPARAM(0)) }.0 == 0;
                if attached {
                    let _ = unsafe { AttachThreadInput(me, thread, false) };
                }
                return format!("clicked {label:?} in {dialog} bm_click={clicked}");
            }
        }
        format!("button {labels:?} missing")
    }

    /// 线程上全部对话框（`#32770`），不论是否可见。
    pub fn all_dialog_windows(thread: u32) -> Vec<isize> {
        ALL_DIALOGS.lock().ok().map(|mut v| v.clear());
        unsafe { let _ = EnumThreadWindows(thread, Some(all_dialogs_cb), LPARAM(0)); }
        ALL_DIALOGS.lock().map(|v| v.clone()).unwrap_or_default()
    }

    static ALL_DIALOGS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());

    unsafe extern "system" fn all_dialogs_cb(window: HWND, _: LPARAM) -> BOOL {
        if class_name(window) == "#32770" {
            ALL_DIALOGS.lock().map(|mut v| v.push(window.0 as isize)).ok();
        }
        true.into()
    }

    /// 线程上全部可见的对话框（`#32770`），Z 序在前者在前。
    pub fn dialogs(thread: u32) -> Vec<isize> {
        ALL_DIALOGS.lock().ok().map(|mut v| v.clear());
        unsafe { let _ = EnumThreadWindows(thread, Some(all_dialogs_cb), LPARAM(0)); }
        ALL_DIALOGS.lock().map(|v| v.clone()).unwrap_or_default()
    }

    /// 点击指定对话框里命令 id 对应的按钮（同步 `BM_CLICK`）。
    pub fn click_button_in(raw: isize, id: i32) -> String {
        let clicked = button_with_id(hwnd(raw), id).is_some_and(|button| unsafe { SendMessageW(button, BM_CLICK, WPARAM(0), LPARAM(0)) }.0 == 0);
        if clicked { format!("clicked-{id}") } else { format!("button-{id}-missing") }
    }

    /// 用外部脚本截取窗口内容（PrintWindow，不抢前台）。
    pub fn capture(raw: isize, script: &std::path::Path, out: &std::path::Path) -> std::io::Result<String> {
        let _ = raw;
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .arg(std::process::id().to_string())
            .arg(out)
            .output()?;
        Ok(format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)).trim().to_string())
    }
}

#[cfg(not(windows))]
pub mod imp {
    pub struct Rect {
        pub width: i32,
        pub height: i32,
    }
    pub fn find_main_window() -> Option<isize> {
        None
    }
    /// 非 Windows 没有窗口枚举；001 探针把它当诊断信息，给空列表。
    pub fn list_windows() -> Vec<String> {
        Vec::new()
    }
    pub fn set_dpi_unaware() -> bool {
        false
    }
    pub fn window_dpi(_: isize) -> u32 {
        96
    }
    pub fn thread_of(_: isize) -> u32 {
        0
    }
    pub fn client_size(_: isize) -> Rect {
        Rect { width: 0, height: 0 }
    }
    pub fn post_mouse_move(_: isize, _: i32, _: i32) {}
    pub fn post_click(_: isize, _: i32, _: i32) {}
    pub fn post_key(_: isize, _: u16, _: bool) {}
    pub fn focus_of_thread(_: u32) -> Option<isize> {
        None
    }
    pub fn post_char(_: isize, _: char) {}
    pub fn post_enter(_: isize) {}
    pub fn install_counter(_: isize) -> bool {
        false
    }
    pub fn active_modifiers() -> (bool, bool) {
        (false, false)
    }
    pub fn post_ctrl_key(_: isize, _: u16) {}
    pub fn post_ctrl_shift_key(_: isize, _: u16) {}
    pub fn post_shift_keys(_: isize, _: &[u16]) {}
    pub fn post_horizontal_drag(_: isize, _: i32, _: i32, _: i32) {}
    pub fn seen_counts() -> (u32, u32, u32) {
        (0, 0, 0)
    }
    pub fn find_dialog(_: u32) -> Option<isize> {
        None
    }
    pub fn answer_dialog(_: u32, _: bool, _: Option<&str>) -> String {
        "unsupported".into()
    }
    pub fn answer_save_dialog(_: u32, _: &str, _: bool) -> (bool, String) {
        (false, "unsupported".into())
    }
    pub fn dialogs(_: u32) -> Vec<isize> {
        vec![]
    }
    pub fn all_dialog_windows(_: u32) -> Vec<isize> {
        vec![]
    }
    pub fn click_button_by_text(_: u32, _: &[&str]) -> String {
        "unsupported".into()
    }
    pub fn click_button_in(_: isize, _: i32) -> String {
        "unsupported".into()
    }
    pub fn describe_dialogs(_: u32) -> Vec<String> {
        vec![]
    }
    pub fn post_set_focus(_: isize) {}
    pub fn set_client_size(_: isize, _: i32, _: i32) -> bool {
        false
    }
    pub fn post_wheel(_: isize, _: i32) {}
    pub fn click_dialog_button(_: u32, _: i32) -> String {
        "unsupported".into()
    }
    pub fn capture(_: isize, _: &std::path::Path, _: &std::path::Path) -> std::io::Result<String> {
        Ok(String::new())
    }
}

#[cfg(not(windows))]
pub use imp::*;
