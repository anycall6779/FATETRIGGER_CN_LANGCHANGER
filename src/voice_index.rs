//! Read the installed PAK directory, not a table of build-specific bank locations.
use crate::pak;
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub fn take<'a>(src: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (head, tail) = src.split_at_checked(n).context("리소스 범위 오류")?;
    *src = tail;
    Ok(head)
}
pub fn word(b: &[u8]) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(..4).context("필드 누락")?.try_into()?,
    ))
}
pub fn num(b: &mut &[u8]) -> Result<u32> {
    word(take(b, 4)?)
}
fn wide(b: &mut &[u8]) -> Result<u64> {
    Ok(u64::from_le_bytes(take(b, 8)?.try_into()?))
}
fn string(b: &mut &[u8]) -> Result<String> {
    let n = num(b)? as i32;
    ensure!(n.unsigned_abs() <= 65536, "경로 길이 오류");
    if n < 0 {
        let raw = take(b, 2 * n.unsigned_abs() as usize)?;
        let chars = raw
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .take_while(|&c| c != 0)
            .collect::<Vec<_>>();
        Ok(String::from_utf16(&chars)?)
    } else {
        Ok(std::str::from_utf8(take(b, n as usize)?)?
            .trim_end_matches('\0')
            .to_string())
    }
}
fn region(f: &mut File, off: u64, n: u64) -> Result<Vec<u8>> {
    ensure!(n > 0 && n <= 128 * 1024 * 1024, "PAK 구간 크기 오류");
    f.seek(SeekFrom::Start(off))?;
    let mut raw = vec![0; n as usize];
    f.read_exact(&mut raw)?;
    pak::crypt(&raw, true)
}
#[derive(Clone, Copy)]
pub struct Entry {
    file: usize,
    offset: u64,
    pub size: u64,
}
fn entry(data: &[u8], loc: u32, file: usize) -> Result<Entry> {
    let mut b = data.get(loc as usize..).context("PAK 위치 오류")?;
    let bits = num(&mut b)?;
    if bits & 63 == 63 {
        num(&mut b)?;
    }
    let mut field = |shift: u32| -> Result<u64> {
        if bits >> shift & 1 != 0 {
            Ok(num(&mut b)? as u64)
        } else {
            wide(&mut b)
        }
    };
    let offset = field(31)?;
    let size = field(30)?;
    ensure!(
        bits >> 22 & 1 == 1 && (1..=32 * 1024 * 1024).contains(&size),
        "리소스 항목 형식 오류"
    );
    Ok(Entry { file, offset, size })
}
#[derive(Default)]
pub struct Index {
    files: Vec<File>,
    pub tables: BTreeMap<String, Entry>,
    pub banks: BTreeMap<String, Entry>,
    pub media: BTreeMap<(bool, u32), Entry>,
    pub names: BTreeMap<u32, String>,
}
impl Index {
    pub fn add(&mut self, path: &Path, language: Option<&str>) -> Result<()> {
        let lang = language.unwrap_or_default();
        let mut f = File::open(path)?;
        f.seek(SeekFrom::End(-512))?;
        let mut tail = [0; 512];
        f.read_exact(&mut tail)?;
        let i = tail
            .windows(4)
            .rposition(|s| s == 0x5a6f12e1u32.to_le_bytes())
            .context("PAK 헤더 누락")?;
        ensure!(i > 0 && tail[i - 1] == 1, "지원하지 않는 PAK 인덱스");
        let mut footer = &tail[i + 4..];
        let _format = num(&mut footer)?;
        let data = region(&mut f, wide(&mut footer)?, wide(&mut footer)?)?;
        let mut b = data.as_slice();
        let mount = string(&mut b)?;
        let _count = num(&mut b)?;
        let _seed = wide(&mut b)?;
        match num(&mut b)? {
            0 => {}
            1 => {
                take(&mut b, 36)?;
            }
            _ => anyhow::bail!("경로 색인 형식 오류"),
        }
        ensure!(num(&mut b)? == 1, "PAK 폴더 목록 없음");
        let dir = region(&mut f, wide(&mut b)?, wide(&mut b)?)?;
        take(&mut b, 20)?;
        let n = num(&mut b)?;
        let entries = take(&mut b, n as usize)?;
        let mut d = dir.as_slice();
        let voice = format!("S1Game/Content/WwiseAudio/{lang}/");
        let cn = "S1Game/Content/WwiseAudio/Chinese/";
        let media = format!("S1Game/Content/WwiseAudio/Media/{lang}/");
        let chinese = "S1Game/Content/WwiseAudio/Media/Chinese/";
        let id = self.files.len();
        let mut keep = false;
        for _ in 0..num(&mut d)? {
            let folder = format!("{}{}", mount, string(&mut d)?);
            let folder = folder.strip_prefix("../../../").unwrap_or(&folder);
            let bank = folder == voice || folder == cn;
            let stream = folder == media || folder == chinese;
            let event = folder.contains("/WwiseAsset/Event/");
            for _ in 0..num(&mut d)? {
                let name = string(&mut d)?;
                let loc = num(&mut d)?;
                if language.is_none() {
                    if folder == "S1Game/Content/DataTable/"
                        && matches!(name.rsplit_once('.'), Some(("DT_ItemUniqueInfo" | "DT_ItemConfig" | "DT_IngameWeapon", "uasset" | "uexp")))
                    {
                        if loc == 0x80000000 {
                            self.tables.remove(&name);
                        } else {
                            self.tables.insert(name, entry(entries, loc, id)?);
                            keep = true;
                        }
                    }
                    continue;
                }
                if event
                    && name.starts_with("AKE_Play_VO_")
                    && let Some(tag) = name.strip_suffix(".uexp")
                {
                    let hash = tag.bytes().fold(2166136261u32, |h, c| {
                        h.wrapping_mul(16777619) ^ u32::from(c.to_ascii_lowercase())
                    });
                    self.names.insert(hash, tag.to_string());
                }
                if bank && name.starts_with("AKB_VO_") && name.ends_with(".bnk") {
                    ensure!(
                        !name.contains(['/', '\\', ':']) && !name.contains(".."),
                        "잘못된 음성 파일명"
                    );
                    let key = format!("{folder}{name}");
                    if loc == 0x80000000 {
                        self.banks.remove(&key);
                    } else {
                        self.banks.insert(key, entry(entries, loc, id)?);
                        keep = true;
                    }
                } else if stream && let Some(mid) = name.strip_suffix(".wem") {
                    let key = (folder == chinese, mid.parse()?);
                    if loc == 0x80000000 {
                        self.media.remove(&key);
                    } else {
                        self.media.insert(key, entry(entries, loc, id)?);
                        keep = true;
                    }
                }
            }
        }
        if keep {
            self.files.push(f);
        }
        Ok(())
    }
    pub fn read(&mut self, r: Entry) -> Result<Vec<u8>> {
        let f = &mut self.files[r.file];
        f.seek(SeekFrom::Start(r.offset))?;
        let mut header = [0; 48];
        f.read_exact(&mut header)?;
        let mut a = &header[8..];
        let packed = wide(&mut a)?;
        let size = wide(&mut a)?;
        let method = num(&mut a)?;
        ensure!(
            size == r.size && method <= 1,
            "리소스 압축 형식 또는 길이 오류"
        );
        let mut ranges = Vec::new();
        if method == 1 {
            let mut size_buf = [0; 4];
            f.read_exact(&mut size_buf)?;
            let count = word(&size_buf)?;
            ensure!((1..=16384).contains(&count), "압축 블록 수 오류");
            let mut desc = vec![0; count as usize * 16];
            f.read_exact(&mut desc)?;
            let mut data = desc.as_slice();
            for _ in 0..count {
                let start = wide(&mut data)?;
                let end = wide(&mut data)?;
                ensure!(start < end && end <= 128 * 1024 * 1024, "블록 범위 오류");
                ranges.push((start, end - start));
            }
        }
        let mut flags = [0; 5];
        f.read_exact(&mut flags)?;
        ensure!(flags[0] & 1 == 1, "리소스 헤더 형식 오류");
        if method == 0 {
            ensure!(packed == size, "미압축 리소스 크기 오류");
            let mut data = region(f, r.offset + 53, size.next_multiple_of(16))?;
            data.truncate(size as usize);
            return Ok(data);
        }
        let bs = word(&flags[1..])? as usize;
        ensure!(
            bs > 0 && ranges.len() == (size as usize).div_ceil(bs),
            "리소스 블록 크기 오류"
        );
        let mut bytes = vec![0; size as usize];
        let mut decoder = oozextract::Extractor::new();
        for ((start, n), out) in ranges.into_iter().zip(bytes.chunks_mut(bs)) {
            let block = region(
                f,
                r.offset.checked_add(start).context("블록 위치 오류")?,
                n.next_multiple_of(16),
            )?;
            let got = decoder
                .read_from_slice(&block[..n as usize], out)
                .map_err(|e| anyhow::anyhow!("리소스 압축 해제 실패: {e}"))?;
            ensure!(got == out.len(), "압축 해제 길이 오류");
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moved_entries_use_directory_not_a_known_position() {
        for location in [71u64, 89001, u32::MAX as u64 + 4] {
            let mut data = vec![9; 19];
            let small = location <= u32::MAX as u64;
            let flags = (u32::from(small) << 31) | (1 << 30) | (1 << 22) | 63;
            data.extend(flags.to_le_bytes());
            data.extend(8192u32.to_le_bytes());
            if small {
                data.extend((location as u32).to_le_bytes());
            } else {
                data.extend(location.to_le_bytes());
            }
            data.extend(42u32.to_le_bytes());
            let e = entry(&data, 19, 3).unwrap();
            assert_eq!((e.file, e.offset, e.size), (3, location, 42));
            data.pop();
            assert!(entry(&data, 19, 3).is_err());
        }
    }
    #[test]
    fn invalid_index_boundaries_are_errors() {
        assert!(entry(&[], u32::MAX, 0).is_err());
        assert!(string(&mut &i32::MIN.to_le_bytes()[..]).is_err());
        assert!(string(&mut &[5, 0, 0, 0, 0][..]).is_err());
    }
}
