//! Build opt-in silence from the installed localized banks. Never reroute a play action.
#[path = "voice_index.rs"]
mod index;
use crate::core::trace;
use anyhow::{Context, Result, ensure};
use index::{Index, num, take, word};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

const VORBIS: u32 = 0x00040001;
const SILENCE: u32 = 0x00650002;
const ROOT: &str = "S1Game/Content/WwiseAudio/";
const LABELS: &[u8] = include_bytes!("../assets/voice_language.bin");

fn language(code: &str) -> Option<&'static str> {
    match code {
        "ja" => Some("Japanese"),
        "ko" => Some("Korean"),
        "en" => Some("English(US)"),
        _ => None,
    }
}
pub fn supported(code: &str) -> bool {
    language(code).is_some()
}

#[derive(Default)]
pub struct Plan {
    pub files: Vec<(String, Vec<u8>)>,
    pub count: usize,
    pub enabled: bool,
}

// Acoustic analysis cache: (RIFF length, samples, rate, language flag).
// No bank offsets, event IDs, filenames, audio or archive digests.
fn chinese(wem: &[u8]) -> Option<bool> {
    if wem.get(..4)? != b"RIFF"
        || wem.get(8..16)? != b"WAVEfmt "
        || word(wem.get(4..)?).ok()? as usize + 8 != wem.len()
        || word(wem.get(16..)?).ok()? != 66
        || wem.get(20..22)? != [255, 255]
    {
        return None;
    }
    let key = (
        wem.len() as u32,
        word(wem.get(44..)?).ok()?,
        word(wem.get(24..)?).ok()?,
    );
    let mut lo = 0;
    let mut hi = LABELS.len() / 13;
    while lo < hi {
        let mid = (hi + lo) / 2;
        let r = &LABELS[mid * 13..];
        let row = (word(r).ok()?, word(&r[4..]).ok()?, word(&r[8..]).ok()?);
        match row.cmp(&key) {
            std::cmp::Ordering::Equal => return Some(r[12] == 1),
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    None
}
struct Bank<'a> {
    prefix: &'a [u8],
    tail: &'a [u8],
    objects: Vec<(u8, u32, &'a [u8])>,
    sounds: BTreeMap<u32, u32>,
    actions: BTreeMap<u32, u32>,
    events: Vec<(u32, u32)>,
}
impl<'a> Bank<'a> {
    fn parse(raw: &'a [u8]) -> Result<Self> {
        ensure!(raw.starts_with(b"BKHD"), "BNK 헤더 오류");
        let mut b = raw;
        loop {
            let start = raw.len() - b.len();
            let tag = take(&mut b, 4)?;
            let len = num(&mut b)?;
            let mut section = take(&mut b, len as usize)?;
            if tag != b"HIRC" {
                continue;
            }
            let mut bank = Self {
                prefix: &raw[..start + 4],
                tail: b,
                objects: Vec::new(),
                sounds: BTreeMap::new(),
                actions: BTreeMap::new(),
                events: Vec::new(),
            };
            for _ in 0..num(&mut section)? {
                let t = take(&mut section, 1)?[0];
                let size = num(&mut section)?;
                let mut v = take(&mut section, size as usize)?;
                let id = num(&mut v)?;
                match t {
                    2 => match word(v)? {
                        VORBIS => {
                            ensure!(v.len() >= 14 && v[4] == 1, "음성 소스 형식 오류");
                            ensure!(
                                bank.sounds.insert(id, word(&v[5..])?).is_none(),
                                "중복 음성 노드"
                            );
                        }
                        SILENCE => {
                            ensure!(v.len() >= 18, "무음 소스 길이 오류");
                        }
                        other => anyhow::bail!("지원하지 않는 음성 소스 {other:#x}"),
                    },
                    3 if v.starts_with(&[3, 4]) => {
                        bank.actions.insert(id, word(&v[2..])?);
                    }
                    4 if v.len() == 5 && v[0] == 1 => bank.events.push((id, word(&v[1..])?)),
                    _ => {} // Opaque non-source objects are copied verbatim.
                }
                bank.objects.push((t, id, v));
            }
            ensure!(section.is_empty(), "BNK 오브젝트 범위 오류");
            return Ok(bank);
        }
    }
    fn render(&self, mut targets: BTreeSet<u32>) -> Result<Vec<u8>> {
        let mut out = self.prefix.to_vec();
        let pos = out.len();
        out.extend([0; 4]);
        out.extend(u32::try_from(self.objects.len())?.to_le_bytes());
        for &(t, id, v) in &self.objects {
            let mute = t == 2 && targets.remove(&id);
            out.push(t);
            out.extend(u32::try_from(v.len() + if mute { 8 } else { 4 })?.to_le_bytes());
            out.extend(id.to_le_bytes());
            if mute {
                ensure!(self.sounds.contains_key(&id), "무음 대상 오류");
                // Use the resident silence source layout, retaining source ID and node parameters.
                out.extend(SILENCE.to_le_bytes());
                out.push(0);
                out.extend(&v[5..9]);
                out.extend([0; 9]);
                out.extend(&v[14..]);
            } else {
                out.extend(v);
            }
        }
        ensure!(targets.is_empty(), "음성 노드 누락");
        let len = u32::try_from(out.len() - pos - 4)?;
        out[pos..pos + 4].copy_from_slice(&len.to_le_bytes());
        out.extend(self.tail);
        Ok(out)
    }
}
fn variant(name: &str) -> bool {
    name.strip_prefix("AKB_VO_Hero")
        .is_some_and(|n| n.contains('_'))
}
// Use the same layer order for voice and item data, but collect only the requested records.
pub(crate) fn installed_index(paths: &[PathBuf], lang: Option<&str>) -> Result<Index> {
    let mut index = Index::default();
    let mut sources = paths
        .iter()
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy();
            (n.starts_with("pakchunk") && n.ends_with("-Windows.pak")) || n.starts_with("patch_")
        })
        .collect::<Vec<_>>();
    sources.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy();
        (
            n.starts_with("patch_"),
            n.split('_')
                .nth(1)
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0),
        )
    });
    for p in sources {
        index
            .add(p, lang)
            .with_context(|| format!("리소스 색인: {}", p.display()))?;
    }
    Ok(index)
}

pub fn load(paths: &[PathBuf], code: &str) -> Result<Plan> {
    let lang = language(code).context("중국어 음성은 무음 처리하지 않습니다.")?;
    let mut index = installed_index(paths, Some(lang))?;
    let prefix = format!("{ROOT}{lang}/");
    let banks = index
        .banks
        .iter()
        .filter_map(|(name, &r)| Some((name.strip_prefix(&prefix)?.to_owned(), r)))
        .collect::<Vec<_>>();
    ensure!(
        !banks.is_empty(),
        "설치본에서 {lang} 음성 목록을 찾을 수 없습니다."
    );
    let mut plan = Plan {
        enabled: true,
        ..Default::default()
    };
    let mut unknown = 0;
    let mut shared = 0;
    let mut compared = 0;
    let mut missing = 0;
    for (name, row) in banks {
        if variant(&name) {
            continue;
        }
        let Some(&cn) = index.banks.get(&format!("{ROOT}Chinese/{name}")) else {
            trace(&format!("{name}: 중국어 대응 파일 없음"));
            continue;
        };
        let raw = index.read(row).with_context(|| name.clone())?;
        let other = index.read(cn).with_context(|| format!("Chinese/{name}"))?;
        let bank = Bank::parse(&raw).with_context(|| name.clone())?;
        let reference = Bank::parse(&other).with_context(|| format!("Chinese/{name}"))?;
        let mut mute = BTreeSet::new();
        for (&id, &mid) in &bank.sounds {
            let Some(&cn_mid) = reference.sounds.get(&id) else {
                continue;
            };
            let (Some(&a), Some(&b)) = (
                index.media.get(&(false, mid)),
                index.media.get(&(true, cn_mid)),
            ) else {
                missing += 1;
                continue;
            };
            compared += 1;
            if a.size != b.size {
                continue;
            }
            let clip = index.read(a)?;
            if clip != index.read(b)? {
                continue;
            }
            shared += 1;
            match chinese(&clip) {
                Some(true) => {
                    mute.insert(id);
                }
                Some(false) => {}
                None => {
                    unknown += 1;
                    trace(&format!(
                        "{name} / 언어 미확인 유지: sound={id} media={mid}"
                    ));
                }
            }
        }
        if mute.is_empty() {
            continue;
        }
        let mut tags = BTreeMap::new();
        for (event, action) in &bank.events {
            if let Some(&sound) = bank.actions.get(action)
                && let Some(label) = index.names.get(event)
            {
                tags.insert(sound, label.as_str());
            }
        }
        let details = mute
            .iter()
            .map(|id| {
                format!(
                    "{}:{}",
                    tags.get(id)
                        .copied()
                        .unwrap_or("-")
                        .trim_start_matches("AKE_Play_VO_"),
                    bank.sounds[id]
                )
            })
            .collect::<Vec<_>>();
        trace(&format!(
            "{name} 무음 {}건 (이벤트:미디어) {}",
            mute.len(),
            details.join(", ")
        ));
        plan.count += mute.len();
        let out = bank.render(mute)?;
        let check = Bank::parse(&out)?;
        ensure!(
            check.sounds.len() + details.len() == bank.sounds.len()
                && check.events == bank.events
                && check.actions == bank.actions,
            "음성 구성 검증 실패"
        );
        plan.files.push((format!("{prefix}{name}"), out));
    }
    ensure!(compared > 0, "대조 가능한 음성 파일이 없습니다.");
    trace(&format!(
        "녹음 대조 {compared}건 · 동일 {shared}건 · 무음 {}건 · 언어 미확인 {unknown}건 · 파일 누락 {missing}건",
        plan.count
    ));
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<u8> {
        let mut b = b"BKHD\0\0\0\0HIRC".to_vec();
        b.extend(54u32.to_le_bytes());
        b.extend(2u32.to_le_bytes());
        for id in [11u32, 22] {
            b.push(2);
            b.extend(20u32.to_le_bytes());
            b.extend(id.to_le_bytes());
            b.extend(VORBIS.to_le_bytes());
            b.push(1);
            b.extend((id + 7).to_le_bytes());
            b.extend([0; 5]);
            b.extend([4, 9]);
        }
        b.extend(b"TEST\0\0\0\0");
        b
    }
    #[test]
    fn only_requested_source_changes() {
        let b = sample();
        let bank = Bank::parse(&b).unwrap();
        assert_eq!(bank.render(BTreeSet::new()).unwrap(), b);
        let muted = bank.render([11].into()).unwrap();
        let after = Bank::parse(&muted).unwrap();
        assert_eq!(after.sounds, BTreeMap::from([(22, 29)]));
        assert_eq!(after.objects[1], bank.objects[1]);
        assert_eq!(after.tail, bank.tail);
        let v = after.objects[0].2;
        assert_eq!(word(v).unwrap(), SILENCE);
        assert_eq!(word(&v[5..]).unwrap(), 18);
        assert_eq!(&v[18..], &[4, 9]);
        assert!(bank.render([99].into()).is_err());
    }
    #[test]
    fn malformed_and_unknown_are_not_muted() {
        let mut b = sample();
        assert!(Bank::parse(&b[..62]).is_err());
        b[29] = 8;
        assert!(Bank::parse(&b).is_err());
        assert_eq!(chinese(&b), None);
    }
    #[test]
    fn language_scope() {
        for code in ["ja", "ko", "en"] {
            assert!(supported(code));
        }
        for code in ["zh-Hans", "invalid"] {
            assert!(!supported(code));
            assert!(load(&[], code).is_err());
        }
        assert!(variant("AKB_VO_Hero90_45.bnk"));
        assert!(!variant("AKB_VO_Hero90.bnk"));
    }
    #[test]
    fn label_order_and_bounds() {
        assert_eq!(LABELS.len() % 13, 0);
        let keys = LABELS
            .chunks_exact(13)
            .map(|r| {
                assert!(r[12] <= 1);
                (
                    word(r).unwrap(),
                    word(&r[4..]).unwrap(),
                    word(&r[8..]).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        assert!(keys.windows(2).all(|x| x[0] < x[1]));
    }
}
