//! Reader for Hard Truck 2 player profile / save files (`.pl1`), stored as
//! Microsoft Compound File Binary (OLE2 / CFBF) containers.

use crate::sdte::cp1251_to_string;
use crate::{Error, Result};

const CFBF_MAGIC: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const FATSECT: u32 = 0xffff_fffd;
const ENDOFCHAIN: u32 = 0xffff_fffe;
const FREESECT: u32 = 0xffff_ffff;
const NOSTREAM: u32 = 0xffff_ffff;
const MINI_CUTOFF: usize = 4096;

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

    /// Replace an existing stream's bytes or append a new stream entry.
    pub fn set_stream(&mut self, name: &str, data: Vec<u8>) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.kind == EntryKind::Stream && e.name.eq_ignore_ascii_case(name)) {
            e.data = data;
        } else {
            let index = self.entries.len();
            self.entries.push(Entry { index, name: name.to_string(), kind: EntryKind::Stream, data });
        }
    }

    /// Serialize this container to a standard CFBF v3 (512-byte sectors, 64-byte mini-sectors) byte buffer.
    pub fn encode(&self) -> Vec<u8> {
        const SEC: usize = 512;
        const MINI: usize = 64;

        // Gather non-root entries (preserving storages and streams).
        let children: Vec<&Entry> = self.entries.iter().filter(|e| e.kind != EntryKind::Root).collect();

        // Build balanced BST links over children sorted by CFBF key order (name length, then UTF-16 uppercase).
        let mut sorted: Vec<usize> = (0..children.len()).collect();
        sorted.sort_by(|&a, &b| {
            let ua: Vec<u16> = children[a].name.to_uppercase().encode_utf16().collect();
            let ub: Vec<u16> = children[b].name.to_uppercase().encode_utf16().collect();
            ua.len().cmp(&ub.len()).then_with(|| ua.cmp(&ub))
        });
        let mut left = vec![NOSTREAM; children.len()];
        let mut right = vec![NOSTREAM; children.len()];
        fn build_bst(slice: &[usize], left: &mut [u32], right: &mut [u32]) -> u32 {
            if slice.is_empty() {
                return NOSTREAM;
            }
            let mid = slice.len() / 2;
            let idx = slice[mid];
            left[idx] = build_bst(&slice[..mid], left, right);
            right[idx] = build_bst(&slice[mid + 1..], left, right);
            (idx + 1) as u32 // directory entry 0 is Root Entry
        }
        let root_child = build_bst(&sorted, &mut left, &mut right);

        // Allocate data sectors and mini-sectors.
        let mut sectors: Vec<[u8; SEC]> = Vec::new();
        let mut fat: Vec<u32> = Vec::new();
        let alloc_chain = |bytes: &[u8], sectors: &mut Vec<[u8; SEC]>, fat: &mut Vec<u32>| -> u32 {
            if bytes.is_empty() {
                return ENDOFCHAIN;
            }
            let first = sectors.len() as u32;
            let chunks = bytes.chunks(SEC);
            let n = chunks.len();
            for (i, ch) in chunks.enumerate() {
                let mut sec = [0u8; SEC];
                sec[..ch.len()].copy_from_slice(ch);
                let sid = sectors.len() as u32;
                sectors.push(sec);
                fat.push(if i + 1 < n { sid + 1 } else { ENDOFCHAIN });
            }
            first
        };

        let mut ministream: Vec<u8> = Vec::new();
        let mut minifat: Vec<u32> = Vec::new();
        let mut child_loc: Vec<(u32, u32)> = Vec::with_capacity(children.len());
        for e in &children {
            if e.kind != EntryKind::Stream || e.data.is_empty() {
                child_loc.push((0, 0));
            } else if e.data.len() < MINI_CUTOFF {
                let first_mini = (ministream.len() / MINI) as u32;
                let chunks = e.data.chunks(MINI);
                let n = chunks.len();
                for (i, ch) in chunks.enumerate() {
                    let mid = minifat.len() as u32;
                    ministream.extend_from_slice(ch);
                    let rem = MINI - ch.len();
                    if rem > 0 {
                        ministream.resize(ministream.len() + rem, 0);
                    }
                    minifat.push(if i + 1 < n { mid + 1 } else { ENDOFCHAIN });
                }
                child_loc.push((first_mini, e.data.len() as u32));
            } else {
                let first = alloc_chain(&e.data, &mut sectors, &mut fat);
                child_loc.push((first, e.data.len() as u32));
            }
        }

        // Store MiniStream and MiniFAT in regular sectors if non-empty.
        let (root_start, root_size) = if ministream.is_empty() {
            (ENDOFCHAIN, 0u32)
        } else {
            let s = alloc_chain(&ministream, &mut sectors, &mut fat);
            (s, ministream.len() as u32)
        };
        let (minifat_start, minifat_secs) = if minifat.is_empty() {
            (ENDOFCHAIN, 0u32)
        } else {
            let mut raw = Vec::with_capacity(minifat.len() * 4);
            for v in &minifat {
                raw.extend_from_slice(&v.to_le_bytes());
            }
            while raw.len() % SEC != 0 {
                raw.extend_from_slice(&FREESECT.to_le_bytes());
            }
            let nsecs = (raw.len() / SEC) as u32;
            let s = alloc_chain(&raw, &mut sectors, &mut fat);
            (s, nsecs)
        };

        // Build Directory stream (128 bytes per entry: Root + children).
        let total_entries = 1 + children.len();
        let dir_entries_padded = total_entries.div_ceil(4) * 4;
        let mut dir_bytes = vec![0u8; dir_entries_padded * 128];
        let write_entry = |dst: &mut [u8], name: &str, otype: u8, l: u32, r: u32, c: u32, start: u32, size: u32| {
            let utf16: Vec<u16> = name.encode_utf16().take(31).chain(std::iter::once(0)).collect();
            for (i, ch) in utf16.iter().enumerate() {
                dst[i * 2..i * 2 + 2].copy_from_slice(&ch.to_le_bytes());
            }
            dst[64..66].copy_from_slice(&((utf16.len() * 2) as u16).to_le_bytes());
            dst[66] = otype;
            dst[67] = 1; // black
            dst[68..72].copy_from_slice(&l.to_le_bytes());
            dst[72..76].copy_from_slice(&r.to_le_bytes());
            dst[76..80].copy_from_slice(&c.to_le_bytes());
            dst[116..120].copy_from_slice(&start.to_le_bytes());
            dst[120..124].copy_from_slice(&size.to_le_bytes());
        };
        write_entry(&mut dir_bytes[0..128], "Root Entry", 5, NOSTREAM, NOSTREAM, root_child, root_start, root_size);
        for (i, e) in children.iter().enumerate() {
            let otype = match e.kind {
                EntryKind::Storage => 1,
                EntryKind::Stream => 2,
                EntryKind::Root => 5,
            };
            let (st, sz) = child_loc[i];
            let off = (i + 1) * 128;
            write_entry(&mut dir_bytes[off..off + 128], &e.name, otype, left[i], right[i], NOSTREAM, st, sz);
        }
        let dir_start = alloc_chain(&dir_bytes, &mut sectors, &mut fat);

        // Allocate FAT sectors themselves (128 u32 entries per 512-byte sector).
        let mut fat_sector_ids = Vec::new();
        loop {
            let needed = (fat.len() + fat_sector_ids.len()).div_ceil(128).max(1);
            if fat_sector_ids.len() >= needed {
                break;
            }
            let sid = sectors.len() as u32;
            sectors.push([0u8; SEC]);
            fat.push(FATSECT);
            fat_sector_ids.push(sid);
        }
        while fat.len() < fat_sector_ids.len() * 128 {
            fat.push(FREESECT);
        }
        for (idx, &sid) in fat_sector_ids.iter().enumerate() {
            let sec = &mut sectors[sid as usize];
            for j in 0..128 {
                let v = fat[idx * 128 + j];
                sec[j * 4..j * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
        }

        // Write 512-byte CFBF header + all sectors.
        let mut out = vec![0u8; SEC * (1 + sectors.len())];
        out[..8].copy_from_slice(&CFBF_MAGIC);
        out[24..26].copy_from_slice(&0x003eu16.to_le_bytes()); // minor version
        out[26..28].copy_from_slice(&0x0003u16.to_le_bytes()); // major version 3
        out[28..30].copy_from_slice(&0xfffeu16.to_le_bytes()); // little-endian
        out[30..32].copy_from_slice(&9u16.to_le_bytes()); // sector shift 512
        out[32..34].copy_from_slice(&6u16.to_le_bytes()); // mini sector shift 64
        out[44..48].copy_from_slice(&(fat_sector_ids.len() as u32).to_le_bytes());
        out[48..52].copy_from_slice(&dir_start.to_le_bytes());
        out[56..60].copy_from_slice(&(MINI_CUTOFF as u32).to_le_bytes());
        out[60..64].copy_from_slice(&minifat_start.to_le_bytes());
        out[64..68].copy_from_slice(&minifat_secs.to_le_bytes());
        out[68..72].copy_from_slice(&ENDOFCHAIN.to_le_bytes()); // no extra DIFAT sectors
        out[72..76].copy_from_slice(&0u32.to_le_bytes());
        for i in 0..109 {
            let v = fat_sector_ids.get(i).copied().unwrap_or(FREESECT);
            out[76 + i * 4..80 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        for (i, sec) in sectors.iter().enumerate() {
            let off = SEC * (i + 1);
            out[off..off + SEC].copy_from_slice(sec);
        }
        out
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

    /// Encode this player profile back to a valid `.pl1` CFBF container.
    pub fn encode(&self) -> Vec<u8> {
        let mut c = self.container.clone();
        if let Some(v) = self.version {
            c.set_stream("ver", v.to_le_bytes().to_vec());
        }
        if let Some(s) = self.settings {
            let mut b = Vec::with_capacity(8);
            b.extend_from_slice(&s[0].to_le_bytes());
            b.extend_from_slice(&s[1].to_le_bytes());
            c.set_stream("settings", b);
        }
        c.encode()
    }

    /// Create a minimal fresh `.pl1` profile container (version 4).
    pub fn new_default() -> Self {
        let container = CompoundFile {
            sector_size: 512,
            mini_sector_size: 64,
            entries: vec![
                Entry { index: 0, name: "Root Entry".into(), kind: EntryKind::Root, data: Vec::new() },
                Entry { index: 1, name: "ver".into(), kind: EntryKind::Stream, data: 4u32.to_le_bytes().to_vec() },
                Entry { index: 2, name: "settings".into(), kind: EntryKind::Stream, data: [5u32, 0].iter().flat_map(|v| v.to_le_bytes()).collect() },
                Entry { index: 3, name: "listofgames".into(), kind: EntryKind::Storage, data: Vec::new() },
            ],
        };
        PlayerProfile { container, version: Some(4), settings: Some([5, 0]), devices: Vec::new() }
    }

    /// Read the `openht2_state` snapshot stream stored inside this `.pl1` container, if present.
    pub fn snapshot(&self) -> Option<GameSnapshot> {
        self.container.stream("openht2_state").and_then(GameSnapshot::decode_bytes)
    }

    /// Return encoded `.pl1` bytes containing all existing streams plus the updated `openht2_state` stream.
    pub fn with_snapshot(&self, snap: &GameSnapshot) -> Vec<u8> {
        let mut copy = self.clone();
        copy.container.set_stream("openht2_state", snap.encode_bytes());
        copy.encode()
    }
}

/// Compact runtime state snapshot stored as `openht2_state` inside a `.pl1` CFBF container.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameSnapshot {
    pub money: f64,
    pub odometer_m: f64,
    pub day_hour: f32,
    pub pos: [f32; 3],
    pub heading: f32,
    pub fuel_t: f32,
}

const SNAP_MAGIC: [u8; 4] = *b"HT2S";
const SNAP_VER: u32 = 1;

impl GameSnapshot {
    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(48);
        out.extend_from_slice(&SNAP_MAGIC);
        out.extend_from_slice(&SNAP_VER.to_le_bytes());
        out.extend_from_slice(&self.money.to_le_bytes());
        out.extend_from_slice(&self.odometer_m.to_le_bytes());
        out.extend_from_slice(&self.day_hour.to_le_bytes());
        for c in self.pos {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&self.heading.to_le_bytes());
        out.extend_from_slice(&self.fuel_t.to_le_bytes());
        out
    }

    pub fn decode_bytes(b: &[u8]) -> Option<Self> {
        if b.len() < 48 || b[..4] != SNAP_MAGIC {
            return None;
        }
        let ver = u32::from_le_bytes(b[4..8].try_into().ok()?);
        if ver != SNAP_VER {
            return None;
        }
        let f64_at = |o: usize| Some(f64::from_le_bytes(b[o..o + 8].try_into().ok()?));
        let f32_at = |o: usize| Some(f32::from_le_bytes(b[o..o + 4].try_into().ok()?));
        Some(GameSnapshot {
            money: f64_at(8)?,
            odometer_m: f64_at(16)?,
            day_hour: f32_at(24)?,
            pos: [f32_at(28)?, f32_at(32)?, f32_at(36)?],
            heading: f32_at(40)?,
            fuel_t: f32_at(44)?,
        })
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
    fn roundtrips_synthetic_cfbf_with_small_and_large_streams() {
        let large: Vec<u8> = (0..5000usize).map(|i| (i % 251) as u8).collect();
        let cf = CompoundFile {
            sector_size: 512,
            mini_sector_size: 64,
            entries: vec![
                Entry { index: 0, name: "Root Entry".into(), kind: EntryKind::Root, data: Vec::new() },
                Entry { index: 1, name: "ver".into(), kind: EntryKind::Stream, data: 4u32.to_le_bytes().to_vec() },
                Entry { index: 2, name: "settings".into(), kind: EntryKind::Stream, data: vec![5, 0, 0, 0, 1, 0, 0, 0] },
                Entry { index: 3, name: "listofgames".into(), kind: EntryKind::Storage, data: Vec::new() },
                Entry { index: 4, name: "big_blob".into(), kind: EntryKind::Stream, data: large.clone() },
            ],
        };
        let encoded = cf.encode();
        let decoded = CompoundFile::parse(&encoded).unwrap();
        assert_eq!(decoded.stream("ver"), Some(&4u32.to_le_bytes()[..]));
        assert_eq!(decoded.stream("settings"), Some(&[5, 0, 0, 0, 1, 0, 0, 0][..]));
        assert_eq!(decoded.stream("big_blob"), Some(large.as_slice()));
        assert!(decoded.entries.iter().any(|e| e.kind == EntryKind::Storage && e.name == "listofgames"));
    }

    #[test]
    fn roundtrips_game_snapshot_inside_pl1() {
        let base = PlayerProfile::new_default();
        let snap = GameSnapshot {
            money: 54321.5,
            odometer_m: 12345.6,
            day_hour: 19.5,
            pos: [-3012.0, -4629.0, 21.0],
            heading: -2.45,
            fuel_t: 0.72,
        };
        let bytes = base.with_snapshot(&snap);
        let parsed = PlayerProfile::parse(&bytes).unwrap();
        assert_eq!(parsed.version, Some(4));
        assert_eq!(parsed.snapshot(), Some(snap));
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

    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn roundtrips_installed_pl1_profile() {
        let game = std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let data = std::fs::read(game.join("ВОДИТЕЛЬ.pl1")).unwrap();
        let prof = PlayerProfile::parse(&data).unwrap();
        let encoded = prof.encode();
        let prof2 = PlayerProfile::parse(&encoded).unwrap();
        assert_eq!(prof2.version, prof.version);
        assert_eq!(prof2.settings, prof.settings);
        assert_eq!(prof2.devices, prof.devices);
        for e in &prof.container.entries {
            if e.kind == EntryKind::Stream {
                assert_eq!(prof2.container.stream(&e.name), Some(e.data.as_slice()), "stream {} mismatch", e.name);
            }
        }
    }
}
