//! Release history dialog. The four version buttons are reused on each page.
use super::*;

const DIALOG: usize = 134;
const NEWER: i32 = 700;
const FIRST: i32 = 701;
const OLDER: i32 = 705;
const WIDTH: usize = (OLDER - FIRST) as usize;
const TITLE: i32 = 710;
const BODY: i32 = 711;
const PAGE: i32 = 712;

// Newest first. Retain the original dates for translation-only updates.
#[rustfmt::skip]
const NOTES: &[(&str, &str, &[&str])] = &[
    ("1.3.4", "버전별 변경 내역", &[
        "변경 내역을 열면 최신 버전의 내용이 먼저 보입니다.",
        "위에서 버전을 선택하거나 양옆 화살표로 다른 기록을 볼 수 있습니다.",
    ]),
    ("1.3.3", "무기 스킨 이름 교정", &[
        "총기명 옆에 표시되는 스킨 이름도 한국어로 표시합니다.",
        "설치 파일이 호환되면 아이템 이름 표도 함께 교정합니다.",
        "변경 사항을 반영하려면 1월 1일 교정판을 다시 적용하세요.",
    ]),
    ("1.3.2", "FateLanguageSwitch", &[
        "프로그램 이름을 FateLanguageSwitch로 바꾸고 창 아이콘을 변경했습니다.",
    ]),
    ("1.3.1", "미더빙 중국어 음성 끄기", &[
        "대체 음성을 재생하는 대신 설치된 음성 목록을 대조합니다.",
        "언어별로 어떤 음성이 무음 처리됐는지 상세 로그에서 확인할 수 있습니다.",
    ]),
    ("1.3.0", "한국어 교정판 · 2027.01.01", &[
        "무기 스킨·상점·RUSH 등 86개 번역 항목과 임무 수치를 교정했습니다.",
        "설치 파일이 호환되면 화면 문구 18곳도 교정합니다.",
    ]),
    ("1.2.9", "상세 로그", &[
        "작업 단계와 오류, 음성 연결 목록을 확인할 수 있습니다.",
        "로그 전체를 한 번에 복사할 수 있습니다.",
    ]),
    ("1.2.8", "음성 언어 전환", &[
        "음성 언어를 바꿔도 보정 옵션의 체크 상태를 유지합니다.",
        "보정 목록은 새로 선택한 언어에 맞춰 변경됩니다.",
    ]),
    ("1.2.7", "음성 보정 확대", &[
        "민디 Q 종료 시 영어·한국어 발동 음성을 재사용합니다.",
        "일본어·영어 RUSH 회복 안내 음성을 보정했습니다.",
        "특수 버전 캐릭터는 기존 목소리를 유지합니다.",
    ]),
    ("1.2.6", "민디 Q 종료 음성", &[
        "일본어 설정에서 Q 종료·해제 음성 3개를 전술 스킬 음성으로 바꿨습니다.",
    ]),
    ("1.2.5", "음성 우선순위", &[
        "선택한 언어 → 같은 행동의 예비 음성 → 중국어 순으로 연결합니다.",
    ]),
    ("1.2.4", "미더빙 중국어 음성 끄기 · 실험 기능", &[
        "대체할 음성이 있는 언어에 한해 로컬 보정 옵션을 추가했습니다.",
    ]),
    ("1.2.3", "한국어 교정판", &[
        "한국어를 선택했을 때만 커스텀 번역 사용 여부를 묻습니다.",
        "게임 버전이나 빌드 번호가 달라도 적용할 수 있습니다.",
    ]),
    ("2026.12.25", "한국어 번역 교정", &[
        "번역 44건을 추가하고 변경된 원문 17건을 반영했습니다.",
        "모드명과 고유명사를 통일하고 조사를 다듬었습니다.",
        "‘보호 중’과 ‘모듈’ 표시를 교정하고 누락된 변수를 복구했습니다.",
        "이전 버전을 선택하면 교정 파일을 자동으로 제거합니다.",
    ]),
    ("2026.12.20", "시즌 스토리와 임무 · 게임 2.1.3.1 (245539)", &[
        "시즌 스토리 제목과 동적 임무 7종의 번역을 추가했습니다.",
        "안정 개머리판과 석판거리 구성 키 표시를 보완했습니다.",
        "아이템과 임무의 한국어 표시 사전을 확장했습니다.",
    ]),
    ("2026.12.18", "아이템과 임무 교정 · 게임 2.1.3.1 (245539)", &[
        "신규 모듈과 총기 부품, 의료품, 실드 설명을 갱신했습니다.",
        "맹수 테크놀로지와 시즌 임무의 제목과 본문이 섞이던 문제를 고쳤습니다.",
        "연속 임무 번호와 목표 수치, 문장 순서를 바로잡았습니다.",
        "빈 안내 문구를 복구하고 캐릭터와 지역 이름을 통일했습니다.",
        "12월 18일 버전을 사용 중이라면 같은 날짜로 다시 적용할 수 있습니다.",
    ]),
    ("2026.12.12", "한국어 커스텀 번역", &[
        "한국어 커스텀 번역과 로비·공통 화면 번역을 추가했습니다.",
        "번역 패치는 음성 파일을 변경하지 않습니다.",
    ]),
];

fn target(current: usize, id: i32) -> Option<usize> {
    let start = current / WIDTH * WIDTH;
    let next = match id {
        NEWER => start.checked_sub(WIDTH)?,
        OLDER => start + WIDTH,
        FIRST..OLDER => start + (id - FIRST) as usize,
        _ => return None,
    };
    (next < NOTES.len()).then_some(next)
}

unsafe fn select(h: HWND, index: usize) {
    unsafe {
        let (_, title, lines) = NOTES[index];
        let page = index / WIDTH;
        SetWindowLongPtrW(h, GWLP_USERDATA, index as isize);
        for id in NEWER..=OLDER {
            let button = child(h, id);
            let next = target(index, id);
            if (FIRST..OLDER).contains(&id) {
                if let Some(i) = next {
                    set_text(button, NOTES[i].0);
                }
                ShowWindow(button, if next.is_some() { SW_SHOWNA } else { SW_HIDE });
            }
            EnableWindow(button, next.is_some() as i32);
            InvalidateRect(button, null(), 1);
        }
        set_text(child(h, TITLE), title);
        let body = child(h, BODY);
        set_text(body, &format!("•  {}", lines.join("\r\n\r\n•  ")));
        let mut scroll = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE,
            ..Default::default()
        };
        if GetScrollInfo(body, SB_VERT, &mut scroll) != 0 {
            let overflow = scroll.nMax - scroll.nMin + 1 > scroll.nPage as i32;
            ShowScrollBar(body, SB_VERT, overflow as i32);
        }
        set_text(
            child(h, PAGE),
            &format!("{} / {} 페이지", page + 1, NOTES.len().div_ceil(WIDTH)),
        );
    }
}

unsafe fn draw(h: HWND, d: &DRAWITEMSTRUCT) {
    unsafe {
        let id = d.CtlID as i32;
        let selected = FIRST + (GetWindowLongPtrW(h, GWLP_USERDATA) as usize % WIDTH) as i32;
        let disabled = d.itemState & ODS_DISABLED != 0;
        let active = id == selected;
        let fill = if d.itemState & ODS_SELECTED != 0 {
            if active { 0xe78330 } else { 0xe7e9ed }
        } else if active {
            0xf39748
        } else if id == IDCANCEL {
            0x252d39
        } else {
            0xffffff
        };
        let dc = d.hDC;
        let saved = SaveDC(dc);
        FillRect(dc, &d.rcItem, GetSysColorBrush(COLOR_WINDOW));
        panel(
            dc,
            d.rcItem,
            fill,
            if active || id == IDCANCEL {
                fill
            } else {
                0xd5d9df
            },
            (10 * GetDpiForWindow(h) / 96) as i32,
        );
        let ink = if disabled {
            0xbac0ca
        } else if id == IDCANCEL && fill == 0x252d39 {
            0xffffff
        } else {
            0x202630
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color(ink));
        let mut r = d.rcItem;
        let font = if id == NEWER || id == OLDER {
            child(h, TITLE)
        } else {
            d.hwndItem
        };
        SelectObject(dc, SendMessageW(font, WM_GETFONT, 0, 0) as _);
        DrawTextW(
            dc,
            core::wide(text(d.hwndItem)).as_ptr(),
            -1,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        if d.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
            InflateRect(&mut r, -4, -4);
            DrawFocusRect(dc, &r);
        }
        RestoreDC(dc, saved);
    }
}

unsafe extern "system" fn dialog(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                window_icons(h, GetDpiForWindow(h));
                let mut lf = LOGFONTW::default();
                let base = SendMessageW(h, WM_GETFONT, 0, 0);
                if GetObjectW(
                    base as _,
                    size_of::<LOGFONTW>() as i32,
                    (&mut lf as *mut LOGFONTW).cast(),
                ) != 0
                {
                    lf.lfHeight = lf.lfHeight * 4 / 3;
                    lf.lfWeight = 700;
                    let bold = CreateFontIndirectW(&lf);
                    if !bold.is_null() {
                        SendMessageW(child(h, TITLE), WM_SETFONT, bold as usize, 0);
                        SetWindowLongPtrW(child(h, TITLE), GWLP_USERDATA, bold as isize);
                    }
                }
                select(h, 0);
                1
            }
            WM_COMMAND => {
                let id = (w & 0xffff) as i32;
                if id == IDCANCEL {
                    EndDialog(h, 1);
                } else if w >> 16 == BN_CLICKED as usize {
                    let current = GetWindowLongPtrW(h, GWLP_USERDATA) as usize;
                    if let Some(index) = target(current, id) {
                        select(h, index);
                        if id == NEWER || id == OLDER {
                            SendMessageW(h, WM_NEXTDLGCTL, child(h, FIRST) as usize, 1);
                        }
                    }
                }
                1
            }
            WM_DRAWITEM => {
                draw(h, &*(l as *const DRAWITEMSTRUCT));
                1
            }
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let id = GetDlgCtrlID(l as HWND);
                SetTextColor(
                    w as HDC,
                    color(if id == PAGE { 0x667180 } else { 0x202630 }),
                );
                SetBkColor(w as HDC, color(0xffffff));
                GetSysColorBrush(COLOR_WINDOW) as isize
            }
            WM_CLOSE => EndDialog(h, 1) as isize,
            WM_DESTROY => {
                let font = GetWindowLongPtrW(child(h, TITLE), GWLP_USERDATA);
                if font != 0 {
                    DeleteObject(font as _);
                }
                1
            }
            _ => 0,
        }
    }
}

pub(super) unsafe fn show(owner: HWND) {
    unsafe {
        if DialogBoxParamW(
            GetModuleHandleW(null()),
            DIALOG as *const u16,
            owner,
            Some(dialog),
            0,
        ) == -1
        {
            let err = std::io::Error::last_os_error();
            MessageBoxW(
                owner,
                core::wide(format!("변경 내역을 열 수 없습니다.\n{err}")).as_ptr(),
                core::wide("변경 내역").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_starts_at_current_version_and_preserves_old_dates() {
        assert_eq!(NOTES[0].0, env!("CARGO_PKG_VERSION"));
        assert_eq!(NOTES.last().unwrap().0, "2026.12.12");
        for (i, &(version, title, lines)) in NOTES.iter().enumerate() {
            assert!(!title.is_empty() && !lines.is_empty());
            assert!(NOTES[..i].iter().all(|entry| entry.0 != version));
            assert_eq!(target(i, FIRST + (i % WIDTH) as i32), Some(i));
        }
    }

    #[test]
    fn pages_stop_at_both_ends_and_ignore_unrelated_buttons() {
        assert_eq!(target(0, NEWER), None);
        assert_eq!(target(WIDTH - 1, OLDER), Some(WIDTH));
        assert_eq!(target(WIDTH, NEWER), Some(0));
        assert_eq!(target(NOTES.len() - 1, OLDER), None);
        assert_eq!(target(0, IDCANCEL), None);
    }
}
