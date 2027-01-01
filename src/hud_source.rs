use crate::pak;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::io::{Read, Seek, SeekFrom};
#[derive(Deserialize)]
pub(crate) struct Source {
    offset: u64,
    length: usize,
    sha: String,
    size: usize,
    digest: String,
    blocks: Vec<(usize, usize)>,
}

const LIMIT: usize = 16 * 1024 * 1024;
impl Source {
    pub(crate) fn read(&self, input: &mut (impl Read + Seek)) -> Result<Vec<u8>> {
        ensure!(
            (53..=LIMIT).contains(&self.length) && (12..=LIMIT).contains(&self.size),
            "리소스 크기 오류"
        );
        input.seek(SeekFrom::Start(self.offset))?;
        let mut raw = vec![0; self.length];
        input.read_exact(&mut raw)?;
        ensure!(pak::sha256(&raw) == self.sha, "원본 리소스 데이터 불일치");
        let mut decoded = vec![0; self.size];
        if self.blocks.is_empty() {
            ensure!(
                raw[24..28] == [0; 4]
                    && raw[48] == 1
                    && raw.len() == 53 + self.size.next_multiple_of(16),
                "리소스 형식 오류"
            );
            decoded.copy_from_slice(&pak::crypt(&raw[53..], true)?[..self.size]);
        } else {
            ensure!(
                raw[24..28] == [1, 0, 0, 0] && self.blocks.len() == self.size.div_ceil(65536),
                "압축 정보 오류"
            );
            let mut decoder = oozextract::Extractor::new();
            for (&(start, end), chunk) in self.blocks.iter().zip(decoded.chunks_mut(65536)) {
                ensure!(start < end && end <= raw.len(), "압축 블록 범위 오류");
                let block = raw
                    .get(start..start + (end - start).next_multiple_of(16))
                    .context("압축 블록 누락")?;
                let data = pak::crypt(block, true)?;
                let n = decoder
                    .read_from_slice(&data[..end - start], chunk)
                    .map_err(|e| anyhow::anyhow!("압축 해제 실패: {e}"))?;
                ensure!(n == chunk.len(), "압축 길이 오류");
            }
        }
        ensure!(
            pak::sha256(&decoded) == self.digest,
            "원본 리소스 검증 실패"
        );
        Ok(decoded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn rejects_changed_span() {
        let mut raw = vec![0; 69];
        raw[48] = 1;
        let mut src = Source {
            offset: 0,
            length: 69,
            sha: pak::sha256(&raw),
            size: 16,
            digest: String::new(),
            blocks: vec![],
        };
        src.digest = pak::sha256(&pak::crypt(&raw[53..], true).unwrap());
        src.read(&mut Cursor::new(&raw)).unwrap();
        raw[58] ^= 1;
        assert!(src.read(&mut Cursor::new(raw)).is_err());
    }
}
