//! Writes PNG pictures with up to 256 colours.

/// `px` holds one index into `pal` a pixel.
pub fn write(w: usize, h: usize, px: &[u8], pal: &[[u8; 3]]) -> Vec<u8> {
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        o.extend((data.len() as u32).to_be_bytes());
        let from = o.len();
        o.extend(kind);
        o.extend(data);
        let crc = !o[from..].iter().fold(!0u32, |c, &b| (0..8).fold(c ^ b as u32, |c, _| (c >> 1) ^ (0xEDB8_8320 * (c & 1))));
        o.extend(crc.to_be_bytes());
    };
    let mut head = [(w as u32).to_be_bytes(), (h as u32).to_be_bytes()].concat();
    head.extend([8, 3, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"PLTE", &pal.concat());
    let raw: Vec<u8> = px.chunks(w).flat_map(|r| std::iter::once(0).chain(r.iter().copied())).collect();
    chunk(b"IDAT", &zlib(&raw));
    chunk(b"IEND", &[]);
    o
}

/// Deflate with the fixed codes, matching the last place the same four bytes were seen.
pub fn zlib(d: &[u8]) -> Vec<u8> {
    let mut seen = vec![usize::MAX; 1 << 15];
    let hash = |i: usize| (u32::from_le_bytes(d[i..i + 4].try_into().unwrap()).wrapping_mul(0x9E37_79B1) >> 17) as usize;
    let mut o = vec![0x78, 1];
    let (mut hold, mut n) = (0u64, 0u32);
    let mut put = |v: u32, len: u32, o: &mut Vec<u8>| {
        hold |= (v as u64) << n;
        n += len;
        while n >= 8 {
            o.push(hold as u8);
            hold >>= 8;
            n -= 8;
        }
    };
    let code = |s: u32| match s {
        0..144 => (0x30 + s, 8),
        144..256 => (0x190 + s - 144, 9),
        256..280 => (s - 256, 7),
        _ => (0xC0 + s - 280, 8),
    };
    let rev = |(v, len): (u32, u32)| (v.reverse_bits() >> (32 - len), len);
    put(3, 3, &mut o);
    let mut i = 0;
    while i < d.len() {
        let (mut len, mut back) = (0, 0);
        if i + 4 <= d.len() {
            let from = std::mem::replace(&mut seen[hash(i)], i);
            if from != usize::MAX && i - from <= 32768 {
                back = i - from;
                len = d[i..].iter().zip(&d[from..]).take(258).take_while(|x| x.0 == x.1).count();
            }
        }
        if len < 4 {
            let (v, l) = rev(code(d[i] as u32));
            put(v, l, &mut o);
            i += 1;
            continue;
        }
        // Lengths and distances come as a power of two, a few steps in it and extra bits.
        let (s, extra, bits) = if len == 258 {
            (285, 0, 0)
        } else if len < 11 {
            (254 + len as u32, 0, 0)
        } else {
            let v = len as u32 - 3;
            let e = v.ilog2() - 2;
            (257 + 4 * (e + 1) + (v >> e) - 4, v & ((1 << e) - 1), e)
        };
        let (v, l) = rev(code(s));
        put(v, l, &mut o);
        put(extra, bits, &mut o);
        let v = back as u32 - 1;
        let (s, extra, bits) = if v < 4 {
            (v, 0, 0)
        } else {
            let e = v.ilog2() - 1;
            (2 * (e + 1) + (v >> e) - 2, v & ((1 << e) - 1), e)
        };
        put(s.reverse_bits() >> 27, 5, &mut o);
        put(extra, bits, &mut o);
        // Remember a few places inside the match too.
        (i + 1..(i + len).min(d.len().saturating_sub(3))).step_by(3).for_each(|k| seen[hash(k)] = k);
        i += len;
    }
    put(0, 7, &mut o);
    put(0, 7, &mut o);
    let (a, b) = d.iter().fold((1u32, 0u32), |(a, b), &x| {
        let a = (a + x as u32) % 65521;
        (a, (a + b) % 65521)
    });
    o.extend((b << 16 | a).to_be_bytes());
    o
}
