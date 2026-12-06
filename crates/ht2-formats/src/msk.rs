//! MS16 run-length masks (`0x5e94d0`, `0x5b8980`). Pixels retain their native
//! 16-bit colour; transparent runs contain no colour data.
use crate::{Error, Result};
pub struct Mask {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<Option<u16>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_runs_and_truncation() {
        let mut data = vec![0; 0x308];
        data[..8].copy_from_slice(b"MS16\x02\0\x01\0");
        for run in [0, 3, 128, 131, 1] {
            data.truncate(0x308);
            data.push(run);
            assert!(Mask::parse(&data).is_err());
        }
        data.truncate(0x308);
        data.extend_from_slice(&[129,1,0x34,0x12]);
        assert_eq!(Mask::parse(&data).unwrap().pixels, vec![None,Some(0x1234)]);
    }
}
impl Mask {
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.get(..4) != Some(b"MS16") { return Err(Error::Other("unsupported mask format".into())); }
        if data.len() < 0x308 { return Err(Error::Eof(data.len())); }
        let width = u16::from_le_bytes([data[4],data[5]]);
        let height = u16::from_le_bytes([data[6],data[7]]);
        let count = usize::from(width) * usize::from(height);
        if count == 0 || count > 16 * 1024 * 1024 { return Err(Error::Other("invalid mask dimensions".into())); }
        let mut pixels = Vec::with_capacity(count);
        let mut offset = 0x308;
        for _ in 0..height {
            let mut x = 0usize;
            while x < usize::from(width) {
                let control = *data.get(offset).ok_or(Error::Eof(offset))?;
                offset += 1;
                let n = usize::from(control & 127);
                if n == 0 || x + n > usize::from(width) { return Err(Error::Other("invalid mask run".into())); }
                if control & 128 != 0 { pixels.extend(std::iter::repeat_n(None,n)); }
                else {
                    let end = offset + n * 2;
                    for p in data.get(offset..end).ok_or(Error::Eof(offset))?.chunks_exact(2) {
                        pixels.push(Some(u16::from_le_bytes([p[0],p[1]])));
                    }
                    offset = end;
                }
                x += n;
            }
        }
        Ok(Self { width, height, pixels })
    }

    /// Decode either 16-bit `MS16` (RGB555/RGB565 by `family`) or 8-bit paletted `MASK` into RGBA8.
    pub fn parse_rgba(data: &[u8], family: u32) -> Result<(u16, u16, Vec<u8>)> {
        let magic = data.get(..4).ok_or(Error::Eof(0))?;
        if magic == b"MS16" {
            let m = Self::parse(data)?;
            let mut rgba = vec![0u8; usize::from(m.width) * usize::from(m.height) * 4];
            for (i, px) in m.pixels.into_iter().enumerate() {
                if let Some(v) = px {
                    let (r, g, b) = if family == 15 {
                        (((v >> 10) & 31) * 255 / 31, ((v >> 5) & 31) * 255 / 31, (v & 31) * 255 / 31)
                    } else {
                        (((v >> 11) & 31) * 255 / 31, ((v >> 5) & 63) * 255 / 63, (v & 31) * 255 / 31)
                    };
                    rgba[i * 4..i * 4 + 4].copy_from_slice(&[r as u8, g as u8, b as u8, 255]);
                }
            }
            return Ok((m.width, m.height, rgba));
        }
        if magic != b"MASK" {
            return Err(Error::Other("unsupported mask format".into()));
        }
        if data.len() < 0x308 {
            return Err(Error::Eof(data.len()));
        }
        let width = u16::from_le_bytes([data[4], data[5]]);
        let height = u16::from_le_bytes([data[6], data[7]]);
        let count = usize::from(width) * usize::from(height);
        if count == 0 || count > 16 * 1024 * 1024 {
            return Err(Error::Other("invalid mask dimensions".into()));
        }
        let pal = &data[8..0x308];
        let mut rgba = vec![0u8; count * 4];
        let mut offset = 0x308usize;
        for y in 0..usize::from(height) {
            let mut x = 0usize;
            while x < usize::from(width) {
                let control = *data.get(offset).ok_or(Error::Eof(offset))?;
                offset += 1;
                let n = usize::from(control & 127);
                if n == 0 || x + n > usize::from(width) {
                    return Err(Error::Other("invalid mask run".into()));
                }
                if control & 128 == 0 {
                    let end = offset + n;
                    let src = data.get(offset..end).ok_or(Error::Eof(offset))?;
                    for (k, &idx) in src.iter().enumerate() {
                        let pi = usize::from(idx) * 3;
                        let di = (y * usize::from(width) + x + k) * 4;
                        rgba[di..di + 4].copy_from_slice(&[pal[pi], pal[pi + 1], pal[pi + 2], 255]);
                    }
                    offset = end;
                }
                x += n;
            }
        }
        Ok((width, height, rgba))
    }
}
