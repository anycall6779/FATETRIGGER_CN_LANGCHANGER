# FateLanguageSwitch 빌드

Windows x64, MSVC C++ 빌드 도구와 Windows SDK, Rust MSVC 툴체인이 필요합니다.
검증 환경: Rust 1.93.1, MSVC 14.44.35207. Cargo.lock에 전이 의존성을 고정했습니다.

```powershell
rustup toolchain install 1.93.1 --profile minimal
rustup target add x86_64-pc-windows-msvc --toolchain 1.93.1
cargo +1.93.1 test --locked
cargo +1.93.1 clippy --locked -- -D warnings
cargo +1.93.1 build --release --locked
.\target\x86_64-pc-windows-msvc\release\FateLanguageTool.exe
```

현재 개발 PC에서는 stable 툴체인이 정확히 1.93.1이므로 `cargo +stable`로 같은 검사를 수행했습니다.

소스 구성:
- src/main.rs: GUI 진입점 및 진단 CLI
- src/gui.rs: 네이티브 Win32 UI, 도움말, 창 제목, 아이콘, 제작자 문구
- src/detect.rs: 설치 위치 검색
- src/core.rs: 설치 구조 검사, 적용, 백업, 복원
- src/pak.rs: 언어 상수 변경 및 암호화 PAK 생성/검증
- src/build_config.rs, assets/build_spec.json: 내장 템플릿과 암호화 데이터
- assets/template.luac: 기존 분석에서 검증된 언어 초기화 패치 템플릿
- assets/legacy_hashes.json: 인식 가능한 이전 패치 검사값
- app.manifest, .cargo/config.toml: DPI/Windows 설정 및 정적 CRT 링크

assets는 빌드에 내장되므로 배포 EXE 옆에 복사할 필요가 없습니다. 자체 Rust 코드의 MIT 라이선스는 게임에서 유래한 데이터에 대한 권리를 부여하지 않습니다.

GUI 진단:
```powershell
Start-Process .\target\x86_64-pc-windows-msvc\release\FateLanguageTool.exe -ArgumentList '--ui-smoke ui_report.json' -Wait
```

1.1.0에서는 원본 게임의 버전/해시 일치 검사를 사용하지 않습니다. 원본 파일의 측정된 위치에 의존하는 읽기도 제거했습니다. 템플릿 및 PAK 생성 방식의 런타임 호환성은 업데이트마다 별도로 확인해야 합니다.


## v1.2.2 한국어 교정 레이어
- 2026.12.25 버전은 2026.12.20 번역을 재사용합니다. 한국어 교정 파일은 `assets/20261225/` 한 곳에서만 내장됩니다. 기본 파일 두 개를 이 폴더에 복사하지 마세요.
- Cargo.lock과 assets를 포함해 빌드하세요. 프로젝트에는 생성한 EXE, 추가 릴리스 ZIP, 검증 폴더나 target 디렉터리를 커밋하지 않습니다.
- 게임 빌드 번호와 관계없이 기존 한국어 설정이 있는 경우 `--update-ko "<GAME_ROOT>"`로 기존 음성을 유지하며 최신 번역을 적용할 수 있습니다. 설치 전에 게임을 종료하세요.
- 변경 전과 후에 `--inspect "<GAME_ROOT>"`로 적용 언어와 음성을 확인하세요. 이전 날짜로 바꿀 때 식별할 수 없는 교정 파일은 덮어쓰거나 제거하지 않습니다.

## Optional Chinese fallback mute
Use --apply GAME_ROOT TEXT VOICE --mute-chinese for ja, ko or en. The retired --voice-fix switch is not an alias. No old opt-in is inherited. Omit the switch to remove managed voice changes. No voice input hashes or game build constraints are used. Keep the overlay journal and translation verification separate.
src/voice_index.rs reads installed base and patch directories; src/voice.rs joins localized Sound objects by bank and ID and compares complete WEM bytes. Only identical pairs with Chinese labels use the silence generator. No action redirection, global volume change or embedded audio. The sorted voice_language.bin cache consists of 13-byte records: little-endian RIFF length, sample count and rate (u32), then a Chinese flag (u8) from local language analysis. Refresh labels for new recordings; metadata alone does not prove speech language. Leave unknowns unchanged. Run cargo test --locked and --ui-smoke; check both states, Chinese exclusion and migration. Do not distribute generated overlays.

v1.3.0: January reuses December resources via src/january.rs and assets/20270101. The HUD manifest contains source spans and translated constants only. Build the optional UI layer from local inputs at application time; verify both full and text-only receipts. Run cargo test --locked and --ui-smoke. Never distribute generated overlays.

## Windows resources
Build in a Windows SDK developer shell or set RC to the full path of rc.exe. Set FLS_ICON to a local .ico for a private build. Without it the application uses the default window icon. Do not commit game icons or publish private builds. Keep the Cargo target and settings directory named FateLanguageTool. The local display filename is FateLanguageSwitch.exe.

### Item labels (1.3.3)

The January UI module resolves item spans and weapon/skin pairs using the existing Korean labels.
The names.bin delta stores six item table edits followed by a matching Game.locres CRC update.
Each record has a little-endian u32 filename length, filename, two 32-byte SHA-256 digests
(input and output), a u32 delta length and an apply_delta stream. Only local compatible tables
are used. A changed or missing table drops the entire group independently of the HUD edits.
Test the four combinations in an isolated fixture and retain recognition of the prior two overlays
for upgrades and removal. The build does not require an installed game.
