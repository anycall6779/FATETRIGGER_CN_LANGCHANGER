#[path = "january.rs"]
mod january;
use crate::{build_config::*, pak};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};

const STATE_DIR: &str = "S1Game/Saved/FateLanguageTool";
const SETTINGS: [&str; 4] = [
    "localstorage.json",
    "Config/Windows/GameUserSettings.ini",
    "Windows/GenericUserSetting.ini",
    "Windows/GenericVoiceSetting.ini",
];
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
pub fn display(path: &Path) -> String {
    path.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned()
}
pub fn normalize(path: &Path) -> Result<PathBuf> {
    let start = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let mut cur = Some(start);
    for _ in 0..6 {
        if let Some(p) = cur {
            if p.join("S1Game/Binaries/Win64/S1Game-Win64-Shipping.exe")
                .is_file()
                && p.join("S1Game/Content/Paks").is_dir()
            {
                return fs::canonicalize(p).context("게임 경로를 확인할 수 없습니다.");
            }
            cur = p.parent();
        }
    }
    bail!(
        "Fate Trigger 설치 폴더가 아닙니다. FateTrigger.exe 또는 S1Game 폴더가 있는 위치를 선택하세요."
    )
}
pub fn running_game() -> Result<Vec<u32>> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        ensure!(
            snap != INVALID_HANDLE_VALUE,
            "실행 중인 게임을 확인할 수 없습니다."
        );
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        let mut ids = Vec::new();
        while ok != 0 {
            let n = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..n]);
            if name.eq_ignore_ascii_case("S1Game-Win64-Shipping.exe")
                || name.eq_ignore_ascii_case("FateTrigger.exe")
            {
                ids.push(e.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        Ok(ids)
    }
}
#[cfg(test)]
fn stopped() -> Result<()> {
    Ok(())
}
#[cfg(not(test))]
fn stopped() -> Result<()> {
    ensure!(
        running_game()?.is_empty(),
        "게임을 완전히 종료한 뒤 적용 또는 복구하세요."
    );
    Ok(())
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info {
    pub root: PathBuf,
    pub version: String,
    pub repo_build_id: String,
    pub changelist: u64,
    pub pak_count: usize,
    pub current_text: Option<String>,
    pub current_voice: Option<String>,
    pub voice_mutes: usize,
    #[serde(default)]
    pub mute_chinese: bool,
    pub overlay_present: bool,
    pub tool_managed: bool,
}
pub fn inspect(path: &Path) -> Result<Info> {
    trace("게임 경로 확인");
    let root = normalize(path)?;
    trace("실행 파일 및 PAK 검사");
    validate(&root)?;
    let state = read_state(&root)?;
    let active = state.as_ref().filter(|s| !s.restored);
    let (version, repo_build_id, changelist) = installed_metadata(&root);
    Ok(Info {
        root: root.clone(),
        version,
        repo_build_id,
        changelist,
        pak_count: pak_files(&root)?.len(),
        current_text: active.map(|s| s.text.clone()),
        current_voice: active.map(|s| s.voice.clone()),
        voice_mutes: active.map_or(0, |s| s.voice_mutes),
        mute_chinese: active.is_some_and(|s| s.mute_chinese),
        overlay_present: overlay(&root).exists(),
        tool_managed: active.is_some(),
    })
}
pub fn pak_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(root.join("S1Game/Content/Paks"))? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pak"))
            && !entry.file_name().eq_ignore_ascii_case(OVERLAY)
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}
pub fn validate(root: &Path) -> Result<()> {
    let exe = root.join("S1Game/Binaries/Win64/S1Game-Win64-Shipping.exe");
    ensure!(
        File::open(exe).context("S1Game-Win64-Shipping.exe 열기 실패")?.metadata()?.len() > 0,
        "게임 실행 파일이 비어 있습니다."
    );
    let paks = pak_files(root)?;
    ensure!(!paks.is_empty(), "게임 PAK 파일을 찾지 못했습니다.");
    for path in paks {
        ensure!(
            File::open(&path).with_context(|| format!("PAK 열기 실패: {:?}", path.file_name()))?.metadata()?.len() > 0,
            "빈 게임 파일입니다: {}",
            display(&path)
        );
    }
    Ok(())
}
fn installed_metadata(root: &Path) -> (String, String, u64) {
    let local = fs::read_to_string(root.join("S1Game/LocalVersion.txt"))
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "알 수 없음".into());
    let rail = fs::read(root.join("rail_files/rail_game_build_info.dat"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .unwrap_or_default();
    // Hotfixes can change the launcher's version while LocalVersion.txt stays unchanged.
    let version = rail["version_name"]
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .unwrap_or(local);
    let repo = rail["repo_build_id"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| rail["repo_build_id"].as_u64().map(|n| n.to_string()))
        .unwrap_or_else(|| "알 수 없음".into());
    (
        version,
        repo,
        rail["changelist"].as_u64().unwrap_or_default(),
    )
}
pub fn overlay(root: &Path) -> PathBuf {
    root.join("S1Game/Content/Paks").join(OVERLAY)
}
fn directory(root: &Path) -> PathBuf {
    root.join(STATE_DIR)
}
fn no_reparse(root: &Path, path: &Path) -> Result<()> {
    ensure!(path.starts_with(root), "허용한 게임 경로 밖의 작업입니다.");
    let rel = path.strip_prefix(root)?;
    let mut p = root.to_owned();
    for c in rel.components() {
        ensure!(
            matches!(c, std::path::Component::Normal(_)),
            "잘못된 상대 경로입니다."
        );
        p.push(c);
        if let Ok(m) = fs::symlink_metadata(&p) {
            ensure!(
                m.file_attributes() & 0x400 == 0,
                "연결 또는 재분석 지점에는 쓰지 않습니다: {}",
                display(&p)
            );
        }
    }
    Ok(())
}
fn ensure_dir(root: &Path, path: &Path) -> Result<()> {
    no_reparse(root, path)?;
    fs::create_dir_all(path)
        .context("백업 폴더를 만들 수 없습니다. 설치 폴더 쓰기 권한을 확인하세요.")?;
    no_reparse(root, path)
}
fn lock(root: &Path) -> Result<File> {
    let d = directory(root);
    ensure_dir(root, &d)?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(d.join("operation.lock"))
        .context("다른 언어 설정 작업이 진행 중이거나 폴더 권한이 없습니다.")
}
fn stamp() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}
fn atomic_write(root: &Path, path: &Path, data: &[u8]) -> Result<()> {
    no_reparse(root, path)?;
    let temp = path.with_extension(format!("tmp-{}", stamp()));
    no_reparse(root, &temp)?;
    let result = (|| -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .context("임시 파일을 만들 수 없습니다. 쓰기 권한을 확인하세요.")?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        ensure!(fs::read(&temp)? == data, "쓰기 검증 실패");
        let ok = unsafe {
            MoveFileExW(
                wide(&temp).as_ptr(),
                wide(path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        ensure!(
            ok != 0,
            "파일 교체 실패: {}",
            std::io::Error::last_os_error()
        );
        Ok(())
    })();
    if temp.exists() {
        let _ = fs::remove_file(&temp);
    }
    result
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub schema: u32,
    pub backup_id: String,
    pub baseline_sha256: Option<String>,
    pub installed_sha256: String,
    pub previous_sha256: Option<String>,
    pub text: String,
    pub voice: String,
    #[serde(default)]
    pub voice_mutes: usize,
    #[serde(default)]
    pub mute_chinese: bool,
    pub pending: bool,
    pub restored: bool,
}
fn read_state(root: &Path) -> Result<Option<State>> {
    let p = directory(root).join("state.json");
    match fs::read(&p) {
        Ok(b) => {
            let s: State = serde_json::from_slice(&b)
                .context("설정 기록을 읽을 수 없습니다. 기존 파일을 덮어쓰지 않습니다.")?;
            ensure!(
                s.schema == 1
                    && s.backup_id.len() < 80
                    && s.backup_id.chars().all(|c| c.is_ascii_digit() || c == '-'),
                "설정 기록 형식이 올바르지 않습니다."
            );
            Ok(Some(s))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn save_state(root: &Path, state: &State) -> Result<()> {
    atomic_write(
        root,
        &directory(root).join("state.json"),
        &serde_json::to_vec_pretty(state)?,
    )
}
pub fn apply(path: &Path, text: &str, voice: &str) -> Result<Info> {
    configure(path, voice, false, PROOF_DATE, Some(text), false)
}
const CUSTOM_FILES: [(&str, &[u8]); 2] = [
    (
        "pakchunk9997-CNTOKRUI_P.pak",
        include_bytes!("../assets/pakchunk9997-CNTOKRUI_P.pak"),
    ),
    (
        "pakchunk9998-CNTOKRFullKO_P.pak",
        include_bytes!("../assets/pakchunk9998-CNTOKRFullKO_P.pak"),
    ),
];
pub struct Translation {
    pub date: &'static str,
    pub notice: &'static str,
    pub files: [(&'static str, &'static [u8]); 2],
}
fn previous_dec18(name: &str, data: &[u8]) -> bool {
    let digest = match name {
        "pakchunk9997-CNTOKRUI_P.pak" => "faf80dcb5522b49edd00d7298547ef902fd02f643b83b52e8631c80cc892cd3b",
        "pakchunk9998-CNTOKRFullKO_P.pak" => "6f3d72c49ace6ce2fbf9e7cbd22045d4882bc2ab23c95271d457128758ad66e0",
        _ => return false,
    };
    pak::sha256(data).eq_ignore_ascii_case(digest)
}
const UPDATED_FILES: [(&str, &[u8]); 2] = [
    (
        "pakchunk9997-CNTOKRUI_P.pak",
        include_bytes!("../assets/20261220/pakchunk9997-CNTOKRUI_P.pak"),
    ),
    (
        "pakchunk9998-CNTOKRFullKO_P.pak",
        include_bytes!("../assets/20261220/pakchunk9998-CNTOKRFullKO_P.pak"),
    ),
];
const DEC18_FILES: [(&str, &[u8]); 2] = [
    (
        "pakchunk9997-CNTOKRUI_P.pak",
        include_bytes!("../assets/245539/pakchunk9997-CNTOKRUI_P.pak"),
    ),
    (
        "pakchunk9998-CNTOKRFullKO_P.pak",
        include_bytes!("../assets/245539/pakchunk9998-CNTOKRFullKO_P.pak"),
    ),
];
// Accept only the local preview of the same correction when upgrading.
const PROOF_PREVIEW_SHA256: &str = "81555d8cb48a59eedd51fac246ec0a48a1eea42c05b3765f2a0d05e5b6f5df65";
const PROOF_DATE: &str = "2026.12.25";
const PROOF_UPDATE: (&str, &[u8]) = (
    "pakchunk9998-CNTOKRUpdate_1_P.pak",
    include_bytes!("../assets/20261225/pakchunk9998-CNTOKRUpdate_1_P.pak"),
);
pub const TRANSLATIONS: &[Translation] = &[Translation {
    date: january::DATE,
    notice: "비공식 한국어 번역입니다. 1월 1일 교정판은 무기 스킨·RUSH·상점 등 86개 키와 임무 수치를 수정합니다. 무기명과 스킨명을 함께 표시할 때도 번역합니다. 이름 표와 화면 문구 18곳은 설치 파일이 호환될 때 추가 교정합니다. 결과는 상세 로그에서 확인하세요.",
    files: UPDATED_FILES,
}, Translation {
    date: PROOF_DATE,
    notice: "비공식 한국어 번역입니다. 게임 버전이나 빌드 번호로 적용을 제한하지 않습니다. 고유명사·오역·조사·표시 오류를 교정했습니다. 12월 20일 기본 번역과 교정 파일을 함께 적용합니다.",
    files: UPDATED_FILES,
}, Translation {
    date: "2026.12.20",
    notice: "비공식 한국어 번역입니다. 시즌 스토리, 개머리판, 구성 키 및 동적 임무 표시를 보완했습니다.",
    files: UPDATED_FILES,
}, Translation {
    date: "2026.12.18",
    notice: "한국어 번역입니다. 퀘스트 제목·본문·목표와 빈 문구를 교정했습니다. 음성은 변경하지 않습니다.",
    files: DEC18_FILES,
}, Translation {
    date: "2026.12.12",
    notice: "2026.12.12에 corsair 유저가 수동 번역한것입니다. 공식 번역이 아닙니다 이론상 100% 번역입니다. 오류나 고장이있다면 알려주시기 바랍니다.",
    files: CUSTOM_FILES,
}];
pub fn custom(path: &Path, voice: &str, on: bool, date: &str) -> Result<Info> {
    configure(path, voice, on, date, None, false)
}

// Keep translation changes and the selected language under one lock and rollback scope.
pub fn selected(path: &Path, text: &str, voice: &str, custom_date: Option<&str>, fix: bool) -> Result<Info> {
    match custom_date {
        Some(date) => {
            ensure!(text == "ko-KR", "한국어 전용 번역입니다.");
            if !fix { return custom(path, voice, true, date); }
            configure(path, voice, true, date, None, true)
        }
        None if !fix => apply(path, text, voice),
        None => configure(path, voice, false, PROOF_DATE, Some(text), true),
    }
}
fn configure(path: &Path, voice: &str, on: bool, date: &str, standard: Option<&str>, fix: bool) -> Result<Info> {
    let pack = TRANSLATIONS
        .iter()
        .find(|x| x.date == date)
        .context("번역 버전을 선택하세요.")?;
    trace("게임 종료 여부 확인");
    stopped()?;
    trace("게임 경로 확인");
    let root = normalize(path)?;
    trace("작업 잠금 확보 시도");
    let _guard = lock(&root)?;
    trace("실행 파일 및 PAK 검사");
    validate(&root)?;
    let media = if fix && crate::voice::supported(voice) {
        trace("설치본 음성 목록 탐색 및 중국어 녹음 대조");
        let paths = pak_files(&root)?;
        for source in &paths { no_reparse(&root, source)?; }
        crate::voice::load(&paths, voice)?
    } else { crate::voice::Plan::default() };
    // Build metadata is informational. Only check the target layout and ownership of files we manage.
    let mut changes = Vec::new();
    // A higher-priority translation overlay reuses the December 20 UI entry points.
    // Remove it on downgrade and uninstall, subject to the same ownership checks.
    let latest = if on && date == january::DATE {
        let source = overlay(&root).with_file_name("pakchunk0-Windows.pak");
        if source.try_exists()? { no_reparse(&root, &source)?; }
        let paths = pak_files(&root)?;
        for file in &paths { no_reparse(&root, file)?; }
        Some(january::package(PROOF_UPDATE.1, &source, &paths)?)
    } else { None };
    let correction = latest.as_deref().or_else(|| (on && date == PROOF_DATE).then_some(PROOF_UPDATE.1));
    let targets = pack.files.into_iter().map(|(n, b)| (n, on.then_some(b)))
        .chain(std::iter::once((PROOF_UPDATE.0, correction)));
    for (name, target) in targets {
        trace(&format!("번역 대상 확인: {name}"));
        let path = overlay(&root).with_file_name(name);
        no_reparse(&root, &path)?;
        let prior = if path.try_exists()? {
            let bytes = fs::read(&path)?;
            let known = if name == PROOF_UPDATE.0 {
                bytes.as_slice() == PROOF_UPDATE.1 || matches!(pak::sha256(&bytes).as_str(),
                    PROOF_PREVIEW_SHA256 | january::LEGACY_BASIC | january::LEGACY_FULL |
                    january::BASIC | january::HUD | january::NAMES | january::FULL)
            } else {
                previous_dec18(name, &bytes) || TRANSLATIONS.iter().any(|x|
                    x.files.iter().any(|(n, b)| *n == name && *b == bytes.as_slice()))
            };
            ensure!(known, "수정된 파일입니다: {name}");
            Some(bytes)
        } else { None };
        if prior.as_deref() != target {
            changes.push((path, target, prior));
        }
    }
    let mut done = 0;
    let result = (|| -> Result<Info> {
        for (file, data, prior) in &changes {
            trace(&format!("번역 {} 및 검증: {:?}", if data.is_some() { "쓰기" } else { "제거" }, file.file_name()));
            stopped()?;
            if let Some(old) = prior { ensure!(fs::read(file)? == *old, "파일 변경 감지"); }
            else { ensure!(!file.try_exists()?, "파일 변경 감지"); }
            if let Some(data) = data {
                atomic_write(&root, file, data)?;
            } else {
                fs::remove_file(file)?;
            }
            done += 1;
            if let Some(data) = data {
                ensure!(fs::read(file)? == *data, "커스텀 번역 검증 실패");
            } else {
                ensure!(!file.try_exists()?, "커스텀 번역 제거 검증 실패");
            }
        }
        if on {
            // An update to an active Korean profile should not touch its state or voice overlay.
            let state = read_state(&root)?;
            if let Some(active) = state.filter(|s| !s.restored && !s.pending && s.text == "ko-KR" && s.voice == voice) {
                let dest = overlay(&root);
                no_reparse(&root, &dest)?;
                if dest.try_exists()? {
                    let bytes = fs::read(&dest)?;
                    if active.mute_chinese == media.enabled && active.voice_mutes == media.count && pak::sha256(&bytes) == active.installed_sha256 && bytes == pak::with_media("ko-KR", voice, &media.files)? {
                        trace("기존 활성 PAK 일치: 재사용");
                        return inspect(&root);
                    }
                }
            }
            apply_locked(root.clone(), "ko-KR", voice, &media)
        } else if let Some(text) = standard {
            apply_locked(root.clone(), text, voice, &media)
        } else {
            inspect(&root)
        }
    })();
    if result.is_err() {
        trace("번역 변경분 되돌리기 시작");
        for (file, data, prior) in changes[..done].iter().rev() {
            if let Some(data) = data {
                ensure!(fs::read(file)? == *data, "파일 변경 감지");
            } else { ensure!(!file.try_exists()?, "파일 변경 감지"); }
            if let Some(old) = prior { atomic_write(&root, file, old)?; }
            else { fs::remove_file(file)?; }
        }
    }
    result
}
pub fn update_korean(path: &Path) -> Result<Info> {
    let current = inspect(path)?;
    ensure!(current.current_text.as_deref()==Some("ko-KR") && current.overlay_present,
        "현재 한국어 설정을 확인할 수 없습니다. GUI에서 음성을 선택하고 커스텀 번역을 적용하세요.");
    let voice = current.current_voice.as_deref().context("음성 설정을 확인할 수 없습니다.")?;
    selected(path,"ko-KR",voice,Some(january::DATE),current.mute_chinese)
}
fn apply_locked(root: PathBuf, text: &str, voice: &str, media: &crate::voice::Plan) -> Result<Info> {
    for (name, data) in &media.files { trace(&format!("음성 검증 완료: {name} ({} bytes)", data.len())); }
    trace("언어 PAK 구성");
    let bytes = pak::with_media(text, voice, &media.files)?;
    let dest = overlay(&root);
    no_reparse(&root, &dest)?;
    let current = if dest.exists() {
        Some(fs::read(&dest)?)
    } else {
        None
    };
    let old_state = read_state(&root)?;
    if let Some(b) = &current {
        let h = pak::sha256(b);
        let owned = old_state.as_ref().is_some_and(|s| {
            !s.restored && (s.installed_sha256 == h || s.previous_sha256.as_ref() == Some(&h))
        });
        ensure!(
            owned || pak::known_overlay(b)?,
            "알 수 없는 추가 PAK가 있습니다. 기존 파일을 자동으로 덮어쓰지 않습니다."
        );
    }
    let mut state = if let Some(s) = old_state.as_ref().filter(|s| !s.restored) {
        s.clone()
    } else {
        let id = stamp();
        let backup = directory(&root).join("backups").join(&id);
        ensure_dir(&root, &backup)?;
        if let Some(b) = &current {
            atomic_write(&root, &backup.join("previous_overlay.pak"), b)?;
        }
        for rel in SETTINGS {
            let src = root.join("S1Game/Saved").join(rel);
            if src.is_file() {
                let dst = backup.join("settings").join(rel);
                ensure_dir(&root, dst.parent().unwrap())?;
                atomic_write(&root, &dst, &fs::read(src)?)?;
            }
        }
        State {
            schema: 1,
            backup_id: id,
            baseline_sha256: current.as_ref().map(|b| pak::sha256(b)),
            installed_sha256: String::new(),
            previous_sha256: None,
            text: text.into(),
            voice: voice.into(),
            voice_mutes: 0,
            mute_chinese: false,
            pending: false,
            restored: false,
        }
    };
    // Persist a recovery journal before replacing the overlay. Either known hash is recoverable after a crash.
    state.previous_sha256 = current.as_ref().map(|b| pak::sha256(b));
    state.installed_sha256 = pak::sha256(&bytes);
    state.text = text.into();
    state.voice = voice.into();
    state.voice_mutes = media.count;
    state.mute_chinese = media.enabled;
    trace(&format!("추가 PAK {} bytes SHA256={}", bytes.len(), state.installed_sha256));
    state.pending = true;
    state.restored = false;
    stopped()?;
    trace("복구 기록 저장");
    save_state(&root, &state)?;
    trace("추가 PAK 교체 시도");
    if let Err(e) = atomic_write(&root, &dest, &bytes) {
        if let Some(old) = &old_state {
            let _ = save_state(&root, old);
        }
        return Err(e);
    }
    state.pending = false;
    state.previous_sha256 = None;
    trace("복구 기록 저장");
    save_state(&root, &state)?;
    trace("적용 파일 다시 읽기 및 비교");
    ensure!(fs::read(&dest)? == bytes, "적용 파일 재검증 실패");
    #[cfg(not(test))]
    remember(&root);
    let (version, repo_build_id, changelist) = installed_metadata(&root);
    let pak_count = pak_files(&root)?.len();
    Ok(Info {
        root,
        version,
        repo_build_id,
        changelist,
        pak_count,
        current_text: Some(text.into()),
        current_voice: Some(voice.into()),
        voice_mutes: state.voice_mutes,
        mute_chinese: state.mute_chinese,
        overlay_present: true,
        tool_managed: true,
    })
}
pub fn restore(path: &Path) -> Result<()> {
    trace("게임 종료 여부 확인");
    stopped()?;
    trace("게임 경로 확인");
    let root = normalize(path)?;
    trace("작업 잠금 확보 시도");
    let _guard = lock(&root)?;
    trace("복구 기록 확인");
    let mut state = read_state(&root)?.context("이 프로그램으로 적용한 기록이 없습니다.")?;
    ensure!(!state.restored, "이미 복구된 상태입니다.");
    let dest = overlay(&root);
    no_reparse(&root, &dest)?;
    if dest.exists() {
        let h = pak::sha256(&fs::read(&dest)?);
        ensure!(
            h == state.installed_sha256 || state.previous_sha256.as_ref() == Some(&h),
            "적용 후 추가 PAK가 변경되었습니다. 자동 삭제하지 않습니다."
        );
    }
    stopped()?;
    if let Some(expected) = &state.baseline_sha256 {
        let source = directory(&root)
            .join("backups")
            .join(&state.backup_id)
            .join("previous_overlay.pak");
        no_reparse(&root, &source)?;
        let b = fs::read(source).context("적용 전 백업 파일을 찾을 수 없습니다.")?;
        ensure!(&pak::sha256(&b) == expected, "백업 무결성 오류");
        trace("백업 검증 완료 · 추가 PAK 복원");
        atomic_write(&root, &dest, &b)?;
    } else if dest.exists() {
        trace("도구가 만든 추가 PAK 제거");
        fs::remove_file(&dest).context("추가 PAK를 제거할 수 없습니다.")?;
    }
    state.restored = true;
    state.pending = false;
    trace("복구 기록 저장");
    save_state(&root, &state)?;
    Ok(())
}
fn prefs() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("FateLanguageTool/last_path.json"))
}
pub fn remembered() -> Option<PathBuf> {
    let b = fs::read(prefs()?).ok()?;
    serde_json::from_slice::<PathBuf>(&b).ok()
}
#[cfg(not(test))]
fn remember(root: &Path) {
    if let Some(p) = prefs() {
        let _ = fs::create_dir_all(p.parent().unwrap());
        if let Ok(b) = serde_json::to_vec(root) {
            let _ = fs::write(p, b);
        }
    }
}

thread_local! {
    static TRACE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}
pub fn start_trace() { TRACE.set(Some(String::new())); }
pub fn take_trace() -> String { TRACE.take().unwrap_or_default() }
pub(crate) fn trace(message: &str) {
    TRACE.with_borrow_mut(|slot| {
        if let Some(log) = slot {
            log.push_str("  · ");
            log.push_str(message);
            log.push('\n');
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PathBuf {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-scratch")
            .join(stamp());
        fs::create_dir_all(&p).unwrap();
        fs::canonicalize(p).unwrap()
    }
    fn game_fixture() -> PathBuf {
        let root = fixture();
        fs::create_dir_all(root.join("S1Game/Binaries/Win64")).unwrap();
        fs::create_dir_all(root.join("S1Game/Content/Paks")).unwrap();
        fs::write(
            root.join("S1Game/Binaries/Win64/S1Game-Win64-Shipping.exe"),
            b"changed executable",
        )
        .unwrap();
        fs::write(
            root.join("S1Game/Content/Paks/new-version.pak"),
            b"changed original archive",
        )
        .unwrap();
        root
    }
    #[test]
    fn proof_update_preserves_unknown_files_without_build_metadata() {
        let root = game_fixture();
        let update = overlay(&root).with_file_name(PROOF_UPDATE.0);
        fs::write(&update, b"foreign").unwrap();
        assert!(custom(&root, "ko", true, "2026.12.20").is_err());
        assert!(custom(&root, "ko", false, PROOF_DATE).is_err());
        assert_eq!(fs::read(&update).unwrap(), b"foreign");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn update_ko_preserves_voice_and_rejects_profile_drift() {
        let root = game_fixture();
        assert!(update_korean(&root).is_err());
        custom(&root, "ja", true, "2026.12.20").unwrap();
        let state = fs::read(directory(&root).join("state.json")).unwrap();
        let before = fs::read(overlay(&root)).unwrap();
        let info = update_korean(&root).unwrap();
        assert_eq!(info.current_voice.as_deref(), Some("ja"));
        assert_eq!(fs::read(overlay(&root)).unwrap(),before);
        assert_eq!(fs::read(directory(&root).join("state.json")).unwrap(),state);
        let extra = overlay(&root).with_file_name(PROOF_UPDATE.0);
        assert_eq!(pak::sha256(&fs::read(&extra).unwrap()),january::BASIC);
        custom(&root,"ja",true,PROOF_DATE).unwrap();
        assert_eq!(fs::read(&extra).unwrap(),PROOF_UPDATE.1);
        custom(&root,"ja",true,"2026.12.20").unwrap();
        assert!(!extra.exists());
        fs::write(overlay(&root), b"unknown overlay").unwrap();
        assert!(update_korean(&root).is_err());
        assert!(!extra.exists());
        assert_eq!(fs::read(overlay(&root)).unwrap(),b"unknown overlay");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn proof_revision_is_not_the_preview() {
        assert_ne!(pak::sha256(PROOF_UPDATE.1).to_lowercase(), PROOF_PREVIEW_SHA256);
        assert_eq!(TRANSLATIONS[0].date, january::DATE);
        assert_eq!(TRANSLATIONS[1].date, PROOF_DATE);
        assert_eq!(TRANSLATIONS[2].date,"2026.12.20");
    }
    #[test]
    fn proof_update_switches_and_rolls_back() {
        let root = game_fixture();
        let update = overlay(&root).with_file_name(PROOF_UPDATE.0);
        for pack in TRANSLATIONS.iter().skip(2) {
            custom(&root, "ja", true, pack.date).unwrap();
            assert!(!update.exists());
            let info=custom(&root, "ja", true, PROOF_DATE).unwrap();
            assert_eq!(info.current_voice.as_deref(),Some("ja"));
            assert_eq!(fs::read(&update).unwrap(),PROOF_UPDATE.1);
        }
        custom(&root,"ja",false,PROOF_DATE).unwrap();
        assert!(!update.exists());
        assert!(overlay(&root).exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn latest_translation_accepts_changed_and_unavailable_metadata() {
        let root = game_fixture();
        let ver = root.join("S1Game/LocalVersion.txt");
        let meta = root.join("rail_files/rail_game_build_info.dat");
        fs::create_dir_all(meta.parent().unwrap()).unwrap();
        let update = overlay(&root).with_file_name(PROOF_UPDATE.0);
        let original = fs::read(root.join("S1Game/Content/Paks/new-version.pak")).unwrap();
        for (version, build) in [
            ("", ""),
            ("99.8.7", r#"{"repo_build_id":"unlisted-build"}"#),
            ("99.8.7", r#"{"repo_build_id":900001}"#),
            ("1.0.0", r#"{"repo_build_id":900001}"#),
            ("1.0.0", "{bad-metadata"),
        ] {
            fs::write(&ver, version).unwrap();
            fs::write(&meta, build).unwrap();
            let info = custom(&root, "ja", true, TRANSLATIONS[0].date).unwrap();
            assert_eq!(info.current_text.as_deref(), Some("ko-KR"));
            assert_eq!(info.current_voice.as_deref(), Some("ja"));
            assert_eq!(pak::sha256(&fs::read(&update).unwrap()), january::BASIC);
            assert_eq!(fs::read_to_string(&ver).unwrap(), version);
            assert_eq!(fs::read_to_string(&meta).unwrap(), build);
            custom(&root, "ja", false, PROOF_DATE).unwrap();
            assert!(!update.exists());
        }
        assert_eq!(fs::read(root.join("S1Game/Content/Paks/new-version.pak")).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn standard_selection_removes_custom_and_applies_voice() {
        let root = game_fixture();
        for (text, voice) in [("ko-KR", "ja"), ("en-US", "ko")] {
            custom(&root, "ko", true, PROOF_DATE).unwrap();
            let info = apply(&root, text, voice).unwrap();
            assert_eq!(info.current_text.as_deref(), Some(text));
            assert_eq!(info.current_voice.as_deref(), Some(voice));
            for (name, _) in TRANSLATIONS[0].files.into_iter().chain([PROOF_UPDATE]) {
                assert!(!overlay(&root).with_file_name(name).exists());
            }
        }
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_standard_selection_preserves_custom() {
        let root = game_fixture();
        custom(&root, "ja", true, PROOF_DATE).unwrap();
        assert!(apply(&root, "invalid", "ja").is_err());
        for (name, data) in TRANSLATIONS[0].files.into_iter().chain([PROOF_UPDATE]) {
            assert_eq!(fs::read(overlay(&root).with_file_name(name)).unwrap(), data);
        }
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn voice_selection_roundtrip_and_stale_source() {
        let root = game_fixture();
        start_trace();
        let media = crate::voice::Plan { files: vec![("S1Game/Content/WwiseAudio/Japanese/1.bnk".into(), vec![1;32])], enabled: true, count: 3 };
        apply_locked(root.clone(), "ko-KR", "ja", &media).unwrap();
        assert_eq!(inspect(&root).unwrap().voice_mutes, 3);
        let prior = fs::read(overlay(&root)).unwrap();
        let log = take_trace();
        assert!(log.contains("Japanese/1.bnk") && log.contains(&pak::sha256(&prior)));
        assert!(take_trace().is_empty());
        start_trace();
        assert!(selected(&root,"ko-KR","ja",Some(PROOF_DATE),true).is_err());
        let failed = take_trace();
        assert!(failed.contains("음성 목록 탐색") && !failed.contains("SHA256="));
        assert_eq!(fs::read(overlay(&root)).unwrap(), prior);
        assert!(selected(&root,"en-US","ja",Some(PROOF_DATE),false).is_err());
        selected(&root,"ko-KR","ja",Some(PROOF_DATE),false).unwrap();
        assert_eq!(inspect(&root).unwrap().voice_mutes,0);
        assert_eq!(fs::read(overlay(&root)).unwrap(),pak::make_pak("ko-KR","ja").unwrap());
        apply_locked(root.clone(), "ko-KR", "ja", &media).unwrap();
        restore(&root).unwrap();
        assert!(!overlay(&root).exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn old_voice_priority_is_not_a_mute_opt_in() {
        let state: State = serde_json::from_str(r#"{"schema":1,"backup_id":"1-2","installed_sha256":"old","text":"ko-KR","voice":"ja","voice_fixes":79,"pending":false,"restored":false}"#).unwrap();
        assert!(!state.mute_chinese);
        assert_eq!(state.voice_mutes,0);
    }
    #[test]
    fn chinese_does_not_read_localized_banks() {
        let root = game_fixture();
        let info = selected(&root,"en-US","zh-Hans",None,true).unwrap();
        assert!(!info.mute_chinese);
        assert_eq!(fs::read(overlay(&root)).unwrap(),pak::make_pak("en-US","zh-Hans").unwrap());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn custom_cycle() {
        let root = game_fixture();
        custom(&root, "ja", true, TRANSLATIONS[3].date).unwrap();
        let info = custom(&root, "ja", true, TRANSLATIONS[0].date).unwrap();
        assert_eq!(info.current_text.as_deref(), Some("ko-KR"));
        custom(&root, "ko", true, TRANSLATIONS[0].date).unwrap();
        let base = fs::read(overlay(&root)).unwrap();
        assert_eq!(pak::sha256(&fs::read(overlay(&root).with_file_name(PROOF_UPDATE.0)).unwrap()),january::BASIC);
        for (n, b) in UPDATED_FILES {
            assert_eq!(fs::read(overlay(&root).with_file_name(n)).unwrap(), b);
        }
        custom(&root, "ko", false, TRANSLATIONS[0].date).unwrap();
        for (n, _) in CUSTOM_FILES {
            assert!(!overlay(&root).with_file_name(n).exists());
        }
        assert_eq!(fs::read(overlay(&root)).unwrap(), base);
        let f = overlay(&root).with_file_name(CUSTOM_FILES[1].0);
        fs::write(&f, b"other").unwrap();
        assert!(custom(&root, "ja", true, TRANSLATIONS[0].date).is_err());
        assert_eq!(fs::read(f).unwrap(), b"other");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn accepts_changed_build_without_original_hash_gate() {
        let root = game_fixture();
        fs::write(root.join("S1Game/LocalVersion.txt"), "99.8.7").unwrap();
        fs::create_dir_all(root.join("rail_files")).unwrap();
        fs::write(
            root.join("rail_files/rail_game_build_info.dat"),
            br#"{"repo_build_id":"999999"}"#,
        )
        .unwrap();
        let info = inspect(&root).unwrap();
        assert_eq!(info.version, "99.8.7");
        assert_eq!(info.repo_build_id, "999999");
        assert_eq!(info.pak_count, 1);
    }
    #[test]
    fn launcher_hotfix_version_is_display_only() {
        let root = game_fixture();
        let text = root.join("S1Game/LocalVersion.txt");
        let meta = root.join("rail_files/rail_game_build_info.dat");
        fs::create_dir_all(meta.parent().unwrap()).unwrap();
        fs::write(&text, "1.0.0").unwrap();
        fs::write(&meta, br#"{"version_name":"1.0.0.9","repo_build_id":900002}"#).unwrap();
        let info = custom(&root, "ja", true, PROOF_DATE).unwrap();
        assert_eq!(info.version, "1.0.0.9");
        assert_eq!(info.repo_build_id, "900002");
        fs::write(&meta, br#"{"version_name":"  "}"#).unwrap();
        let info = update_korean(&root).unwrap();
        assert_eq!(info.version, "1.0.0");
        assert_eq!(info.current_voice.as_deref(), Some("ja"));
        fs::remove_file(&meta).unwrap();
        fs::remove_file(&text).unwrap();
        custom(&root, "ko", false, PROOF_DATE).unwrap();
        assert!(!overlay(&root).with_file_name(PROOF_UPDATE.0).exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn metadata_is_optional_and_empty_files_rejected() {
        let root = game_fixture();
        assert_eq!(inspect(&root).unwrap().version, "알 수 없음");
        fs::write(root.join("S1Game/Content/Paks/new-version.pak"), b"").unwrap();
        assert!(validate(&root).is_err());
    }
    #[test]
    fn changed_build_apply_update_restore() {
        let root = game_fixture();
        fs::write(root.join("S1Game/LocalVersion.txt"), "99.8.7").unwrap();
        let original = root.join("S1Game/Content/Paks/new-version.pak");
        let before = fs::read(&original).unwrap();
        let info = apply(&root, "ko-KR", "ja").unwrap();
        assert_eq!(info.version, "99.8.7");
        assert!(info.tool_managed);
        assert_eq!(
            fs::read(overlay(&root)).unwrap(),
            pak::make_pak("ko-KR", "ja").unwrap()
        );
        apply(&root, "en-US", "ko").unwrap();
        assert_eq!(inspect(&root).unwrap().current_voice.as_deref(), Some("ko"));
        restore(&root).unwrap();
        assert!(!overlay(&root).exists());
        assert_eq!(fs::read(original).unwrap(), before);
    }
    #[test]
    fn atomic_replace_verified() {
        let root = fixture();
        let f = root.join("owned.bin");
        atomic_write(&root, &f, b"before").unwrap();
        atomic_write(&root, &f, b"after").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"after");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }
    #[test]
    fn refuses_outside_path() {
        let root = fixture();
        assert!(no_reparse(&root, &root.join("../escape.bin")).is_err());
        assert!(no_reparse(&root, Path::new(r"C:\escape.bin")).is_err());
    }
    #[test]
    fn rejects_untrusted_backup_path() {
        let root = fixture();
        let dir = directory(&root);
        fs::create_dir_all(&dir).unwrap();
        let s = State {
            schema: 1,
            backup_id: "../../outside".into(),
            baseline_sha256: None,
            installed_sha256: "x".into(),
            previous_sha256: None,
            text: "ko-KR".into(),
            voice: "ja".into(),
            voice_mutes: 0,
            mute_chinese: false,
            pending: true,
            restored: false,
        };
        fs::write(dir.join("state.json"), serde_json::to_vec(&s).unwrap()).unwrap();
        assert!(read_state(&root).is_err());
    }
    #[test]
    fn saves_recovery_journal() {
        let root = fixture();
        ensure_dir(&root, &directory(&root)).unwrap();
        let s = State {
            schema: 1,
            backup_id: "123-456".into(),
            baseline_sha256: Some("old".into()),
            installed_sha256: "new".into(),
            previous_sha256: Some("old".into()),
            text: "ko-KR".into(),
            voice: "ja".into(),
            voice_mutes: 0,
            mute_chinese: false,
            pending: true,
            restored: false,
        };
        save_state(&root, &s).unwrap();
        let got = read_state(&root).unwrap().unwrap();
        assert!(got.pending);
        assert_eq!(got.previous_sha256.as_deref(), Some("old"));
    }
}
