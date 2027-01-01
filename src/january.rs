use crate::{pak, hud_source::Source};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{fs::File, io::{Read, Seek}, path::Path};

pub const DATE: &str = "2027.01.01";
pub const LEGACY_BASIC: &str = "ff66d09efd36b17c5122629a8a461adea664df75761ed4c628ed008eec6d2378";
pub const LEGACY_FULL: &str = "65363afeed4f21c218d1ebf4d57500a4ce7c438ce663578e5ccc5259665e368d";
pub const BASIC: &str = "ebebc2437bf2e28dd3dd42be6a73f5f1867ac8789395a743d91270740874e110";
pub const HUD: &str = "da5abe55d9db215a2506c7400ddb5f53b9b2592aa75ef3e57bddd0f3a601fc16";
pub const NAMES: &str = "43f00f5b65fe34a1a5a10bd769aadb09c559bfb34159379e86b17089ff399ea0";
pub const FULL: &str = "e4b391e9ec2cf8a24968e32bd552be942201bbe504ab7b062c7ed47b00a8808f";
const LOC: &str = "S1Game/Content/Localization/Game/ko-KR/Game.locres";
const LIMIT: usize = 16 * 1024 * 1024;

fn take<'a>(data: &mut &'a [u8], size: usize) -> Result<&'a [u8]> {
    let (head, rest) = data.split_at_checked(size).context("교정 데이터 범위 오류")?;
    *data = rest;
    Ok(head)
}
fn number(data: &mut &[u8]) -> Result<usize> {
    Ok(u32::from_le_bytes(take(data, 4)?.try_into()?) as usize)
}

// Reuse the verified December locres and dictionary rather than embedding another copy.
fn resource(input: &mut &[u8]) -> Result<Vec<u8>> {
    let header = take(input, 53)?;
    let size = u64::from_le_bytes(header[8..16].try_into()?) as usize;
    ensure!(size <= LIMIT && header[24..28] == [0;4] && header[48] == 1, "내장 번역 형식 오류");
    let mut data = pak::crypt(take(input, size.next_multiple_of(16))?, true)?;
    data.truncate(size);
    Ok(data)
}

fn apply_delta(base: &[u8], mut patch: &[u8]) -> Result<Vec<u8>> {
    let size = number(&mut patch)?;
    ensure!((1..=LIMIT).contains(&size), "교정 크기 오류");
    let mut result = Vec::with_capacity(size);
    while !patch.is_empty() {
        let op = number(&mut patch)?;
        let len = op & 0x7fff_ffff;
        ensure!(len > 0 && len <= size - result.len(), "교정 길이 오류");
        let part = if op >> 31 == 0 {
            take(&mut patch, len)?
        } else {
            let start = number(&mut patch)?;
            base.get(start..start + len).context("기본 번역 범위 오류")?
        };
        result.extend_from_slice(part);
    }
    ensure!(result.len() == size, "교정 데이터 누락");
    Ok(result)
}

#[derive(Deserialize)]
struct Script {
    path: String,
    source: Source,
    edits: Vec<(usize, usize, Vec<u8>)>,
    digest: String,
    count: usize,
}

fn scripts(input: &mut (impl Read + Seek)) -> Result<Vec<(String, Vec<u8>)>> {
    let plan: Vec<Script> = serde_json::from_str(include_str!("../assets/20270101/hud.json"))?;
    ensure!(plan.len() == 7 && plan.iter().map(|s| s.count).sum::<usize>() == 18, "화면 교정 목록 오류");
    let mut files = Vec::new();
    for item in plan {
        ensure!(item.path.starts_with("S1Game/Content/Script/") && item.path.ends_with(".lua")
            && !item.path.contains("..") && !item.path.contains('\\'), "화면 경로 오류");
        let mut bytes = item.source.read(input).with_context(|| item.path.clone())?;
        let mut end = bytes.len();
        for (pos, len, insert) in item.edits.into_iter().rev() {
            ensure!(pos <= end && len <= end - pos && len > 0, "화면 교정 범위 오류");
            bytes.splice(pos..pos+len, insert);
            end = pos;
        }
        ensure!(pak::sha256(&bytes) == item.digest, "화면 교정 검증 실패: {}", item.path);
        files.push((item.path,bytes));
    }
    Ok(files)
}

type Files = Vec<(String, Vec<u8>)>;

// Never mix a revised FText source with the previous locres source CRC.
// A missing or changed input discards this entire group, not the UI dictionary.
fn localized_tables(paths: &[std::path::PathBuf], loc: &[u8]) -> Result<(Vec<u8>, Files)> {
    let mut index = crate::voice::installed_index(paths, None)?;
    let mut plan = include_bytes!("../assets/20270101/names.bin").as_slice();
    let mut files = Vec::with_capacity(6);
    for i in 0..=6 {
        let len = number(&mut plan)?;
        let name = std::str::from_utf8(take(&mut plan, len)?)?;
        let before = pak::hex(take(&mut plan, 32)?);
        let after = pak::hex(take(&mut plan, 32)?);
        let size = number(&mut plan)?;
        let delta = take(&mut plan, size)?;
        let table;
        let raw = if i == 6 {
            ensure!(name == "Game.locres" && plan.is_empty(), "이름 교정 목록 오류");
            loc
        } else {
            let entry = index.tables.remove(name).with_context(|| format!("이름 자료 없음: {name}"))?;
            table = index.read(entry).with_context(|| format!("이름 자료 읽기: {name}"))?;
            table.as_slice()
        };
        ensure!(pak::sha256(raw) == before, "이름 자료 변경: {name}");
        let updated = apply_delta(raw, delta)?;
        ensure!(pak::sha256(&updated) == after, "이름 교정 검증 실패: {name}");
        if i == 6 {
            return Ok((updated, files));
        }
        files.push((format!("S1Game/Content/DataTable/{name}"), updated));
    }
    anyhow::bail!("이름 교정 목록 누락")
}

pub fn package(mut base: &[u8], path: &Path, paths: &[std::path::PathBuf]) -> Result<Vec<u8>> {
    let mut loc = apply_delta(&resource(&mut base)?, include_bytes!("../assets/20270101/january.bin"))?;
    let _ = resource(&mut base)?;
    let dict = resource(&mut base)?;
    let mut extra = vec![
        ("S1Game/Content/Script/Common/Framework/CNTOKRUI.lua".to_string(), include_bytes!("../assets/20270101/ui.bin").to_vec()),
        ("S1Game/Content/Script/Common/Framework/CNTOKRDictionary.lua".to_string(), dict),
    ];
    let hud = match File::open(path).context("pakchunk0-Windows.pak 열기 실패").and_then(|mut f| scripts(&mut f)) {
        Ok(files) => {
            extra.extend(files);
            super::trace("화면 문구 18곳 교정 구성 완료");
            true
        }
        Err(e) => {
            super::trace(&format!("화면 문구 18곳 제외: {e:#}"));
            false
        }
    };
    let names = match localized_tables(paths, &loc) {
        Ok((updated, files)) => {
            loc = updated;
            extra.extend(files);
            super::trace("이름 표 교정 완료 · 아이템 953건(무기 스킨 96건 포함) · 무기 표시 21건");
            true
        }
        Err(e) => {
            super::trace(&format!("이름 표 제외 · 이름은 화면 변환만 적용: {e:#}"));
            false
        }
    };
    let expected = match (hud, names) {
        (false, false) => BASIC,
        (true, false) => HUD,
        (false, true) => NAMES,
        (true, true) => FULL,
    };
    let out = pak::archive(LOC, &loc, &extra)?;
    ensure!(pak::sha256(&out) == expected, "1월 교정 파일 검증 실패");
    super::trace("한국어 교정판 2027.01.01 검증 완료 · 53,904키");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_name_tables_cannot_patch_locres_alone() {
        let err = localized_tables(&[], b"unchanged").unwrap_err();
        assert!(err.to_string().contains("DT_ItemUniqueInfo.uasset"));
    }
    #[test]
    fn invalid_patch_and_wrong_script_inputs_are_rejected() {
        for p in [&[2,0,0,0,1,0,0,0,1][..], &[1,0,0,0,1,0,0,128,2,0,0,0], &[0,0,0,0]] {
            assert!(apply_delta(&[1],p).is_err());
        }
        assert!(scripts(&mut std::io::Cursor::new(vec![0;100])).is_err());
    }
}
