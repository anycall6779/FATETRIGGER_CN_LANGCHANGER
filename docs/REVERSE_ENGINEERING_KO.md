# 언어 리소스 해독과 활성화 과정

새 번역을 만든 것이 아니라 중국판에 남아 있는 다국어 리소스와 초기화 기능을 활용한 작업이다. 이 문서는 관측 사실, 구현, 검증 한계를 구분한다.

## 1. 분석 대상

최초 분석 대상은 중국 WeGame판 `2.1.1.2`, repo `243022`, CL `1333560`, Windows x64다. EXE에서 `Unreal Engine 5.5.4` 문자열을 확인했다. 문자열의 위치는 EXE 파일 시작 기준 `0xE1CAA20`이며 RVA나 실행 중 주소가 아니다. 이 문자열만으로 모든 엔진 구현을 표준 UE와 같다고 가정하지 않았다.

식별값은 [analysis_target.json](evidence/analysis_target.json)에 기록했다. 아래 위치와 구조는 이 빌드에 한정된다. 현재 프로그램은 이 버전/해시를 적용 허용 목록으로 사용하지 않는다.

## 2. PAK 암호화 인덱스 해독

`S1Game/Content/Paks`의 원본 PAK 12개에서 footer의 매직 `0x5A6F12E1`, 버전, 인덱스 위치·길이를 읽었다. 이 빌드의 원본은 PAK v14였다.

**AES 자체를 깨거나 키를 무차별 대입한 것은 아니다.** 공개된 Fate Trigger 분석 저장소의 후보 키를 실제 설치본에서 검증했다. 실행 파일의 상수 후보를 찾는 조사도 있었지만 최종 사용한 키의 기록된 출처는 다음 공개 저장소다.

https://github.com/Nagano-original-fireworks-store/Fate-Trigger_Script

검증 순서는 다음과 같다.

1. 인덱스 암호화 구간을 AES-256-ECB로 복호화했다.
2. 첫 문자열이 마운트 경로 `../../../`로 읽히는지 확인했다.
3. 복호화한 주 인덱스의 SHA-1을 footer의 값과 비교했다.
4. 디렉터리 인덱스도 별도로 복호화하고 해시를 검사했다.
5. 파일 수와 엔트리 경계를 확인해 우연히 그럴듯한 평문이 나온 경우를 배제했다.

현재 생성용 AES 키와 템플릿 검사값은 [assets/build_spec.json](../assets/build_spec.json)에 있다. 이는 게임 리소스용 키이며 계정 로그인 토큰이 아니다. 인덱스 해시 검사와 게임 버전 잠금은 서로 다른 기능이다.

## 3. 추출과 언어 목록

디렉터리 인덱스에서 Localization, 언어 설정 테이블, Lua, 음성 리소스 경로를 추렸다. 엔트리 위치와 압축 블록 정보를 읽고 암호화된 블록은 복호화한 다음 해당 압축 방식으로 해제했다. Oodle 압축 해제에는 당시 확보한 Oodle 2.9.16 라이브러리를 사용했다. 이 라이브러리는 배포 EXE나 공개 소스의 빌드 의존성이 아니다.

텍스트 14종과 중국어·영어·일본어·한국어 음성 리소스가 확인됐다. 리소스 존재, 선택 UI 노출, 번역 완성도, 실제 대사 재생은 별개다. 파일이 있다고 모든 번역과 음성이 완전하다고 판단하지 않았다.

## 4. Lua 분석으로 확인한 제한

언어 결정 모듈은 아래 경로였다. 확장자는 `.lua`지만 내용은 Lua 5.4 바이트코드였다.

```text
S1Game/Content/Script/Client/Modules/Localization/LocalizationModel.lua
```

unluac v1.3.0을 JDK 21로 빌드해 역컴파일 및 디스어셈블했다. 디스어셈블은 바이트코드를 명령어와 상수로 표현하는 작업이다.

- 보관 파일: `pakchunk0-Windows.pak`
- 엔트리 헤더 위치: PAK 파일 시작 기준 `563316736` 바이트
- 압축 해제된 원본 Lua: `21836` 바이트
- 원본 Lua SHA-256: `015bc4af9ebb161726155aa4a19ba0e4ef068739d46fa6d22c38fc8163917a54`

위 위치는 Lua 내부 오프셋이 아니다. 데이터 위치는 엔트리 헤더와 압축 블록 정보로 구분해야 한다.

| 함수 | 확인한 역할 |
|---|---|
| `InitLanguageData` | 지원 테이블에서 텍스트·음성 목록과 매핑 구성 |
| `ConvertCurrentLanguage2SupportLanguage` | 자동 선택 가능한 텍스트 언어 매칭 |
| `CheckCurLanInit` | 저장된 언어를 읽고 지원 목록에 맞춰 보정 |
| `SyncCurrentLanguage` | 엔진 텍스트 언어와 locale 반영 |
| `SyncCurrentAudioCulture` | 네이티브 음성 언어 반영 |

중국판의 텍스트 테이블에는 14종 코드가 남아 있었지만 자동 매칭은 간체 중국어 위주였다. 음성 지원 목록은 중국어 하나였다. 따라서 저장 음성을 `ja`로만 바꾸면 지원 목록 검사에서 중국어로 되돌아갈 수 있었다.

| 언어 | 텍스트 코드 | 음성 코드 | 음성 자산 언어 |
|---|---|---|---|
| 한국어 | `ko-KR` | `ko` | `ko-KR` |
| 일본어 | `ja-JP` | `ja` | `ja-JP` |
| 영어 | `en-US` | `en` | `en-US` |
| 중국어 간체 | `zh-Hans` | `zh-Hans` | `zh-Hans` |

## 5. 저장 파일 대신 초기화 모듈을 수정한 이유

`localstorage.json`이라는 이름과 달리 실제 저장 파일은 일반 JSON이 아니었다. 다른 설정 파일도 평문 INI가 아니었다. Lua의 논리적 키/값과 디스크 저장 형식은 별개였으며 저장 변환 알고리즘은 이 작업에서 완전히 복원하지 않았다.

알 수 없는 저장 파일을 평문으로 덮어쓰는 대신, 이해한 언어 초기화 모듈에서 텍스트·음성 값을 지정했다.

## 6. 패치 템플릿 제작

역컴파일한 소스를 통째로 재작성하지 않고 원본 디스어셈블 결과를 수정했다. 먼저 수정 없이 재어셈블해 원본과 바이트 단위로 일치하는지 검사했다.

1. `InitLanguageData`의 반환 직전에 4종 음성 목록, 선택 인덱스와 자산 언어 매핑을 보강했다. 기존 분기 순서를 보존했다.
2. `CheckCurLanInit`에서 텍스트와 음성의 초기 선택값을 지정했다. 한국어 텍스트 전용 단계 이후 독립 음성 선택을 추가했다.
3. 재어셈블 후 다시 역컴파일해 선택값과 매핑을 확인했다.

원본 → 한국어 텍스트/일본어 음성 템플릿의 15개 변경 구간은 [template_patch.json](evidence/template_patch.json)에 원본/대체 바이트와 함께 기록했다. `original_file_offset`은 압축 해제된 원본 Lua 기준, `patched_file_offset`은 수정 Lua 기준이다. 삽입 때문에 두 좌표가 달라진다. EXE나 PAK 원본에 이 오프셋을 직접 적용하면 안 된다.

최종 [template.luac](../assets/template.luac)은 22098바이트이고 SHA-256은 `16ebd2bba205582a48cdd0760de70b3edc6eb91a0352cf66ed46c48b50f9db6b`다.

Rust 도구는 템플릿에서 다음 직렬화 상수를 한 번만 찾는다.

```text
04 86 6B 6F 2D 4B 52 04 83 6A 61
       k  o  -  K  R        j  a
```

템플릿 파일 기준 위치는 `12361`이다. Lua 5.4의 짧은 문자열 상수 두 개다. 문자열의 태그·길이·내용을 형식에 맞게 생성하여 선택한 코드로 바꾸고 나머지 데이터를 이어 새 배열을 만든다. 이 단계에서는 명령어 수나 상수 개수를 바꾸지 않는다. 구현은 [src/pak.rs](../src/pak.rs)의 `payload`다.

## 7. 추가 PAK로 원본 대체

수정 Lua를 원본과 동일한 내부 경로에 담는다. Lua를 16바이트 경계로 패딩해 AES-256-ECB로 암호화하고, 파일 엔트리와 마운트 경로 `../../../`를 가진 인덱스를 작성한다. 인덱스도 암호화하며 SHA-1, 위치, 크기와 footer를 기록한다. 생성 결과는 다시 복호화해 본문과 경계를 검사한다.

원본은 v14지만 추가 패키지는 실제 시험에서 읽힌 단순한 v7 형식을 사용했다. 모든 UE 게임/업데이트가 이를 허용한다는 뜻은 아니다. 파일명은 `pakchunk9999-CNTOKR_P.pak`이며, 이 빌드에서 같은 내부 경로의 언어 모듈을 대체해 읽히는 동작을 이용했다.

원본 EXE/PAK는 수정하지 않는다. 복원은 최초 적용 이전 추가 파일을 되돌리거나, 이전 파일이 없으면 도구가 만든 파일만 제거한다. 구현은 [src/core.rs](../src/core.rs)에 있다.

## 8. 검증 범위

| 항목 | 관측과 한계 |
|---|---|
| 원본 PAK | 인덱스 복호화, 해시, 파일 수와 경계 확인 |
| 패치 | 재어셈블·역컴파일, Lua 초기화 로직 시험 |
| 56개 조합 | repak 0.2.3으로 독립 해제, Lua 5.4에서 112개 입력 사례 검사 |
| 한국어 UI | 로그인 전 한국어 UI가 나온다는 사용자 확인. 전체 화면 검증은 아님 |
| 일본어 설정 | 실제 getter에서 `Japanese`, Audio asset group에서 `ja-JP` 관측 |
| 대사 청취 | 미확인. 양수 PlayingID 관측이 없고 런처 초기화 오류 발생 |
| Rust 도구 | 단위/회귀 테스트 12개, 빌드 및 실제 설치 위치 적용/복원 검사 |
| 최종 외관 | 창 생성·컨트롤 영역 검사. 캡처 도구 장애로 육안 검증 미완료 |

초기 조사 보고서의 미완료 항목은 후속 단계에서 갱신됐다. 위 표는 최종 확인 범위다. 설정 문자열을 실제 소리 출력 증거로 취급하지 않는다. 계정·런처 인증이나 서버 접속 우회는 구현하지 않았다.

개인 로그 대신 비식별 검사 요약을 [evidence](evidence)에 포함했다. 가상 버전/바이트를 가진 테스트 폴더에서 적용이 허용되는 것도 검사했지만, 그 버전의 실제 게임 실행 호환성을 뜻하지 않는다.

## 9. 공개 소스로 재현하는 범위

[BUILD.md](../BUILD.md)대로 빌드한다. `tools/check_evidence.py`는 공개 템플릿과 변경 기록의 일관성을 표준 Python만으로 검사한다. 원본 게임 파일, Oodle DLL, Java 도구와 개인 로그는 포함하지 않았다.

```powershell
python tools/check_evidence.py
cargo +1.93.1 test --locked
cargo +1.93.1 build --release --locked
$exe = (Resolve-Path 'target/x86_64-pc-windows-msvc/release/FateLanguageTool.exe').Path
Start-Process -FilePath $exe -ArgumentList '--self-test validation/profiles --report validation/profiles.json' -Wait
Start-Process -FilePath $exe -ArgumentList '--ui-smoke validation/ui.json' -Wait
```

`--self-test`는 56개 추가 PAK를 생성한다. 같은 이름의 기존 출력 파일은 덮어쓰지 않는다. 원본 추출이나 인게임 검사 명령은 아니다.

처음부터 재분석하려면 해당 빌드 게임 파일을 확보한 후 인덱스 복호화 → 추출/압축 해제 → Lua 분석 → 테이블/초기화 비교 → 패치 재어셈블 → PAK 생성 → 실제 게임 관측 순서로 진행한다. 이 저장소는 검증된 템플릿부터 재현 가능하며 전체 게임 추출 도구 일체를 제공하지는 않는다.

## 10. 업데이트와 라이선스

1.1.0에서 원본 게임 해시/버전 잠금을 제거했다. 새 원본 Lua를 자동 분석해 패치를 재생성하는 것은 아니다. 키·리소스 경로·모듈·마운트 동작이 바뀌면 템플릿 재분석이 필요하다. 문서의 해시는 분석 식별값이며 런타임 원본 버전 차단 검사가 아니다. 생성 PAK/백업 무결성 검사는 유지한다.

자체 Rust 코드는 [LICENSE](../LICENSE), 의존성은 [THIRD_PARTY_NOTICES.txt](../THIRD_PARTY_NOTICES.txt)를 따른다. 게임 유래 바이트코드의 권리를 자체 코드 MIT 라이선스로 재허가하는 것은 아니다.

## 도구와 출처

- [CUE4Parse](https://github.com/FabianFG/CUE4Parse): PAK/locres/unversioned 구조 참고
- [unluac v1.3.0](https://github.com/Jeong-Min-Cho/unluac/tree/v1.3.0): 역컴파일·디스어셈블·어셈블
- [repak 0.2.3](https://github.com/trumank/repak): 독립 PAK 해제 검사
- [Lupa 2.6 / Lua 5.4](https://github.com/scoder/lupa): 엔진 호출을 시험 대체 함수로 바꾼 오프라인 검사
- 공개 키 출처는 2절 참조
