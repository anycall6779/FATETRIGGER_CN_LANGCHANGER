use serde::Deserialize;
use std::sync::OnceLock;

pub const RESOURCE: &str =
    "S1Game/Content/Script/Client/Modules/Localization/LocalizationModel.lua";
pub const OVERLAY: &str = "pakchunk9999-CNTOKR_P.pak";
pub const TEMPLATE: &[u8] = include_bytes!("../assets/template.luac");
pub const MARKER: &[u8] = b"\x04\x86ko-KR\x04\x83ja";
pub const TEXTS: [(&str, &str); 14] = [
    ("ko-KR", "한국어"),
    ("en-US", "영어"),
    ("ja-JP", "일본어"),
    ("zh-Hans", "중국어 · 간체"),
    ("zh-Hant", "중국어 · 번체"),
    ("de-DE", "독일어"),
    ("fr-FR", "프랑스어"),
    ("it-IT", "이탈리아어"),
    ("es-ES", "스페인어 · 스페인"),
    ("es-MX", "스페인어 · 중남미"),
    ("pt-BR", "포르투갈어 · 브라질"),
    ("ru-RU", "러시아어"),
    ("th-TH", "태국어"),
    ("pl-PL", "폴란드어"),
];
pub const VOICES: [(&str, &str); 4] = [
    ("ja", "일본어"),
    ("ko", "한국어"),
    ("en", "영어"),
    ("zh-Hans", "중국어"),
];

#[derive(Debug, Deserialize)]
pub struct BuildSpec {
    pub template_sha256: String,
    pub aes_key: String,
}
pub fn spec() -> &'static BuildSpec {
    static SPEC: OnceLock<BuildSpec> = OnceLock::new();
    SPEC.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/build_spec.json"))
            .expect("embedded build specification")
    })
}
pub fn legacy_hashes() -> &'static Vec<String> {
    static HASHES: OnceLock<Vec<String>> = OnceLock::new();
    HASHES.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/legacy_hashes.json"))
            .expect("embedded legacy hashes")
    })
}
