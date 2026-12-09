//! Pure-Rust streaming ZIP reader & writer (STORE method 0, CRC32 + size verified, offset-relative
//! for self-extracting `harness-setup.exe`, `03 §9.5`, `PKG-01..04`).

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const SIG_LOCAL: u32 = 0x0403_4B50;
const SIG_CENTRAL: u32 = 0x0201_4B50;
const SIG_EOCD: u32 = 0x0605_4B50;

pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

#[derive(Debug, Clone)]
pub struct ZipEntryInfo {
    pub name: String,
    pub method: u16,
    pub crc32: u32,
    pub comp_size: u32,
    pub uncomp_size: u32,
    pub local_header_offset: u32,
}

/// Validate a ZIP entry path per `03 §9.5`: UTF-8, no `..`, no absolute/drive/`:`/NUL.
pub fn validate_zip_entry_name(name: &str) -> Result<String, String> {
    if name.is_empty()
        || name.contains('\0')
        || name.contains(':')
        || name.contains('\\')
        || name.starts_with('/')
    {
        return Err(format!("Unsafe zip entry name: '{name}'"));
    }
    for part in name.split('/') {
        if part == ".." {
            return Err(format!("Path traversal in zip entry: '{name}'"));
        }
    }
    Ok(name.to_string())
}

/// Write a valid STORE (method 0) ZIP archive from `(relative_name, bytes)` pairs.
pub fn write_store_zip(dest: &Path, entries: &[(String, Vec<u8>)]) -> Result<u64, String> {
    if entries.len() > 65_535 {
        return Err("Too many zip entries (max 65535).".into());
    }
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p).map_err(|e| format!("mkdir zip parent: {e}"))?;
    }
    let mut f = File::create(dest).map_err(|e| format!("create zip: {e}"))?;
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;

    for (raw_name, data) in entries {
        let name = validate_zip_entry_name(raw_name)?;
        let nb = name.as_bytes();
        let crc = crc32_ieee(data);
        let sz = data.len() as u32;

        // Local file header (30 bytes + name + data)
        let mut lh = Vec::with_capacity(30 + nb.len());
        lh.extend_from_slice(&SIG_LOCAL.to_le_bytes());
        lh.extend_from_slice(&20u16.to_le_bytes()); // version needed
        lh.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        lh.extend_from_slice(&0u16.to_le_bytes()); // method STORE
        lh.extend_from_slice(&0u16.to_le_bytes()); // time
        lh.extend_from_slice(&0u16.to_le_bytes()); // date
        lh.extend_from_slice(&crc.to_le_bytes());
        lh.extend_from_slice(&sz.to_le_bytes());
        lh.extend_from_slice(&sz.to_le_bytes());
        lh.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes()); // extra len
        lh.extend_from_slice(nb);

        f.write_all(&lh).map_err(|e| e.to_string())?;
        f.write_all(data).map_err(|e| e.to_string())?;

        // Central directory header (46 bytes + name)
        central.extend_from_slice(&SIG_CENTRAL.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8
        central.extend_from_slice(&0u16.to_le_bytes()); // method STORE
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&sz.to_le_bytes());
        central.extend_from_slice(&sz.to_le_bytes());
        central.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(nb);

        offset = offset
            .checked_add((lh.len() + data.len()) as u32)
            .ok_or("Zip archive exceeds 4 GiB non-ZIP64 limit.")?;
    }

    let cd_size = central.len() as u32;
    let cd_offset = offset;
    f.write_all(&central).map_err(|e| e.to_string())?;

    // End of Central Directory (22 bytes)
    let count = entries.len() as u16;
    let mut eocd = Vec::with_capacity(22);
    eocd.extend_from_slice(&SIG_EOCD.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes()); // disk num
    eocd.extend_from_slice(&0u16.to_le_bytes()); // cd disk
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&cd_size.to_le_bytes());
    eocd.extend_from_slice(&cd_offset.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes()); // comment len
    f.write_all(&eocd).map_err(|e| e.to_string())?;
    f.flush().map_err(|e| e.to_string())?;
    Ok((cd_offset as u64) + (cd_size as u64) + 22)
}

fn rd_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Read all entries from a ZIP archive starting at `base_offset` within `path` (supports appended ZIP in `harness-setup.exe`).
pub fn read_zip_entries_at(
    path: &Path,
    base_offset: u64,
    payload_len: Option<u64>,
) -> Result<Vec<(ZipEntryInfo, Vec<u8>)>, String> {
    let mut f = File::open(path).map_err(|e| format!("open zip: {e}"))?;
    let total_len = f.metadata().map_err(|e| e.to_string())?.len();
    let end_offset = match payload_len {
        Some(len) => base_offset + len,
        None => total_len,
    };
    if end_offset > total_len || end_offset < base_offset + 22 {
        return Err("Archive is truncated or invalid.".into());
    }
    let slice_len = end_offset - base_offset;
    let tail_len = slice_len.min(65_557) as usize;
    f.seek(SeekFrom::Start(end_offset - tail_len as u64))
        .map_err(|e| e.to_string())?;
    let mut tail = vec![0u8; tail_len];
    f.read_exact(&mut tail).map_err(|e| e.to_string())?;

    // Locate EOCD backwards
    let mut eocd_pos = None;
    for i in (0..=tail.len().saturating_sub(22)).rev() {
        if rd_u32(&tail, i) == SIG_EOCD {
            eocd_pos = Some(i);
            break;
        }
    }
    let ep = eocd_pos.ok_or("Missing ZIP End of Central Directory.")?;
    let disk_num = rd_u16(&tail, ep + 4);
    let cd_disk = rd_u16(&tail, ep + 6);
    let count = rd_u16(&tail, ep + 10);
    let cd_size = rd_u32(&tail, ep + 12);
    let cd_offset = rd_u32(&tail, ep + 16);
    if disk_num != 0 || cd_disk != 0 {
        return Err("Multi-disk ZIP archives are not supported.".into());
    }
    if count == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        return Err("ZIP64 archives are not supported.".into());
    }

    f.seek(SeekFrom::Start(base_offset + cd_offset as u64))
        .map_err(|e| e.to_string())?;
    let mut cd = vec![0u8; cd_size as usize];
    f.read_exact(&mut cd).map_err(|e| format!("read central dir: {e}"))?;

    let mut pos = 0usize;
    let mut infos = Vec::with_capacity(count as usize);
    for _ in 0..count {
        if pos + 46 > cd.len() || rd_u32(&cd, pos) != SIG_CENTRAL {
            return Err("Corrupt central directory entry.".into());
        }
        let flags = rd_u16(&cd, pos + 8);
        if (flags & 1) != 0 {
            return Err("Encrypted ZIP archives are not supported.".into());
        }
        let method = rd_u16(&cd, pos + 10);
        if method != 0 {
            return Err(format!("Unsupported ZIP compression method {method} (STORE required)."));
        }
        let crc = rd_u32(&cd, pos + 16);
        let comp = rd_u32(&cd, pos + 20);
        let uncomp = rd_u32(&cd, pos + 24);
        let name_len = rd_u16(&cd, pos + 28) as usize;
        let extra_len = rd_u16(&cd, pos + 30) as usize;
        let comm_len = rd_u16(&cd, pos + 32) as usize;
        let lh_off = rd_u32(&cd, pos + 42);
        if pos + 46 + name_len > cd.len() {
            return Err("Truncated ZIP entry name.".into());
        }
        let raw_name = std::str::from_utf8(&cd[pos + 46..pos + 46 + name_len])
            .map_err(|_| "Non-UTF-8 ZIP entry name.")?;
        let name = validate_zip_entry_name(raw_name)?;
        infos.push(ZipEntryInfo {
            name,
            method,
            crc32: crc,
            comp_size: comp,
            uncomp_size: uncomp,
            local_header_offset: lh_off,
        });
        pos += 46 + name_len + extra_len + comm_len;
    }

    let mut result = Vec::with_capacity(infos.len());
    for info in infos {
        f.seek(SeekFrom::Start(base_offset + info.local_header_offset as u64))
            .map_err(|e| e.to_string())?;
        let mut lh = [0u8; 30];
        f.read_exact(&mut lh).map_err(|e| e.to_string())?;
        if rd_u32(&lh, 0) != SIG_LOCAL {
            return Err("Corrupt local file header.".into());
        }
        let nlen = rd_u16(&lh, 26) as u64;
        let elen = rd_u16(&lh, 28) as u64;
        f.seek(SeekFrom::Current((nlen + elen) as i64))
            .map_err(|e| e.to_string())?;
        let mut data = vec![0u8; info.comp_size as usize];
        f.read_exact(&mut data).map_err(|e| e.to_string())?;
        if data.len() as u32 != info.uncomp_size || crc32_ieee(&data) != info.crc32 {
            return Err(format!("CRC32 or size mismatch for '{}'.", info.name));
        }
        result.push((info, data));
    }
    Ok(result)
}

/// Extract a ZIP archive (optionally at a non-zero offset) into `dest_dir`.
pub fn extract_zip_at(
    archive: &Path,
    base_offset: u64,
    payload_len: Option<u64>,
    dest_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let entries = read_zip_entries_at(archive, base_offset, payload_len)?;
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let mut written = Vec::new();
    for (info, data) in entries {
        if info.name.ends_with('/') {
            let _ = fs::create_dir_all(dest_dir.join(&info.name));
            continue;
        }
        let target = dest_dir.join(info.name.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&target, &data).map_err(|e| e.to_string())?;
        written.push(target);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::now_epoch_ms;

    #[test]
    fn pkg_zipread_roundtrip_crc_offset_and_traversal_refusal() {
        let dir = std::env::temp_dir().join(format!("sh-zip-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let zip_path = dir.join("test.zip");
        let entries = vec![
            ("SimpleHarness/hello.txt".into(), b"Hello Antigravity!".to_vec()),
            ("SimpleHarness/sub/data.json".into(), b"{\"ok\":true}".to_vec()),
        ];
        write_store_zip(&zip_path, &entries).unwrap();

        // Append after a fake stub prefix to test offset-relative reading (harness-setup.exe)
        let sfx_path = dir.join("fake-setup.exe");
        let mut sfx = b"FAKE-STUB-PREFIX-BYTES".to_vec();
        let stub_len = sfx.len() as u64;
        let zip_bytes = fs::read(&zip_path).unwrap();
        let pay_len = zip_bytes.len() as u64;
        sfx.extend_from_slice(&zip_bytes);
        fs::write(&sfx_path, &sfx).unwrap();

        let out_dir = dir.join("out");
        let files = extract_zip_at(&sfx_path, stub_len, Some(pay_len), &out_dir).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(fs::read_to_string(out_dir.join("SimpleHarness/hello.txt")).unwrap(), "Hello Antigravity!");

        assert!(validate_zip_entry_name("../evil.txt").is_err());
        assert!(validate_zip_entry_name("C:/abs.txt").is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
