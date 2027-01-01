//! The little of the zip format a 3MF file needs: files stored as they are
//! (no compression), each with its CRC-32. Written from the published
//! format description (PKWARE APPNOTE), not from any zip library.

/// CRC-32 (IEEE 802.3, the one zip uses), bit by bit from a table made once.
pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        c = table[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// A zip of `files` (name, bytes), stored without compression.
pub fn stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    let u16le = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let u32le = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    // 1 January 2027, 00:00, in DOS time: a fixed date so the same model makes the same file.
    let (time, date) = (0u16, ((2027 - 1980) << 9 | 1 << 5 | 1) as u16);
    for (name, body) in files {
        let at = out.len() as u32;
        let crc = crc32(body);
        let (n, len) = (name.len() as u16, body.len() as u32);
        u32le(&mut out, 0x0403_4B50);
        for x in [20u16, 0, 0, time, date] {
            u16le(&mut out, x);
        }
        for x in [crc, len, len] {
            u32le(&mut out, x);
        }
        u16le(&mut out, n);
        u16le(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(body);

        u32le(&mut central, 0x0201_4B50);
        for x in [20u16, 20, 0, 0, time, date] {
            u16le(&mut central, x);
        }
        for x in [crc, len, len] {
            u32le(&mut central, x);
        }
        for x in [n, 0, 0, 0, 0] {
            u16le(&mut central, x);
        }
        u32le(&mut central, 0);
        u32le(&mut central, at);
        central.extend_from_slice(name.as_bytes());
    }
    let (cd_at, cd_len) = (out.len() as u32, central.len() as u32);
    out.extend_from_slice(&central);
    u32le(&mut out, 0x0605_4B50);
    for x in [0u16, 0, files.len() as u16, files.len() as u16] {
        u16le(&mut out, x);
    }
    u32le(&mut out, cd_len);
    u32le(&mut out, cd_at);
    u16le(&mut out, 0);
    out
}

/// The files of a zip made by [`stored`] (stored entries only), checked
/// against their CRC-32s.
pub fn read(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16at = |i: usize| zip.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or("cut short");
    let u32at = |i: usize| zip.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("cut short");
    let mut files = Vec::new();
    let mut i = 0;
    while u32at(i).ok() == Some(0x0403_4B50) {
        if u16at(i + 8)? != 0 {
            return Err("a compressed entry: only stored ones are read".into());
        }
        let crc = u32at(i + 14)?;
        let len = u32at(i + 18)? as usize;
        let (n, extra) = (u16at(i + 26)?, u16at(i + 28)?);
        let name = String::from_utf8(zip.get(i + 30..i + 30 + n).ok_or("cut short")?.to_vec()).map_err(|_| "a name that isn't UTF-8")?;
        let from = i + 30 + n + extra;
        let body = zip.get(from..from + len).ok_or("cut short")?.to_vec();
        if crc32(&body) != crc {
            return Err(format!("{name} doesn't match its CRC"));
        }
        files.push((name, body));
        i = from + len;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    #[test]
    fn crc_and_round_trip() {
        // The check value every CRC-32 description gives.
        assert_eq!(super::crc32(b"123456789"), 0xCBF4_3926);
        let z = super::stored(&[("a.txt", b"hello"), ("b/c.xml", b"<x/>")]);
        let back = super::read(&z).unwrap();
        assert_eq!(back, vec![("a.txt".to_string(), b"hello".to_vec()), ("b/c.xml".to_string(), b"<x/>".to_vec())]);
        assert_eq!(&z[z.len() - 22..z.len() - 18], &[0x50, 0x4B, 0x05, 0x06]);
    }
}
