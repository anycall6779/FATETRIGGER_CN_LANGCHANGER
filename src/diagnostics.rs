use super::{APPLY, CHECK, CUSTOM, Event, FIND, RESTORE};
use crate::voice;
use std::collections::VecDeque;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct History {
    entries: VecDeque<String>,
    number: usize,
}

impl History {
    pub(super) fn begin(&mut self, action: i32, t: &str, v: &str, fix: bool) {
        self.number += 1;
        let name = match action {
            FIND => "설치 위치 검색".into(),
            CHECK => "설치 검사".into(),
            APPLY => format!("기본 언어 적용 | 텍스트={t} 음성={v}"),
            CUSTOM => format!("커스텀 번역 적용 | ko-KR 번역={t} 음성={v}"),
            RESTORE => "복구".into(),
            _ => "알 수 없는 작업".into(),
        };
        let mut line = format!("#{} {name}", self.number);
        if matches!(action, APPLY | CUSTOM) {
            write!(line, " | 중국어 무음 요청={}", if fix { "켜짐" } else { "꺼짐" }).unwrap();
        }
        self.entries.push_front(line);
        self.entries.truncate(12);
    }

    pub(super) fn finish(&mut self, event: &Event) {
        let log = self.entries.front_mut().expect("job started");
        let status = if event.ok { "완료" } else { "실패" };
        writeln!(log, " | {status} ({} ms)", event.elapsed).unwrap();
        log.push_str(&event.trace);
        if event.action == FIND && event.ok {
            writeln!(log, "설치 후보 {}곳", event.paths.len()).unwrap();
        }
        if let Some(i) = &event.info {
            writeln!(log, "게임 {} / 빌드 {} / PAK {}개", i.version, i.repo_build_id, i.pak_count).unwrap();
            writeln!(log, "관리 기록: 텍스트={} 음성={} 무음={}건 | 추가 PAK={}",
                i.current_text.as_deref().unwrap_or("-"), i.current_voice.as_deref().unwrap_or("-"),
                i.voice_mutes, if i.overlay_present { "있음" } else { "없음" }).unwrap();
        }
        writeln!(log, "{}", event.message).unwrap();
        if !event.ok {
            log.push_str("확인: 마지막 단계와 오류 원인을 확인한 뒤 위치 확인으로 상태를 다시 검사하세요.\n");
        }
    }

    pub(super) fn render(&self, code: &str, enabled: bool, busy: bool) -> String {
        let mut out = String::from("FateLanguageSwitch | 최근 12건 · 종료 시 삭제 · 게임 재생 기록 아님\n");
        if busy { out.push_str("작업 진행 중 · 완료 후 결과가 갱신됩니다.\n"); }
        if self.entries.is_empty() { out.push_str("아직 실행한 작업이 없습니다.\n"); }
        for entry in &self.entries {
            writeln!(out, "\n{entry}").unwrap();
        }
        writeln!(out, "\n[선택 미리보기 · 적용 결과 아님] {code} | 미더빙 중국어 음성 끄기: {}",
            if !voice::supported(code) { "사용 안 함" } else if enabled { "켜짐" } else { "꺼짐" }).unwrap();
        out.push_str("적용 시 설치된 음성 목록을 대조합니다. 언어 미확인 녹음과 특수 버전은 유지합니다.\n");
        out.replace("\r\n", "\n").replace('\n', "\r\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_is_not_a_static_route_table() {
        let h = History::default();
        assert!(h.render("ja",true,false).contains("켜짐"));
        assert!(h.render("zh-Hans",true,false).contains("사용 안 함"));
        assert!(h.render("en",false,false).contains("꺼짐"));
    }
    #[test]
    fn failed_request_is_not_a_receipt() {
        let mut h = History::default();
        for _ in 0..13 { h.begin(APPLY, "ko-KR", "ja", true); }
        h.finish(&Event { action: APPLY, paths: vec![], info: None, message: "error".into(),
            trace: "step\n".into(), elapsed: 4, ok: false });
        let text = h.render("ko", false, false);
        assert!(text.contains("실패") && text.contains("step") && text.contains("error"));
        assert!(!text.contains("#1 ") && !text.contains("이 작업에 적용한 연결"));
        assert!(!text.contains("04008 → 04003"));
    }
}
