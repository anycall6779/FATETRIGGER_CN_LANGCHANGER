use crate::build_config::*;
use aes::{
    Aes256,
    cipher::{BlockDecrypt, BlockEncrypt, KeyInit, generic_array::GenericArray},
};
use anyhow::{Result, ensure};
use sha1::{Digest, Sha1};
use sha2::Sha256;

pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}
fn key() -> Result<Vec<u8>> {
    let s = &spec().aes_key;
    ensure!(s.len() == 64, "내장 암호화 설정이 올바르지 않습니다.");
    (0..64)
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&s[i..i + 2], 16)?))
        .collect()
}
pub fn crypt(data: &[u8], decrypt: bool) -> Result<Vec<u8>> {
    ensure!(
        data.len().is_multiple_of(16),
        "암호화 블록 길이가 올바르지 않습니다."
    );
    let cipher = Aes256::new_from_slice(&key()?).map_err(|_| anyhow::anyhow!("암호화 키 오류"))?;
    let mut out = data.to_vec();
    for block in out.chunks_exact_mut(16) {
        if decrypt {
            cipher.decrypt_block(GenericArray::from_mut_slice(block));
        } else {
            cipher.encrypt_block(GenericArray::from_mut_slice(block));
        }
    }
    Ok(out)
}
fn padded(mut b: Vec<u8>) -> Vec<u8> {
    b.resize(b.len().div_ceil(16) * 16, 0);
    b
}
fn lua_string(s: &str) -> Result<Vec<u8>> {
    ensure!(s.is_ascii() && s.len() < 126, "잘못된 언어 코드입니다.");
    let mut b = vec![4, 0x80 | (s.len() as u8 + 1)];
    b.extend_from_slice(s.as_bytes());
    Ok(b)
}
pub fn payload(text: &str, voice: &str) -> Result<Vec<u8>> {
    ensure!(
        TEXTS.iter().any(|x| x.0 == text),
        "지원하지 않는 텍스트 언어입니다."
    );
    ensure!(
        VOICES.iter().any(|x| x.0 == voice),
        "지원하지 않는 음성 언어입니다."
    );
    ensure!(
        sha256(TEMPLATE) == spec().template_sha256,
        "내장 리소스 무결성 오류입니다."
    );
    let matches: Vec<_> = TEMPLATE
        .windows(MARKER.len())
        .enumerate()
        .filter_map(|(i, w)| (w == MARKER).then_some(i))
        .collect();
    ensure!(matches.len() == 1, "언어 상수 위치가 일치하지 않습니다.");
    let pos = matches[0];
    let mut out = TEMPLATE[..pos].to_vec();
    out.extend(lua_string(text)?);
    out.extend(lua_string(voice)?);
    out.extend_from_slice(&TEMPLATE[pos + MARKER.len()..]);
    Ok(out)
}
fn fstring(s: &str, out: &mut Vec<u8>) {
    out.extend_from_slice(&((s.len() + 1) as i32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    out.push(0);
}
fn entry(offset: u64, size: usize, digest: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&offset.to_le_bytes());
    b.extend_from_slice(&(size as u64).to_le_bytes());
    b.extend_from_slice(&(size as u64).to_le_bytes());
    b.extend_from_slice(&0_u32.to_le_bytes());
    b.extend_from_slice(digest);
    b.push(1);
    b.extend_from_slice(&0_u32.to_le_bytes());
    b
}
pub fn make_pak(text: &str, voice: &str) -> Result<Vec<u8>> {
    with_media(text, voice, &[])
}
pub fn with_media(text: &str, voice: &str, media: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let lua = payload(text, voice)?;
    archive(RESOURCE, &lua, media)
}
pub(crate) fn archive(first: &str, lua: &[u8], media: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut index = Vec::new();
    fstring("../../../", &mut index);
    index.extend_from_slice(&i32::try_from(1 + media.len())?.to_le_bytes());
    for (path, bytes) in std::iter::once((first, lua))
        .chain(media.iter().map(|(p, b)| (p.as_str(), b.as_slice())))
    {
        let cipher = crypt(&padded(bytes.to_vec()), false)?;
        let hash = Sha1::digest(&cipher[..bytes.len()]);
        let offset = data.len() as u64;
        data.extend(entry(0, bytes.len(), &hash));
        data.extend(cipher);
        fstring(path, &mut index);
        index.extend(entry(offset, bytes.len(), &hash));
    }
    let plain = padded(index);
    let encrypted = crypt(&plain, false)?;
    let offset = data.len() as u64;
    data.extend(&encrypted);
    data.extend_from_slice(&[0; 16]);
    data.push(1);
    data.extend_from_slice(&0x5a6f12e1_u32.to_le_bytes());
    data.extend_from_slice(&7_u32.to_le_bytes());
    data.extend_from_slice(&offset.to_le_bytes());
    data.extend_from_slice(&(encrypted.len() as u64).to_le_bytes());
    data.extend_from_slice(&Sha1::digest(&plain));
    if first == RESOURCE && media.is_empty() {
        verify_pak(&data, lua)?;
    } else {
        verify_files(&data, first, lua, media)?;
    }
    Ok(data)
}
pub fn verify_pak(pak: &[u8], lua: &[u8]) -> Result<()> {
    verify_files(pak, RESOURCE, lua, &[])
}
fn verify_files(pak: &[u8], first: &str, lua: &[u8], media: &[(String, Vec<u8>)]) -> Result<()> {
    ensure!(pak.len() > 114, "PAK 크기가 올바르지 않습니다.");
    let f = &pak[pak.len() - 61..];
    ensure!(
        f[16] == 1
            && u32::from_le_bytes(f[17..21].try_into()?) == 0x5a6f12e1
            && u32::from_le_bytes(f[21..25].try_into()?) == 7,
        "PAK 헤더 오류"
    );
    let off = u64::from_le_bytes(f[25..33].try_into()?) as usize;
    let size = u64::from_le_bytes(f[33..41].try_into()?) as usize;
    ensure!(
        off.checked_add(size) == Some(pak.len() - 61),
        "PAK 인덱스 경계 오류"
    );
    let index = crypt(&pak[off..off + size], true)?;
    ensure!(
        Sha1::digest(&index).as_slice() == &f[41..61],
        "PAK 인덱스 해시 오류"
    );
    let mut expected = Vec::new();
    fstring("../../../", &mut expected);
    expected.extend_from_slice(&i32::try_from(1 + media.len())?.to_le_bytes());
    let mut pos = 0;
    for (path, bytes) in std::iter::once((first, lua))
        .chain(media.iter().map(|(p, b)| (p.as_str(), b.as_slice())))
    {
        let start = pos + 53;
        let end = start + bytes.len().next_multiple_of(16);
        ensure!(end <= off, "PAK 페이로드 경계 오류");
        let hash = Sha1::digest(&pak[start..start + bytes.len()]);
        ensure!(pak[pos..start] == entry(0, bytes.len(), &hash), "PAK 헤더 검증 실패");
        ensure!(crypt(&pak[start..end], true)? == padded(bytes.to_vec()), "PAK 페이로드 검증 실패");
        fstring(path, &mut expected);
        expected.extend(entry(pos as u64, bytes.len(), &hash));
        pos = end;
    }
    ensure!(pos == off && index == padded(expected), "PAK 파일 목록 검증 실패");
    Ok(())
}
pub fn known_overlay(bytes: &[u8]) -> Result<bool> {
    let digest = sha256(bytes);
    if legacy_hashes().contains(&digest) {
        return Ok(true);
    }
    for text in TEXTS {
        for voice in VOICES {
            if sha256(&make_pak(text.0, voice.0)?) == digest {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multiple_media_roundtrip_and_tamper() {
        let lua = payload("ko-KR", "ja").unwrap();
        let mut media = vec![("a.wem".to_owned(), vec![5; 21]), ("b.wem".to_owned(), vec![6; 64])];
        let mut bytes = with_media("ko-KR", "ja", &media).unwrap();
        verify_files(&bytes, RESOURCE, &lua, &media).unwrap();
        assert!(verify_pak(&bytes, &lua).is_err());
        media[0].0 = "c.wem".to_owned();
        assert!(verify_files(&bytes, RESOURCE, &lua, &media).is_err());
        media[0].0 = "a.wem".to_owned();
        bytes[106 + lua.len().next_multiple_of(16)] ^= 1;
        assert!(verify_files(&bytes, RESOURCE, &lua, &media).is_err());
    }
    #[test]
    fn all_profiles_roundtrip() {
        for t in TEXTS {
            for v in VOICES {
                verify_pak(&make_pak(t.0, v.0).unwrap(), &payload(t.0, v.0).unwrap()).unwrap();
            }
        }
    }
    #[test]
    fn measured_profile_identical() {
        assert_eq!(
            sha256(&make_pak("ko-KR", "ja").unwrap()),
            "9a493fa3e6d56b628b6cae2e57ebeab7bcbb45de67a54a04946f72003609ed66"
        );
    }
    #[test]
    fn rejects_invalid() {
        assert!(make_pak("invalid", "ja").is_err());
        assert!(make_pak("ko-KR", "Japanese").is_err());
    }
    #[test]
    fn rejects_tampering() {
        let mut p = make_pak("ko-KR", "ja").unwrap();
        p[54] ^= 1;
        assert!(verify_pak(&p, &payload("ko-KR", "ja").unwrap()).is_err());
    }
}
