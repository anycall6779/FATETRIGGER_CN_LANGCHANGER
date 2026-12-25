use crate::{
    build_config::{TEXTS, VOICES},
    core, detect,
};
use std::{
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, WindowsAndMessaging::*},
};
use windows_sys::Win32::{
    System::SystemServices::SS_LEFT, UI::Input::KeyboardAndMouse::EnableWindow,
};

const ROOT: i32 = 101;
const BROWSE: i32 = 102;
const FIND: i32 = 103;
const CHECK: i32 = 104;
const FOUND: i32 = 105;
const FILES: i32 = 106;
const TEXT: i32 = 201;
const VOICE: i32 = 202;
const PACK: i32 = 305;
const CHANGELOG: i32 = 313;
const CUSTOM: i32 = 303;
const REMOVE_CUSTOM: i32 = 304;
const APPLY: i32 = 301;
const RESTORE: i32 = 302;
const STATUS: i32 = 400;
const VERSION: i32 = 401;
const FOOTER: i32 = 500;
const DONE: u32 = WM_APP + 1;
struct Event {
    action: i32,
    paths: Vec<PathBuf>,
    info: Option<core::Info>,
    message: String,
    ok: bool,
}
struct App {
    tx: Sender<Event>,
    rx: Receiver<Event>,
    font: HFONT,
    heading: HFONT,
    surface: HBRUSH,
    background: HBRUSH,
    dpi: u32,
    busy: bool,
    valid: bool,
    managed: bool,
    candidates: Vec<PathBuf>,
    smoke: Option<PathBuf>,
}
impl App {
    fn new(smoke: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            font: null_mut(),
            heading: null_mut(),
            surface: unsafe { CreateSolidBrush(0x00ffffff) },
            background: unsafe { CreateSolidBrush(color(0xf3f4f6)) },
            dpi: 96,
            busy: false,
            valid: false,
            managed: false,
            candidates: vec![],
            smoke,
        }
    }
}
unsafe fn child(h: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(h, id) }
}
unsafe fn set_text(h: HWND, s: &str) {
    unsafe {
        SetWindowTextW(h, core::wide(s).as_ptr());
    }
}
unsafe fn text(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h);
        let mut b = vec![0; n.max(0) as usize + 1];
        let len = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
        String::from_utf16_lossy(&b[..len.max(0) as usize])
    }
}
unsafe fn add(h: HWND, id: i32, class: &str, title: &str, style: u32) -> HWND {
    unsafe {
        CreateWindowExW(
            if class == "EDIT" { WS_EX_CLIENTEDGE } else { 0 },
            core::wide(class).as_ptr(),
            core::wide(title).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            1,
            1,
            h,
            id as usize as HMENU,
            GetModuleHandleW(null()),
            null(),
        )
    }
}
unsafe fn enable(h: HWND, a: &App) {
    unsafe {
        for id in [BROWSE, FIND, CHECK, FOUND, TEXT, VOICE, PACK] {
            EnableWindow(child(h, id), (!a.busy) as i32);
        }
        EnableWindow(child(h, ROOT), (!a.busy) as i32);
        EnableWindow(child(h, CUSTOM), (!a.busy && a.valid) as i32);
        EnableWindow(child(h, APPLY), (!a.busy && a.valid) as i32);
        EnableWindow(child(h, FILES), (!a.busy && a.valid) as i32);
        EnableWindow(child(h, RESTORE), (!a.busy && a.managed) as i32);
    }
}
unsafe fn layout(h: HWND, a: &mut App) {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let scale = a.dpi as f64 / 96.;
        let w = (r.right as f64 / scale) as i32;
        let move_c = |id: i32, x: i32, y: i32, width: i32, height: i32| {
            MoveWindow(
                child(h, id),
                (x as f64 * scale) as i32,
                (y as f64 * scale) as i32,
                (width as f64 * scale) as i32,
                (height as f64 * scale) as i32,
                1,
            );
        };
        move_c(1, 32, 24, w - 208, 36);
        move_c(CHANGELOG, w - 164, 24, 132, 36);
        move_c(5, 32, 64, w - 64, 24);
        move_c(2, 48, 124, 120, 24);
        move_c(110, w - 76, 120, 28, 28);
        move_c(ROOT, 48, 160, w - 224, 36);
        move_c(BROWSE, w - 164, 160, 116, 36);
        move_c(FIND, 48, 208, 104, 32);
        move_c(CHECK, 164, 208, 104, 32);
        move_c(FILES, 280, 208, 104, 32);
        move_c(FOUND, 48, 252, w - 96, 200);
        move_c(VERSION, 48, 292, w - 96, 24);
        let half = (w - 120) / 2;
        move_c(3, 48, 368, half - 40, 24);
        move_c(210, 48 + half - 28, 364, 28, 28);
        move_c(TEXT, 48, 408, half, 256);
        move_c(4, 72 + half, 368, half - 40, 24);
        move_c(211, w - 76, 364, 28, 28);
        move_c(VOICE, 72 + half, 408, half, 192);
        move_c(RESTORE, 32, 496, 140, 40);
        move_c(311, 180, 502, 28, 28);
        let x = (w - 332) / 2;
        move_c(PACK, x, 500, 150, 180);
        move_c(CUSTOM, x + 160, 496, 136, 40);
        move_c(312, x + 304, 502, 28, 28);
        move_c(APPLY, w - 224, 496, 152, 40);
        move_c(310, w - 60, 502, 28, 28);
        move_c(STATUS, 32, 560, w - 64, 48);
        move_c(FOOTER, 32, (r.bottom as f64 / scale) as i32 - 32, 210, 24);
        InvalidateRect(h, null(), 0);
    }
}
unsafe fn fonts(h: HWND, a: &mut App) {
    unsafe {
        let old = a.font;
        let old_heading = a.heading;
        a.font = CreateFontW(
            -(16 * a.dpi as i32 / 96),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            core::wide("맑은 고딕").as_ptr(),
        );
        a.heading = CreateFontW(
            -(28 * a.dpi as i32 / 96),
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            core::wide("맑은 고딕").as_ptr(),
        );
        for id in [
            1, 2, 3, 4, 5, 110, 210, 211, 310, 311, 312, ROOT, BROWSE, FIND, CHECK, FOUND, FILES,
            TEXT, VOICE, PACK, CHANGELOG, CUSTOM, APPLY, RESTORE, STATUS, VERSION, FOOTER, FILES,
        ] {
            SendMessageW(
                child(h, id),
                WM_SETFONT,
                if id == 1 { a.heading } else { a.font } as usize,
                1,
            );
        }
        if !old.is_null() {
            DeleteObject(old as _);
        }
        if !old_heading.is_null() {
            DeleteObject(old_heading as _);
        }
    }
}
fn job(h: HWND, a: &mut App, action: i32, root: PathBuf, t: String, v: String) {
    a.busy = true;
    unsafe {
        set_text(
            child(h, STATUS),
            if action == FIND {
                "설치 위치를 찾고 있습니다…"
            } else {
                "게임 파일을 확인하고 있습니다…"
            },
        );
        enable(h, a);
    }
    let tx = a.tx.clone();
    let handle = h as usize;
    thread::spawn(move || {
        let outcome = std::panic::catch_unwind(|| -> anyhow::Result<Event> {
            if action == FIND {
                let paths = detect::discover();
                return Ok(Event {
                    action,
                    paths,
                    info: None,
                    message: String::new(),
                    ok: true,
                });
            }
            let (info, message) = match action {
                CHECK => (
                    core::inspect(&root)?,
                    "설치 위치를 확인했습니다. 언어를 선택한 뒤 적용하세요.".into(),
                ),
                CUSTOM | REMOVE_CUSTOM => (
                    core::custom(&root, &v, action == CUSTOM, &t)?,
                    if action == CUSTOM {
                        "커스텀 번역을 적용했습니다. 게임을 다시 실행하세요."
                    } else {
                        "커스텀 번역을 해제했습니다. 언어 설정은 유지됩니다."
                    }
                    .into(),
                ),
                APPLY => (
                    core::apply(&root, &t, &v)?,
                    "언어 설정을 저장했습니다. 게임을 다시 실행하세요.".into(),
                ),
                RESTORE => {
                    core::restore(&root)?;
                    (
                        core::inspect(&root)?,
                        "적용 직전의 추가 파일 상태로 복구했습니다.".into(),
                    )
                }
                _ => anyhow::bail!("잘못된 작업"),
            };
            Ok(Event {
                action,
                paths: vec![],
                info: Some(info),
                message,
                ok: true,
            })
        });
        let e = match outcome {
            Ok(Ok(e)) => e,
            Ok(Err(e)) => Event {
                action,
                paths: vec![],
                info: None,
                message: format!("{e:#}"),
                ok: false,
            },
            Err(_) => Event {
                action,
                paths: vec![],
                info: None,
                message:
                    "작업을 완료하지 못했습니다. 파일은 복구 기록을 확인한 뒤 다시 검사하세요."
                        .into(),
                ok: false,
            },
        };
        let _ = tx.send(e);
        unsafe {
            PostMessageW(handle as HWND, DONE, 0, 0);
        }
    });
}
fn help(id: i32) -> (&'static str, &'static str) {
    match id {
        110 => (
            "게임 위치",
            "자동 찾기로 설치 폴더를 검색하거나 폴더를 직접 선택하세요. 설치 위치 확인만으로는 게임 파일이 변경되지 않습니다.",
        ),
        210 => (
            "텍스트 언어",
            "메뉴와 대사에 사용할 언어를 선택합니다. 게임에 포함된 번역을 사용하며 이미지 속 글자와 서버 공지는 그대로일 수 있습니다.",
        ),
        211 => (
            "음성 언어",
            "텍스트와 별개로 일본어·한국어·영어·중국어를 선택합니다. 배경음악과 효과음은 변경하지 않습니다.",
        ),
        CHANGELOG => ("Changelog", "2026.12.25  |  게임 2.1.4.1 (247513)\n\n• 번역 추가 44건, 원문 변경 17건 반영\n• 모드명과 고유명사 통일 및 조사 교정\n• 보호 중·모듈 표시 및 누락된 변수 복구\n• 이전 버전 선택 시 교정 파일 자동 제거\n\n2026.12.20  |  게임 2.1.3.1 (245539)\n\n• 시즌 스토리 제목 및 동적 임무 7종 번역 추가\n• 안정 개머리판 및 석판거리 구성 키 표시 보완\n• 한국어 표시용 아이템 및 임무 사전 확장\n\n2026.12.18  |  게임 2.1.3.1 (245539)\n\n• 신규 모듈과 총기 부품, 의료품, 실드 설명을 갱신했습니다.\n• 맹수 테크놀로지와 시즌 임무에서 제목과 본문이 섞이던 문제를 수정했습니다.\n• 연속 임무 번호, 목표 수치와 문장 순서를 교정했습니다.\n• 비어 있던 안내 문구를 복구하고 캐릭터와 지역 이름을 통일했습니다.\n• 기존 12.18 사용자도 같은 날짜를 선택해 다시 적용할 수 있습니다.\n\n2026.12.12\n\n• 한국어 커스텀 번역과 로비·공통 UI 번역을 추가했습니다.\n\n※ 번역 패치는 음성 파일을 변경하지 않습니다."),
        312 => ("커스텀 번역", core::TRANSLATIONS[0].notice),
        310 => (
            "언어 적용",
            "게임을 종료한 뒤 적용하세요. 원본 파일 대신 추가 언어 PAK를 설치합니다. 다시 실행하면 선택한 설정을 불러옵니다.",
        ),
        _ => (
            "이전 상태 복구",
            "처음 적용하기 전의 추가 언어 파일 상태로 되돌립니다. 기존 언어 파일이 있었다면 복원하고, 없었다면 이 도구가 만든 파일을 제거합니다.",
        ),
    }
}
fn color(rgb: u32) -> u32 {
    ((rgb & 255) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 255)
}
unsafe fn panel(dc: HDC, r: RECT, fill: u32, edge: u32, radius: i32) {
    unsafe {
        let brush = CreateSolidBrush(color(fill));
        let pen = CreatePen(PS_SOLID, 1, color(edge));
        let old_b = SelectObject(dc, brush as _);
        let old_p = SelectObject(dc, pen as _);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, old_b);
        SelectObject(dc, old_p);
        DeleteObject(brush as _);
        DeleteObject(pen as _);
    }
}
unsafe fn paint(h: HWND, a: &App) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(h, &mut ps);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let b = CreateSolidBrush(color(0xf3f4f6));
        FillRect(dc, &r, b);
        DeleteObject(b as _);
        let n = |x: i32| x * a.dpi as i32 / 96;
        for (top, bottom) in [(104, 336), (348, 464)] {
            panel(
                dc,
                RECT {
                    left: n(32),
                    top: n(top),
                    right: r.right - n(32),
                    bottom: n(bottom),
                },
                0xffffff,
                0xe1e4e8,
                n(16),
            );
        }
        // A small accent rule anchors the product header, not a logo.
        let b = CreateSolidBrush(color(0xea7d24));
        FillRect(
            dc,
            &RECT {
                left: n(32),
                top: n(94),
                right: n(80),
                bottom: n(97),
            },
            b,
        );
        DeleteObject(b as _);
        EndPaint(h, &ps);
    }
}
unsafe fn draw_button(d: &DRAWITEMSTRUCT, a: &App) {
    unsafe {
        let disabled = d.itemState & ODS_DISABLED != 0;
        let pressed = d.itemState & ODS_SELECTED != 0;
        let primary = d.CtlID == APPLY as u32;
        let help = [110, 210, 211, 310, 311, 312].contains(&d.CtlID);
        let fill = if disabled {
            0xe7e9ed
        } else if pressed {
            if primary { 0xd87520 } else { 0xe7e9ed }
        } else if primary {
            0xf39748
        } else {
            0xffffff
        };
        panel(
            d.hDC,
            d.rcItem,
            fill,
            if primary && !disabled { fill } else { 0xd5d9df },
            8 * a.dpi as i32 / 96,
        );
        SetBkMode(d.hDC, TRANSPARENT as i32);
        SetTextColor(
            d.hDC,
            color(if disabled {
                0x818894
            } else if help {
                0x596375
            } else {
                0x202630
            }),
        );
        let old = SelectObject(d.hDC, a.font as _);
        let mut rect = d.rcItem;
        let title = core::wide(text(d.hwndItem));
        DrawTextW(
            d.hDC,
            title.as_ptr(),
            -1,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        if d.itemState & ODS_FOCUS != 0 {
            InflateRect(&mut rect, -4, -4);
            DrawFocusRect(d.hDC, &rect);
        }
        SelectObject(d.hDC, old);
    }
}
unsafe fn smoke_report(h: HWND, a: &App, path: &PathBuf) {
    unsafe {
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(h, &mut client);
        let mut controls = vec![];
        let mut all = true;
        for id in [
            1, 2, 3, 4, 5, VERSION, ROOT, BROWSE, FIND, CHECK, FOUND, FILES, TEXT, VOICE, PACK,
            CHANGELOG, CUSTOM, APPLY, RESTORE, 110, 210, 211, 310, 311, 312, STATUS, FOOTER,
        ] {
            let c = child(h, id);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(c, &mut r);
            let mut p = POINT {
                x: r.left,
                y: r.top,
            };
            ScreenToClient(h, &mut p);
            let width = r.right - r.left;
            let height = r.bottom - r.top;
            let fits = !c.is_null()
                && p.x >= 0
                && p.y >= 0
                && p.x + width <= client.right
                && p.y + height <= client.bottom;
            all &= fits;
            controls.push(serde_json::json!({"id":id,"x":p.x,"y":p.y,"width":width,"height":height,"within_client":fits}));
        }
        let report = serde_json::json!({"window_created":true,"logo_enabled":false,"footer_text":text(child(h,FOOTER)),"controls_within_client":all,"dpi":a.dpi,"text_choices":SendMessageW(child(h,TEXT),CB_GETCOUNT,0,0),"voice_choices":SendMessageW(child(h,VOICE),CB_GETCOUNT,0,0),"controls":controls});
        let _ = std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap_or_default());
    }
}
unsafe fn wnd_impl(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let c = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(h, GWLP_USERDATA, c.lpCreateParams as isize);
            return 1;
        }
        let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut App;
        if p.is_null() {
            return DefWindowProcW(h, msg, w, l);
        }
        let a = &mut *p;
        match msg {
            WM_CREATE => {
                a.dpi = GetDpiForWindow(h).max(96);
                add(h, 1, "STATIC", "Fate Trigger", SS_LEFT);
                add(h, CHANGELOG, "BUTTON", "Changelog", BS_OWNERDRAW as u32 | WS_TABSTOP);
                add(h, 5, "STATIC", "텍스트와 음성, 원하는 언어로", SS_LEFT);
                add(h, 2, "STATIC", "게임 위치", SS_LEFT);
                add(h, 3, "STATIC", "텍스트 언어", SS_LEFT);
                add(h, 4, "STATIC", "음성 언어", SS_LEFT);
                for id in [110, 210, 211, 310, 311, 312] {
                    add(h, id, "BUTTON", "?", BS_OWNERDRAW as u32 | WS_TABSTOP);
                }
                add(h, ROOT, "EDIT", "", ES_AUTOHSCROLL as u32 | WS_TABSTOP);
                add(
                    h,
                    BROWSE,
                    "BUTTON",
                    "폴더 선택",
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                );
                add(
                    h,
                    FIND,
                    "BUTTON",
                    "자동 찾기",
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                );
                add(
                    h,
                    CHECK,
                    "BUTTON",
                    "위치 확인",
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                );
                add(
                    h,
                    FILES,
                    "BUTTON",
                    "파일 목록",
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                );
                for id in [FOUND, TEXT, VOICE, PACK] {
                    add(
                        h,
                        id,
                        "COMBOBOX",
                        "",
                        CBS_DROPDOWNLIST as u32 | WS_VSCROLL | WS_TABSTOP,
                    );
                }
                add(
                    h,
                    APPLY,
                    "BUTTON",
                    "언어 적용",
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                );
                add(
                    h,
                    RESTORE,
                    "BUTTON",
                    "이전 상태 복구",
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                );
                add(
                    h,
                    CUSTOM,
                    "BUTTON",
                    "커스텀 번역",
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                );
                add(h, STATUS, "STATIC", "게임 위치를 선택하세요.", SS_LEFT);
                add(h, VERSION, "STATIC", "", SS_LEFT);
                add(h, FOOTER, "STATIC", "made by corsair", SS_LEFT);
                for pack in core::TRANSLATIONS {
                    SendMessageW(
                        child(h, PACK),
                        CB_ADDSTRING,
                        0,
                        core::wide(pack.date).as_ptr() as isize,
                    );
                }
                SendMessageW(child(h, PACK), CB_SETCURSEL, 0, 0);
                for t in TEXTS {
                    SendMessageW(
                        child(h, TEXT),
                        CB_ADDSTRING,
                        0,
                        core::wide(t.1).as_ptr() as isize,
                    );
                }
                for v in VOICES {
                    SendMessageW(
                        child(h, VOICE),
                        CB_ADDSTRING,
                        0,
                        core::wide(v.1).as_ptr() as isize,
                    );
                }
                SendMessageW(child(h, TEXT), CB_SETCURSEL, 0, 0);
                SendMessageW(child(h, VOICE), CB_SETCURSEL, 0, 0);
                fonts(h, a);
                for id in [FOUND, TEXT, VOICE, PACK] {
                    SendMessageW(
                        child(h, id),
                        CB_SETITEMHEIGHT,
                        usize::MAX,
                        (24 * a.dpi / 96) as isize,
                    );
                    SendMessageW(
                        child(h, id),
                        CB_SETITEMHEIGHT,
                        0,
                        (24 * a.dpi / 96) as isize,
                    );
                }
                layout(h, a);
                enable(h, a);
                if a.smoke.is_some() {
                    SetTimer(h, 1, 600, None);
                } else {
                    PostMessageW(h, WM_COMMAND, FIND as usize, 0);
                }
                0
            }
            WM_SIZE => {
                layout(h, a);
                0
            }
            WM_GETMINMAXINFO => {
                let m = &mut *(l as *mut MINMAXINFO);
                m.ptMinTrackSize.x = (820 * a.dpi / 96) as i32;
                m.ptMinTrackSize.y = (700 * a.dpi / 96) as i32;
                0
            }
            WM_DPICHANGED => {
                a.dpi = (w & 0xffff) as u32;
                let r = &*(l as *const RECT);
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                fonts(h, a);
                layout(h, a);
                0
            }
            WM_PAINT => {
                paint(h, a);
                0
            }
            WM_ERASEBKGND => 1,
            WM_DRAWITEM => {
                draw_button(&*(l as *const DRAWITEMSTRUCT), a);
                1
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                SetBkMode(w as HDC, OPAQUE as i32);
                SetBkColor(w as HDC, color(0xffffff));
                SetTextColor(w as HDC, color(0x202630));
                a.surface as isize
            }
            WM_CTLCOLORSTATIC => {
                let id = GetDlgCtrlID(l as HWND);
                SetBkMode(w as HDC, TRANSPARENT as i32);
                SetTextColor(
                    w as HDC,
                    color(if [5, VERSION, FOOTER].contains(&id) {
                        0x626c7a
                    } else {
                        0x202630
                    }),
                );
                if [2, 3, 4, VERSION].contains(&id) {
                    a.surface as isize
                } else {
                    a.background as isize
                }
            }
            WM_COMMAND => {
                let id = (w & 0xffff) as i32;
                let notification = ((w >> 16) & 0xffff) as u32;
                if [110, 210, 211, 310, 311, 312, CHANGELOG].contains(&id) {
                    let (title, body) = if id == 312 {
                        let idx = SendMessageW(child(h, PACK), CB_GETCURSEL, 0, 0) as usize;
                        (
                            "커스텀 번역",
                            core::TRANSLATIONS
                                .get(idx)
                                .unwrap_or(&core::TRANSLATIONS[0])
                                .notice,
                        )
                    } else {
                        help(id)
                    };
                    MessageBoxW(
                        h,
                        core::wide(body).as_ptr(),
                        core::wide(title).as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                    return 0;
                }
                if id == ROOT && notification == EN_CHANGE {
                    a.valid = false;
                    a.managed = false;
                    enable(h, a);
                    return 0;
                }
                if a.busy {
                    return 0;
                }
                if id == FILES {
                    let mut list = format!("게임 위치: {}\n\n", text(child(h, ROOT)));
                    for file in [
                        "S1Game/LocalVersion.txt",
                        "rail_files/rail_game_build_info.dat",
                        "S1Game/Binaries/Win64/S1Game-Win64-Shipping.exe",
                    ] {
                        list.push_str(file);
                        list.push('\n');
                    }
                    if let Ok(files) = core::pak_files(&PathBuf::from(text(child(h, ROOT)))) {
                        for path in files {
                            list.push_str(&core::display(&path));
                            list.push('\n');
                        }
                    }
                    MessageBoxW(
                        h,
                        core::wide(&list).as_ptr(),
                        core::wide("게임 파일 목록").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                    return 0;
                }
                if id == BROWSE {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Fate Trigger 설치 폴더")
                        .pick_folder()
                    {
                        set_text(child(h, ROOT), &core::display(&path));
                        job(h, a, CHECK, path, String::new(), String::new());
                    }
                    return 0;
                }
                if id == FOUND && notification == CBN_SELCHANGE {
                    let i = SendMessageW(child(h, FOUND), CB_GETCURSEL, 0, 0);
                    if let Some(path) = a.candidates.get(i as usize).cloned() {
                        set_text(child(h, ROOT), &core::display(&path));
                        job(h, a, CHECK, path, String::new(), String::new());
                    }
                    return 0;
                }
                if [FIND, CHECK, APPLY, RESTORE, CUSTOM].contains(&id) {
                    let root = PathBuf::from(text(child(h, ROOT)));
                    let ti = SendMessageW(child(h, TEXT), CB_GETCURSEL, 0, 0) as usize;
                    let vi = SendMessageW(child(h, VOICE), CB_GETCURSEL, 0, 0) as usize;
                    let t = TEXTS.get(ti).unwrap_or(&TEXTS[0]);
                    let v = VOICES.get(vi).unwrap_or(&VOICES[0]);
                    if id == CUSTOM {
                        let idx = SendMessageW(child(h, PACK), CB_GETCURSEL, 0, 0) as usize;
                        let Some(pack) = core::TRANSLATIONS.get(idx) else {
                            return 0;
                        };
                        let date = pack.date;
                        let msg = format!(
                            "예: {date} 한국어 커스텀 번역 적용 (음성: {})\n아니요: 커스텀 번역만 해제\n취소: 변경하지 않음",
                            v.1
                        );
                        let action = match MessageBoxW(
                            h,
                            core::wide(msg).as_ptr(),
                            core::wide("커스텀 번역").as_ptr(),
                            MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON3,
                        ) {
                            IDYES => CUSTOM,
                            IDNO => REMOVE_CUSTOM,
                            _ => return 0,
                        };
                        job(h, a, action, root, date.into(), v.0.into());
                        return 0;
                    }
                    if id == APPLY || id == RESTORE {
                        let prompt = if id == APPLY {
                            format!(
                                "텍스트: {}\n음성: {}\n\n선택한 설정을 적용하시겠습니까?",
                                t.1, v.1
                            )
                        } else {
                            "적용 직전의 추가 파일 상태로 복구하시겠습니까?".into()
                        };
                        if MessageBoxW(
                            h,
                            core::wide(&prompt).as_ptr(),
                            core::wide("확인").as_ptr(),
                            MB_YESNO | MB_ICONQUESTION,
                        ) != IDYES
                        {
                            return 0;
                        }
                    }
                    job(h, a, id, root, t.0.into(), v.0.into());
                    return 0;
                }
                0
            }
            DONE => {
                while let Ok(e) = a.rx.try_recv() {
                    a.busy = false;
                    if e.action == FIND && e.ok {
                        a.candidates = e.paths;
                        SendMessageW(child(h, FOUND), CB_RESETCONTENT, 0, 0);
                        for path in &a.candidates {
                            SendMessageW(
                                child(h, FOUND),
                                CB_ADDSTRING,
                                0,
                                core::wide(core::display(path)).as_ptr() as isize,
                            );
                        }
                        if a.candidates.len() == 1 {
                            let root = a.candidates[0].clone();
                            SendMessageW(child(h, FOUND), CB_SETCURSEL, 0, 0);
                            set_text(child(h, ROOT), &core::display(&root));
                            job(h, a, CHECK, root, String::new(), String::new());
                        } else {
                            set_text(
                                child(h, STATUS),
                                if a.candidates.is_empty() {
                                    "설치 위치를 찾지 못했습니다. 폴더를 직접 선택하세요."
                                } else {
                                    "설치 위치가 여러 개입니다. 목록에서 선택하세요."
                                },
                            );
                        }
                    } else {
                        a.valid = e.ok;
                        a.managed = false;
                        if let Some(info) = e.info {
                            a.managed = info.tool_managed;
                            set_text(child(h, ROOT), &core::display(&info.root));
                            set_text(
                                child(h, VERSION),
                                &format!(
                                    "버전 {}    빌드 {}    PAK {}개",
                                    info.version, info.repo_build_id, info.pak_count
                                ),
                            );
                            a.valid = true;
                            a.managed = info.tool_managed;
                            if let Some(t) = info.current_text
                                && let Some(i) = TEXTS.iter().position(|x| x.0 == t)
                            {
                                SendMessageW(child(h, TEXT), CB_SETCURSEL, i, 0);
                            }
                            if let Some(v) = info.current_voice
                                && let Some(i) = VOICES.iter().position(|x| x.0 == v)
                            {
                                SendMessageW(child(h, VOICE), CB_SETCURSEL, i, 0);
                            }
                        }
                        set_text(child(h, STATUS), &e.message);
                        if !e.ok {
                            set_text(
                                child(h, VERSION),
                                if e.action == CHECK {
                                    "설치 위치를 다시 확인하세요"
                                } else {
                                    "작업 실패 · 상태를 다시 검사하세요."
                                },
                            );
                        }
                    }
                    enable(h, a);
                }
                0
            }
            WM_TIMER => {
                if let Some(path) = a.smoke.clone() {
                    smoke_report(h, a, &path);
                    KillTimer(h, 1);
                    DestroyWindow(h);
                }
                0
            }
            WM_CLOSE => {
                if a.busy {
                    MessageBoxW(
                        h,
                        core::wide("파일 작업이 끝난 뒤 닫아 주세요.").as_ptr(),
                        core::wide("작업 중").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                } else {
                    DestroyWindow(h);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}
unsafe extern "system" fn wnd_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        wnd_impl(h, m, w, l)
    }))
    .unwrap_or_else(|_| {
        unsafe {
            PostQuitMessage(2);
        }
        0
    })
}
pub fn run(smoke: Option<PathBuf>) -> anyhow::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(null());
        let name = core::wide("FateLanguageToolWindow");
        let mut cls: WNDCLASSW = std::mem::zeroed();
        cls.lpfnWndProc = Some(wnd_proc);
        cls.hInstance = inst;
        cls.lpszClassName = name.as_ptr();
        cls.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        cls.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        cls.hbrBackground = GetSysColorBrush(COLOR_WINDOW);
        anyhow::ensure!(RegisterClassW(&cls) != 0, "창 클래스를 만들 수 없습니다.");
        let mut app = Box::new(App::new(smoke));
        let h = CreateWindowExW(
            0,
            name.as_ptr(),
            core::wide(concat!("Fate Trigger 언어 설정", " v", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            (860 * GetDpiForSystem() / 96) as i32,
            (720 * GetDpiForSystem() / 96) as i32,
            null_mut(),
            null_mut(),
            inst,
            &mut *app as *mut App as *mut _,
        );
        anyhow::ensure!(!h.is_null(), "프로그램 창을 만들 수 없습니다.");
        ShowWindow(h, SW_SHOW);
        UpdateWindow(h);
        let mut msg: MSG = std::mem::zeroed();
        loop {
            let result = GetMessageW(&mut msg, null_mut(), 0, 0);
            if result <= 0 {
                break;
            }
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !app.font.is_null() {
            DeleteObject(app.font as _);
        }
        if !app.heading.is_null() {
            DeleteObject(app.heading as _);
        }
        DeleteObject(app.surface as _);
        DeleteObject(app.background as _);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn help_copy_has_no_removed_notices() {
        for id in [110, 210, 211, 310, 311, 312] {
            let (_, body) = super::help(id);
            for removed in [
                "2.1.1.2",
                "243022",
                "Japanese",
                "서버가 닫혀",
                "개인 설정 파일",
                "backups",
                "런처 실행 제한",
            ] {
                assert!(!body.contains(removed));
            }
        }
    }
}
