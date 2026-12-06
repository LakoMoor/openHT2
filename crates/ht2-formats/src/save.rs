//! Reader for Hard Truck 2 player profile / save files (`.pl1`), stored as
//! Microsoft Compound File Binary (OLE2 / CFBF) containers.

use crate::sdte::cp1251_to_string;
use crate::{Error, Result};

const CFBF_MAGIC: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const ENDOFCHAIN: u32 = 0xffff_fffe;
#[cfg(test)]
const FREESECT: u32 = 0xffff_ffff;

/// Kind of a directory entry inside a Compound File.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Storage,
    Stream,
    Root,
}

/// One directory entry (storage or stream) in a `.pl1` Compound File.
#[derive(Debug, Clone)]
pub struct Entry {
    pub index: usize,
    pub name: String,
    pub kind: EntryKind,
    pub data: Vec<u8>,
}

/// Parsed OLE2 / CFBF container.
#[derive(Debug, Clone)]
pub struct CompoundFile {
    pub sector_size: usize,
    pub mini_sector_size: usize,
    pub entries: Vec<Entry>,
}

fn u16_le(b: &[u8], off: usize) -> Result<u16> {
    let s = b.get(off..off + 2).ok_or(Error::Eof(off))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(b: &[u8], off: usize) -> Result<u32> {
    let s = b.get(off..off + 4).ok_or(Error::Eof(off))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_chain(start: u32, fat: &[u32], block_size: usize, buf: &[u8], header_skip: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut cur = start;
    let mut steps = 0usize;
    let max_steps = fat.len().saturating_add(1);
    while cur < ENDOFCHAIN {
        if steps >= max_steps {
            return Err(Error::Other("cyclic FAT chain in .pl1".into()));
        }
        let off = header_skip.checked_add((cur as usize).checked_mul(block_size).ok_or(Error::Eof(buf.len()))?).ok_or(Error::Eof(buf.len()))?;
        let slice = buf.get(off..off + block_size).ok_or(Error::Eof(off))?;
        out.extend_from_slice(slice);
        cur = *fat.get(cur as usize).ok_or_else(|| Error::Other("FAT index out of range".into()))?;
        steps += 1;
    }
    Ok(out)
}

impl CompoundFile {
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < 512 || data[..8] != CFBF_MAGIC {
            return Err(Error::Other("not a CFBF/OLE2 .pl1 file".into()));
        }
        let sec_shift = u16_le(data, 30)? as u32;
        let mini_shift = u16_le(data, 32)? as u32;
        if !(9..=12).contains(&sec_shift) || !(6..=sec_shift).contains(&mini_shift) {
            return Err(Error::Other("unsupported CFBF sector shift".into()));
        }
        let sector_size = 1usize << sec_shift;
        let mini_sector_size = 1usize << mini_shift;
        let dir_start = u32_le(data, 48)?;
        let mini_cutoff = u32_le(data, 56)? as usize;
        let minifat_start = u32_le(data, 60)?;
        let difat_start = u32_le(data, 68)?;

        // Collect FAT sector IDs from header DIFAT (109 entries) + optional extra DIFAT chain.
        let mut fat_sectors = Vec::new();
        for i in 0..109 {
            let s = u32_le(data, 76 + i * 4)?;
            if s < ENDOFCHAIN {
                fat_sectors.push(s);
            }
        }
        let mut difat_cur = difat_start;
        let mut difat_guard = 0usize;
        while difat_cur < ENDOFCHAIN {
            difat_guard += 1;
            if difat_guard > 1024 {
                return Err(Error::Other("cyclic DIFAT chain".into()));
            }
            let off = sector_size + (difat_cur as usize) * sector_size;
            let entries_per_sec = sector_size / 4 - 1;
            for i in 0..entries_per_sec {
                let s = u32_le(data, off + i * 4)?;
                if s < ENDOFCHAIN {
                    fat_sectors.push(s);
                }
            }
            difat_cur = u32_le(data, off + entries_per_sec * 4)?;
        }

        let mut fat = Vec::with_capacity(fat_sectors.len() * (sector_size / 4));
        for s in fat_sectors {
            let off = sector_size + (s as usize) * sector_size;
            for i in 0..(sector_size / 4) {
                fat.push(u32_le(data, off + i * 4)?);
            }
        }

        let minifat_bytes = if minifat_start < ENDOFCHAIN {
            read_chain(minifat_start, &fat, sector_size, data, sector_size)?
        } else {
            Vec::new()
        };
        let mut minifat = Vec::with_capacity(minifat_bytes.len() / 4);
        for chunk in minifat_bytes.chunks_exact(4) {
            minifat.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }

        let dir_bytes = read_chain(dir_start, &fat, sector_size, data, sector_size)?;
        struct RawEntry {
            index: usize,
            name: String,
            kind: EntryKind,
            start: u32,
            size: usize,
        }
        let mut raw_entries = Vec::new();
        for (idx, ent) in dir_bytes.chunks_exact(128).enumerate() {
            let otype = ent[66];
            let kind = match otype {
                0 => continue,
                1 => EntryKind::Storage,
                2 => EntryKind::Stream,
                5 => EntryKind::Root,
                _ => continue,
            };
            let nlen = (u16_le(ent, 64)? as usize).min(64);
            let chars: Vec<u16> = ent[..nlen.saturating_sub(2)]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let name = String::from_utf16_lossy(&chars);
            let start = u32_le(ent, 116)?;
            let size = u32_le(ent, 120)? as usize;
            raw_entries.push(RawEntry { index: idx, name, kind, start, size });
        }

        let ministream = raw_entries
            .iter()
            .find(|e| e.kind == EntryKind::Root && e.start < ENDOFCHAIN && e.size > 0)
            .map(|root| {
                let mut ms = read_chain(root.start, &fat, sector_size, data, sector_size)?;
                ms.truncate(root.size);
                Ok::<Vec<u8>, Error>(ms)
            })
            .transpose()?
            .unwrap_or_default();

        let mut entries = Vec::with_capacity(raw_entries.len());
        for re in raw_entries {
            let stream_data = if re.kind == EntryKind::Stream && re.size > 0 {
                let mut raw_stream = if re.size < mini_cutoff {
                    read_chain(re.start, &minifat, mini_sector_size, &ministream, 0)?
                } else {
                    read_chain(re.start, &fat, sector_size, data, sector_size)?
                };
                raw_stream.truncate(re.size);
                raw_stream
            } else {
                Vec::new()
            };
            entries.push(Entry { index: re.index, name: re.name, kind: re.kind, data: stream_data });
        }
        Ok(CompoundFile { sector_size, mini_sector_size, entries })
    }

    pub fn stream(&self, name: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|e| e.kind == EntryKind::Stream && e.name.eq_ignore_ascii_case(name))
            .map(|e| e.data.as_slice())
    }
}

/// High-level view of a Hard Truck 2 `.pl1` player profile.
#[derive(Debug, Clone)]
pub struct PlayerProfile {
    pub container: CompoundFile,
    pub version: Option<u32>,
    pub settings: Option<[u32; 2]>,
    pub devices: Vec<(String, String)>,
}

impl PlayerProfile {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let container = CompoundFile::parse(data)?;
        let version = container.stream("ver").and_then(|b| (b.len() >= 4).then(|| u32::from_le_bytes([b[0], b[1], b[2], b[3]])));
        let settings = container.stream("settings").and_then(|b| {
            (b.len() >= 8).then(|| [
                u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            ])
        });
        let mut devices = Vec::new();
        for e in &container.entries {
            if e.kind == EntryKind::Stream && e.name.starts_with("$dev_") {
                let end = e.data.iter().position(|&b| b == 0).unwrap_or(e.data.len());
                devices.push((e.name.clone(), cp1251_to_string(&e.data[..end])));
            }
        }
        Ok(PlayerProfile { container, version, settings, devices })
    }
}

/// Build a minimal valid CFBF container in memory (for tests).
#[cfg(test)]
fn build_test_cfbf(streams: &[(&str, &[u8])]) -> Vec<u8> {
    let sec = 512usize;
    let mut buf = vec![0u8; sec * 4]; // header + FAT(0) + DIR(1) + MiniStream(2)
    buf[..8].copy_from_slice(&CFBF_MAGIC);
    buf[24..26].copy_from_slice(&0x003eu16.to_le_bytes());
    buf[26..28].copy_from_slice(&0x0003u16.to_le_bytes());
    buf[28..30].copy_from_slice(&0xfffeu16.to_le_bytes());
    buf[30..32].copy_from_slice(&9u16.to_le_bytes()); // 512
    buf[32..34].copy_from_slice(&6u16.to_le_bytes()); // 64
    buf[44..48].copy_from_slice(&1u32.to_le_bytes()); // 1 FAT sector
    buf[48..52].copy_from_slice(&1u32.to_le_bytes()); // dir_start = 1
    buf[56..60].copy_from_slice(&4096u32.to_le_bytes()); // mini_cutoff
    buf[60..64].copy_from_slice(&ENDOFCHAIN.to_le_bytes()); // no minifat (we use cutoff=0 below)
    buf[56..60].copy_from_slice(&0u32.to_le_bytes()); // mini_cutoff = 0 => regular FAT
    buf[68..72].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    for i in 0..109 {
        let v = if i == 0 { 0u32 } else { FREESECT };
        buf[76 + i * 4..80 + i * 4].copy_from_slice(&v.to_le_bytes());
    }
    // FAT at sector 0 (offset 512)
    let mut fat = vec![FREESECT; 128];
    fat[0] = 0xffff_fffd; // FATSECT
    fat[1] = ENDOFCHAIN; // DIR
    let mut next_sec = 2u32;
    let write_dir = |buf: &mut [u8], idx: usize, name: &str, otype: u8, start: u32, size: u32| {
        let off = sec * 2 + idx * 128;
        let utf16: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        for (i, ch) in utf16.iter().enumerate() {
            buf[off + i * 2..off + i * 2 + 2].copy_from_slice(&ch.to_le_bytes());
        }
        buf[off + 64..off + 66].copy_from_slice(&((utf16.len() * 2) as u16).to_le_bytes());
        buf[off + 66] = otype;
        buf[off + 116..off + 120].copy_from_slice(&start.to_le_bytes());
        buf[off + 120..off + 124].copy_from_slice(&size.to_le_bytes());
    };
    write_dir(&mut buf, 0, "Root Entry", 5, ENDOFCHAIN, 0);
    for (i, (name, bytes)) in streams.iter().enumerate() {
        let s = next_sec;
        next_sec += 1;
        fat[s as usize] = ENDOFCHAIN;
        let target_len = sec * (s as usize + 2);
        if buf.len() < target_len {
            buf.resize(target_len, 0);
        }
        let off = sec * (s as usize + 1);
        buf[off..off + bytes.len()].copy_from_slice(bytes);
        write_dir(&mut buf, i + 1, name, 2, s, bytes.len() as u32);
    }
    for (i, v) in fat.iter().enumerate() {
        buf[sec + i * 4..sec + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_cfbf_profile() {
        let raw = build_test_cfbf(&[
            ("ver", &4u32.to_le_bytes()),
            ("settings", &[5, 0, 0, 0, 0, 0, 0, 0]),
            ("$dev_000", b"Keyboard\0"),
        ]);
        let prof = PlayerProfile::parse(&raw).unwrap();
        assert_eq!(prof.version, Some(4));
        assert_eq!(prof.settings, Some([5, 0]));
        assert_eq!(prof.devices, vec![("$dev_000".to_string(), "Keyboard".to_string())]);
    }

    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn parses_installed_pl1_profile() {
        let game = std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let data = std::fs::read(game.join("ВОДИТЕЛЬ.pl1")).unwrap();
        let prof = PlayerProfile::parse(&data).unwrap();
        assert_eq!(prof.version, Some(4));
        assert_eq!(prof.settings, Some([5, 0]));
        assert_eq!(prof.devices.len(), 1);
        assert_eq!(prof.devices[0].0, "$dev_000");
        assert_eq!(prof.devices[0].1, "Только клавиатура");
    }
}
