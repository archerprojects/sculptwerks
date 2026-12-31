//! SculptWerks — zip archive writer and reader | v0.0.2 | Friday 13 November 2026
//!
//! The little of the zip format a 3MF package needs: a handful of entries,
//! each deflated, then the central directory; and reading such a package
//! back, its entries stored or deflated ([`read_zip`]). Plain zip only (no ZIP64), as
//! the 3MF core specification asks of files that fit: an archive past 4 GiB
//! is refused. Entry times are 1 January 1980, the format's earliest.

use std::io::{Read as _, Write as _};

use flate2::Compression;
use flate2::write::DeflateEncoder;

use crate::FileError;

/// The zip "made by" and "needed" version: 2.0, the first with deflate.
const VERSION: u16 = 20;
/// Compression method 8: deflate.
const DEFLATE: u16 = 8;
/// 1 January 1980 in MS-DOS date form.
const DOS_DATE: u16 = (1 << 5) | 1;

/// Builds a zip archive in memory.
#[derive(Default)]
pub(crate) struct ZipWriter {
    out: Vec<u8>,
    central: Vec<u8>,
    entries: u16,
}

impl ZipWriter {
    /// Adds `bytes` as the entry `name` (a `/`-separated path, no leading
    /// `/`).
    ///
    /// # Errors
    /// [`FileError::TooLarge`] past 4 GiB or 65 535 entries.
    pub(crate) fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), FileError> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes)?;
        let packed = encoder.finish()?;
        let crc = crc32fast::hash(bytes);
        let big = |n: usize| u32::try_from(n).map_err(|_| FileError::TooLarge);
        let (packed_len, len, offset) =
            (big(packed.len())?, big(bytes.len())?, big(self.out.len())?);
        let name_len = u16::try_from(name.len()).map_err(|_| FileError::TooLarge)?;
        self.entries = self.entries.checked_add(1).ok_or(FileError::TooLarge)?;

        // Local file header.
        let o = &mut self.out;
        o.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        o.extend_from_slice(&VERSION.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes()); // flags
        o.extend_from_slice(&DEFLATE.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes()); // time
        o.extend_from_slice(&DOS_DATE.to_le_bytes());
        o.extend_from_slice(&crc.to_le_bytes());
        o.extend_from_slice(&packed_len.to_le_bytes());
        o.extend_from_slice(&len.to_le_bytes());
        o.extend_from_slice(&name_len.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes()); // extra length
        o.extend_from_slice(name.as_bytes());
        o.extend_from_slice(&packed);

        // Its central directory record.
        let c = &mut self.central;
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&VERSION.to_le_bytes()); // made by
        c.extend_from_slice(&VERSION.to_le_bytes()); // needed
        c.extend_from_slice(&0u16.to_le_bytes()); // flags
        c.extend_from_slice(&DEFLATE.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes()); // time
        c.extend_from_slice(&DOS_DATE.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&packed_len.to_le_bytes());
        c.extend_from_slice(&len.to_le_bytes());
        c.extend_from_slice(&name_len.to_le_bytes());
        c.extend_from_slice(&[0; 8]); // extra, comment, disk lengths; internal attributes
        c.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        c.extend_from_slice(&offset.to_le_bytes());
        c.extend_from_slice(name.as_bytes());
        Ok(())
    }

    /// The finished archive.
    ///
    /// # Errors
    /// [`FileError::TooLarge`] past 4 GiB.
    pub(crate) fn finish(mut self) -> Result<Vec<u8>, FileError> {
        let big = |n: usize| u32::try_from(n).map_err(|_| FileError::TooLarge);
        let (start, size) = (big(self.out.len())?, big(self.central.len())?);
        big(self.out.len() + self.central.len() + 22)?;
        self.out.extend_from_slice(&self.central);
        let o = &mut self.out;
        o.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        o.extend_from_slice(&[0; 4]); // this disk, the directory's disk
        o.extend_from_slice(&self.entries.to_le_bytes());
        o.extend_from_slice(&self.entries.to_le_bytes());
        o.extend_from_slice(&size.to_le_bytes());
        o.extend_from_slice(&start.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes()); // comment length
        Ok(self.out)
    }
}

/// Compression method 0: stored.
const STORED: u16 = 0;

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// Reads every entry of the archive `zip` through its central directory:
/// each entry's name and bytes, stored or deflated, checked against its CRC
/// and size. Entries of other methods, and ZIP64 archives, are refused.
///
/// # Errors
/// [`FileError::Damaged`] for a broken or unsupported archive.
pub(crate) fn read_zip(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, FileError> {
    let broken = || FileError::Damaged("the zip package is damaged".into());
    // The end record is the last 22 bytes, unless a comment follows it.
    let end = (0..=zip.len().saturating_sub(22))
        .rev()
        .take(22 + usize::from(u16::MAX))
        .find(|&i| u32_at(zip, i) == Some(0x0605_4b50))
        .ok_or_else(broken)?;
    let count = usize::from(u16_at(zip, end + 10).ok_or_else(broken)?);
    let mut at = u32_at(zip, end + 16).ok_or_else(broken)? as usize;
    if at == u32::MAX as usize {
        return Err(FileError::Damaged("ZIP64 packages are not read".into()));
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(zip, at) != Some(0x0201_4b50) {
            return Err(broken());
        }
        let field = |o: usize| u16_at(zip, at + o).ok_or_else(broken);
        let word = |o: usize| u32_at(zip, at + o).ok_or_else(broken);
        let method = field(10)?;
        let crc = word(16)?;
        let packed = word(20)? as usize;
        let len = word(24)? as usize;
        let name_len = usize::from(field(28)?);
        let skip = name_len + usize::from(field(30)?) + usize::from(field(32)?);
        let local = word(42)? as usize;
        let name = zip.get(at + 46..at + 46 + name_len).ok_or_else(broken)?;
        let name = String::from_utf8_lossy(name).into_owned();
        if u32_at(zip, local) != Some(0x0403_4b50) {
            return Err(broken());
        }
        let data = local
            + 30
            + usize::from(u16_at(zip, local + 26).ok_or_else(broken)?)
            + usize::from(u16_at(zip, local + 28).ok_or_else(broken)?);
        let raw = zip.get(data..data + packed).ok_or_else(broken)?;
        let bytes = match method {
            STORED => raw.to_vec(),
            DEFLATE => {
                let mut bytes = Vec::with_capacity(len);
                flate2::read::DeflateDecoder::new(raw)
                    .read_to_end(&mut bytes)
                    .map_err(|_| broken())?;
                bytes
            }
            m => {
                return Err(FileError::Damaged(format!(
                    "{name}: zip method {m} is not read"
                )));
            }
        };
        if bytes.len() != len || crc32fast::hash(&bytes) != crc {
            return Err(broken());
        }
        out.push((name, bytes));
        at += 46 + skip;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_read_back_whole() {
        let mut z = ZipWriter::default();
        let big: Vec<u8> = (0..50_000u32)
            .flat_map(|i| (i % 251).to_le_bytes())
            .collect();
        z.add("[Content_Types].xml", b"<Types/>").unwrap();
        z.add("3D/3dmodel.model", &big).unwrap();
        z.add("empty", b"").unwrap();
        let zip = z.finish().unwrap();
        let back = read_zip(&zip).unwrap();
        assert_eq!(back.len(), 3);
        assert_eq!(
            back[0],
            ("[Content_Types].xml".into(), b"<Types/>".to_vec())
        );
        assert_eq!(back[1].1, big);
        assert_eq!(back[2], ("empty".into(), Vec::new()));
        assert!(read_zip(&zip[..zip.len() - 1]).is_err());
        let mut bad = zip.clone();
        bad[50] ^= 0xff;
        assert!(read_zip(&bad).is_err());
    }
}
