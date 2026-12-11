# 빌드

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
- src/gui.rs: 네이티브 Win32 UI, 도움말, 로고 없는 제작자 문구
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
