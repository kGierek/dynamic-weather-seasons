//! Rebuilds one of the game's own pixel shader containers (Xbox DXBC with the
//! console program inside) with a [`Patch`]: the pixel program is copied to the
//! end of its FSSM payload with the patch applied, then every size, offset and
//! the DXBC checksum are written again. Nothing of the game is shipped: the
//! input is the container the game hands to the driver.

use super::patch::Patch;

/// Whether `code` is the shader of build 1.0.2.1 that `patch` is for.
pub(super) fn is_target(patch: &Patch, code: &[u8]) -> bool {
    code.len() == patch.size && code.starts_with(b"DXBC") && code[4..20] == patch.digest
}

fn rd32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn rd64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}
fn wr32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn wr64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}
fn align(n: usize, a: usize) -> usize {
    n.div_ceil(a) * a
}
/// FNV-1a, 64-bit.
pub(super) fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| (h ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3))
}

/// DXBC's checksum: MD5 rounds over everything after the checksum, with its
/// own way of padding the last block.
fn checksum(container: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11,
        16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501, 0x698098d8, 0x8b44f7af,
        0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa,
        0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8,
        0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244, 0x432aff97,
        0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
        0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let block = |st: &mut [u32; 4], blk: &[u8]| {
        let m: [u32; 16] = std::array::from_fn(|i| u32::from_le_bytes(blk[4 * i..4 * i + 4].try_into().unwrap()));
        let [mut a, mut b, mut c, mut d] = *st;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        for (s, v) in st.iter_mut().zip([a, b, c, d]) {
            *s = s.wrapping_add(v);
        }
    };
    let data = &container[20..];
    let n = data.len();
    let bits1 = (n * 8) as u32;
    let bits2 = (bits1 >> 2) | 1;
    let full = n - n % 64;
    let left = &data[full..];
    let mut st = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    for blk in data[..full].chunks(64) {
        block(&mut st, blk);
    }
    let mut blk = [0u8; 64];
    if left.len() >= 56 {
        blk[..left.len()].copy_from_slice(left);
        blk[left.len()] = 0x80;
        block(&mut st, &blk);
        blk = [0; 64];
        wr32(&mut blk, 0, bits1);
        wr32(&mut blk, 60, bits2);
    } else {
        wr32(&mut blk, 0, bits1);
        blk[4..4 + left.len()].copy_from_slice(left);
        blk[4 + left.len()] = 0x80;
        wr32(&mut blk, 60, bits2);
    }
    block(&mut st, &blk);
    let mut out = [0u8; 16];
    for (i, v) in st.iter().enumerate() {
        wr32(&mut out, 4 * i, *v);
    }
    out
}

/// The XBCH blob (the compressed FSSM program set) with the patch in.
fn patch_program(patch: &Patch, blob: &[u8]) -> Result<Vec<u8>, &'static str> {
    if blob.len() < 24 || &blob[..4] != b"XBCH" || rd32(blob, 4) != Some(3) {
        return Err("bad XBCH");
    }
    let csz = rd64(blob, 8).ok_or("bad XBCH")? as usize;
    let usz = rd64(blob, 16).ok_or("bad XBCH")? as usize;
    if csz > blob.len() - 24 || !(16..=16 << 20).contains(&usz) {
        return Err("bad XBCH sizes");
    }
    let u = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&blob[24..24 + csz], usz).map_err(|_| "inflate failed")?;
    if u.len() != usz || &u[..4] != b"FSSM" || rd64(&u, 8) != Some((usz - 16) as u64) {
        return Err("bad FSSM");
    }
    let pay = &u[16..];
    let pl = pay.len();
    let ps = rd64(pay, 0x30).ok_or("no pixel program")?;
    if ps == 0xDEAD_BEEF_DEAD_BEEF || ps > (pl as u64).saturating_sub(0x54) {
        return Err("no pixel program");
    }
    let ps = ps as usize;
    let coff = rd64(pay, ps).ok_or("no pixel program")? as usize;
    let csize = rd64(pay, ps + 8).ok_or("no pixel program")? as usize;
    if csize != patch.code_size || coff.checked_add(csize).is_none_or(|end| end > pl) {
        return Err("pixel code size differs");
    }
    let program = &pay[coff..coff + csize];
    if fnv1a(program) != patch.hash {
        return Err("pixel code differs");
    }
    let noff = align(pl, 256);
    let ncode = csize + patch.tail.len();
    let npl = noff + ncode;
    let mut np = vec![0u8; npl + 16];
    np[..4].copy_from_slice(b"FSSM");
    np[4..8].copy_from_slice(&u[4..8]);
    wr64(&mut np, 8, npl as u64);
    let q = &mut np[16..];
    q[..pl].copy_from_slice(pay);
    q[noff..noff + csize].copy_from_slice(program);
    for &(at, new) in patch.edits {
        q[noff + at..noff + at + new.len()].copy_from_slice(new);
    }
    let tail = &mut q[noff + csize..];
    tail.copy_from_slice(patch.tail);
    for &(t, at, len) in patch.from_game {
        tail[t..t + len].copy_from_slice(&program[at..at + len]);
    }
    wr64(q, ps, noff as u64);
    wr64(q, ps + 8, ncode as u64);
    let regs = rd32(q, ps + 0x50).ok_or("no pixel program")?;
    if regs & 0x3FF < patch.vgprs {
        wr32(q, ps + 0x50, (regs & !0x3FF) | patch.vgprs);
    }
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&np, 9);
    let mut out = Vec::with_capacity(24 + z.len());
    out.extend_from_slice(b"XBCH");
    out.extend_from_slice(&3u32.to_le_bytes());
    out.extend_from_slice(&(z.len() as u64).to_le_bytes());
    out.extend_from_slice(&(np.len() as u64).to_le_bytes());
    out.extend_from_slice(&z);
    Ok(out)
}

/// The DXIL part with its native program patched and its blobs laid out again.
fn patch_dxil(patch: &Patch, x: &[u8]) -> Result<Vec<u8>, &'static str> {
    if x.len() < 0x24 || &x[0x18..0x1c] != b"XDAT" {
        return Err("no XDAT");
    }
    let cnt = rd32(x, 0x1c).ok_or("bad XDAT")? as usize;
    if cnt == 0 || cnt > 16 || 0x24 + 12 * cnt > x.len() {
        return Err("bad XDAT");
    }
    // (kind, offset, blob)
    let mut ents = Vec::with_capacity(cnt);
    for i in 0..cnt {
        let kind = rd32(x, 0x24 + 12 * i).ok_or("bad XDAT")?;
        let off = rd32(x, 0x28 + 12 * i).ok_or("bad XDAT")? as usize;
        let size = rd32(x, 0x2c + 12 * i).ok_or("bad XDAT")? as usize;
        let blob = x.get(off..off + size).ok_or("XDAT entry out of bounds")?.to_vec();
        ents.push((kind, off, blob));
    }
    let first = ents.iter().map(|e| e.1).min().ok_or("bad XDAT")?;
    let bit_abs = 8 + rd32(x, 0x10).ok_or("bad XDAT")? as usize;
    let (bit_owner, bit_rel) = ents
        .iter()
        .enumerate()
        .rev()
        .find(|(_, e)| bit_abs >= e.1 && bit_abs < e.1 + e.2.len())
        .map(|(i, e)| (i, bit_abs - e.1))
        .ok_or("bitcode not inside a blob")?;
    let mut done = false;
    for e in ents.iter_mut().filter(|e| e.0 == 0x0d) {
        e.2 = patch_program(patch, &e.2)?;
        done = true;
    }
    if !done {
        return Err("no native program blob");
    }
    // The blobs again in their old order, 4-aligned.
    let mut order: Vec<usize> = (0..ents.len()).collect();
    order.sort_by_key(|&i| ents[i].1);
    let mut nx = x[..first].to_vec();
    for &i in &order {
        nx.resize(align(nx.len(), 4), 0);
        ents[i].1 = nx.len();
        nx.extend_from_slice(&ents[i].2);
    }
    nx.resize(align(nx.len(), 4), 0);
    for (i, e) in ents.iter().enumerate() {
        wr32(&mut nx, 0x24 + 12 * i, e.0);
        wr32(&mut nx, 0x28 + 12 * i, e.1 as u32);
        wr32(&mut nx, 0x2c + 12 * i, e.2.len() as u32);
    }
    let words = (nx.len() / 4) as u32;
    wr32(&mut nx, 0x4, words);
    wr32(&mut nx, 0x10, (ents[bit_owner].1 + bit_rel - 8) as u32);
    Ok(nx)
}

/// The patched container for the game's own `src`.
pub(super) fn build(patch: &Patch, src: &[u8]) -> Result<Vec<u8>, &'static str> {
    if !is_target(patch, src) {
        return Err("not the target container");
    }
    let total = rd32(src, 24).ok_or("bad DXBC header")? as usize;
    let n = rd32(src, 28).ok_or("bad DXBC header")? as usize;
    if total != src.len() || n == 0 || n > 16 {
        return Err("bad DXBC header");
    }
    let mut parts = Vec::with_capacity(n);
    for i in 0..n {
        let o = rd32(src, 32 + 4 * i).ok_or("part out of bounds")? as usize;
        let len = rd32(src, o + 4).ok_or("part out of bounds")? as usize;
        let data = src.get(o + 8..o + 8 + len).ok_or("part out of bounds")?.to_vec();
        parts.push((<[u8; 4]>::try_from(&src[o..o + 4]).unwrap(), data));
    }
    let mut found = false;
    for (tag, data) in &mut parts {
        if tag == b"HASH" && data.len() >= 20 {
            data[4..20].iter_mut().for_each(|b| *b ^= 0x5A);
        }
        if tag == b"DXIL" {
            *data = patch_dxil(patch, data)?;
            found = true;
        }
    }
    if !found {
        return Err("no DXIL part");
    }
    let total = 32 + 4 * n + parts.iter().map(|p| 8 + p.1.len()).sum::<usize>();
    let mut out = vec![0u8; total];
    out[..4].copy_from_slice(b"DXBC");
    out[20..24].copy_from_slice(&src[20..24]);
    wr32(&mut out, 24, total as u32);
    wr32(&mut out, 28, n as u32);
    let mut at = 32 + 4 * n;
    for (i, (tag, data)) in parts.iter().enumerate() {
        wr32(&mut out, 32 + 4 * i, at as u32);
        out[at..at + 4].copy_from_slice(tag);
        wr32(&mut out, at + 4, data.len() as u32);
        out[at + 8..at + 8 + data.len()].copy_from_slice(data);
        at += 8 + data.len();
    }
    let sum = checksum(&out);
    out[4..20].copy_from_slice(&sum);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::patch::{FAR_FIELDS, FAR_FIELDS_BURN, FAR_GRASS, FLAKES, SNOW_PASS};
    use super::*;

    #[test]
    fn checksum_matches_the_header_of_a_real_container() {
        // Any DXBC container carries its own checksum: build one and check it.
        let mut c = vec![0u8; 32 + 4 + 8 + 100];
        c[..4].copy_from_slice(b"DXBC");
        let total = c.len() as u32;
        wr32(&mut c, 24, total);
        wr32(&mut c, 28, 1);
        wr32(&mut c, 32, 36);
        c[36..40].copy_from_slice(b"TEST");
        wr32(&mut c, 40, 100);
        for (i, b) in c[44..].iter_mut().enumerate() {
            *b = i as u8;
        }
        // Stable: the same bytes give the same sum, a change gives another.
        let a = checksum(&c);
        c[50] ^= 1;
        assert_ne!(a, checksum(&c));
    }

    /// Every jump goes to a part of the tail and every part back behind its jump, with what
    /// the jump moved aside. None is among the exports, where the program's last part begins:
    /// the driver writes them anew for the targets' formats, over a jump as well. Two of the flakes'
    /// go on further behind, and back from there. And two of the snow pass' are no jumps: it reads all of the
    /// ground's colour along with the material's number, which it alone had read, and has that from elsewhere then.
    #[test]
    fn the_jumps_meet() {
        let far = [(&FAR_GRASS, 0x670), (&FAR_FIELDS, 0x1088), (&FAR_FIELDS_BURN, 0x10FC)];
        for (p, exports) in [(&FLAKES, 0x21F4), (&SNOW_PASS, 0x143C)].into_iter().chain(far) {
            assert!(p.edits.iter().all(|e| e.0 + e.1.len() <= exports));
            let to = |at: usize, b: &[u8]| {
                let w = u32::from_le_bytes(b[..4].try_into().unwrap());
                (w >> 16 == 0xBF82).then(|| (at as i64 + 4 + i64::from(w as u16 as i16) * 4) as usize)
            };
            let mut parts: Vec<(usize, usize)> = Vec::new();
            let others: Vec<usize> = p.edits.iter().filter(|e| to(e.0, e.1).is_none()).map(|e| e.0).collect();
            assert_eq!(others, if p.hash == SNOW_PASS.hash { vec![0xA4, 0x12C] } else { vec![] });
            for &(at, b) in p.edits.iter().filter(|e| !others.contains(&e.0)) {
                parts.push((to(at, b).unwrap() - p.code_size, at + b.len()));
                assert!(b[4..].chunks(4).all(|w| w == [0, 0, 0x80, 0xBF]));
            }
            parts.sort();
            for (i, &(from, back)) in parts.iter().enumerate() {
                let end = parts.get(i + 1).map_or(if p.hash == FLAKES.hash { KINDS } else if p.hash == SNOW_PASS.hash { SOLES } else { p.tail.len() }, |n| n.0);
                let goes = |end: usize| to(p.code_size + end - 4, &p.tail[end - 4..]);
                let on = BLOOD.iter().position(|b| p.hash == FLAKES.hash && goes(end) == Some(p.code_size + b));
                assert_eq!(goes(on.map_or(end, |i| *BLOOD.get(i + 1).unwrap_or(&p.tail.len()))), Some(back));
                let moved = p.from_game.iter().find(|m| (from..end).contains(&m.0)).expect("moved");
                assert!(p.edits.iter().any(|e| e.0 == moved.1 && e.1.len() >= moved.2 && e.0 + e.1.len() == back));
                assert!(p.tail[moved.0..moved.0 + moved.2].iter().all(|b| *b == 0));
            }
        }
    }

    /// Where the snow pass' tail reads the words of a print, once for each of the four that may lie on each other, and where
    /// it works out what of a car's snow goes first.
    const SOLES: usize = 23132;
    const TOPS: usize = 23628;

    /// The numbers of a tyre's tread and of a groove are 64 times the blue (of 31) and the green (of 63). Each of the two is
    /// rounded by itself, in each of the four points about a pixel, before it is multiplied: 1984 times the blue would not be.
    #[test]
    fn the_numbers_of_tracks_are_rounded() {
        let words: Vec<u32> = SNOW_PASS.tail.chunks(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        assert!(!words.contains(&1984f32.to_bits()));
        // v_mul_f32 v, 31.0, v; v_rndne_f32 v, v; v_mul_f32 v, 64.0, v
        let one = |w: &[u32]| {
            let v = w[0] >> 17 & 255;
            let by = |of: f32| [8 << 25 | v << 17 | v << 9 | 255, of.to_bits()];
            w[..2] == by(31.0) && w[2] == 0x7E00_4700 | v << 17 | v | 256 && w[3..5] == by(64.0)
        };
        assert_eq!(words.windows(5).filter(|w| one(w)).count(), 8);
    }

    /// Each is led there and back behind what it was, and all four are the same but for their registers: none.
    #[test]
    fn a_prints_words_are_rounded() {
        let to = |at: usize| {
            let w = u32::from_le_bytes(SNOW_PASS.tail[at..at + 4].try_into().unwrap());
            (w >> 16 == 0xBF82).then(|| (at as i64 + 4 + i64::from(w as u16 as i16) * 4) as usize)
        };
        let long = (TOPS - SOLES) / 4;
        for part in (0..4).map(|n| SOLES + n * long) {
            let from: Vec<usize> = (0..SOLES).step_by(4).filter(|&at| to(at) == Some(part)).collect();
            assert_eq!((from.len(), to(part + long - 4)), (1, Some(from[0] + 48)));
            assert_eq!(SNOW_PASS.tail[part..part + long - 4], SNOW_PASS.tail[SOLES..SOLES + long - 4]);
            // Six colours: v_rndne_f32.
            assert_eq!(SNOW_PASS.tail[part..part + long].chunks_exact(4).filter(|w| w[3] == 0x7E && w[1] & 0xFE == 0x46).count(), 6);
        }
    }

    /// The part for what goes first is led to where the rule was before, and back behind that. What it takes of a record are
    /// the words behind the 16 others, and a record begins nine blocks after the one before it.
    #[test]
    fn what_goes_first_has_its_own_part() {
        let tail = SNOW_PASS.tail;
        let to = |at: usize| (at as i64 + 4 + i64::from(i16::from_le_bytes([tail[at], tail[at + 1]])) * 4) as usize;
        let from: Vec<usize> = (0..TOPS).step_by(4).filter(|&at| tail[at + 2..at + 4] == [0x82, 0xBF] && to(at) == TOPS).collect();
        assert_eq!((from.len(), to(tail.len() - 4)), (1, from[0] + 36));
        assert!(tail[from[0] + 4..from[0] + 36].chunks(4).all(|w| w == [0, 0, 0x80, 0xBF]));
        // v_add_nc_u32 v45, 29 (32, 33), v44: from the record's first point, four to a block; v_mul_u32_u24 v44, 36, v39.
        let adds: Vec<u8> = tail[TOPS..].chunks_exact(4).filter(|w| w[1..] == [0x58, 0x5A, 0x4A]).map(|w| w[0] - 0x80).collect();
        assert_eq!(adds, [29, 32, 33]);
        assert_eq!(tail.chunks_exact(4).filter(|w| *w == [0x80 + 36, 0x4E, 0x58, 0x16]).count(), 1);
    }

    /// Where the flakes' tail says for which kinds it is: two instructions of its first part lead there.
    const KINDS: usize = 184;

    /// Where its last two parts go on: how much of its colour a flake of blood loses, and what that
    /// leaves of it.
    const BLOOD: [usize; 2] = [204, 232];

    /// The flakes by day are what they were from the start: what was added since is only the glow's
    /// part at the end, which takes it as many times as the colour says, other kinds of snow, and
    /// the blood's, which leaves a white one as it is.
    #[test]
    fn the_flakes_by_day_are_as_ever() {
        let old: Vec<u8> = FLAKES.edits.iter().filter(|e| e.0 != 0xCE4).flat_map(|e| [&(e.0 as u32).to_le_bytes(), e.1].concat()).collect();
        // As it was: 0 for the hail, 1 for all else (v_xor_b32 v82, 4, v12; v_min_u32 v82, 1, v82).
        let mut was = FLAKES.tail[..172].to_vec();
        was[8..16].copy_from_slice(&[0x84, 0x18, 0xA4, 0x3A, 0x81, 0xA4, 0xA4, 0x26]);
        // And at its end straight back, not to the blood's.
        was[168..].copy_from_slice(&[0xA2, 0xFF, 0x82, 0xBF]);
        assert_eq!((fnv1a(&old), fnv1a(&was)), (0x9C56_70D7_02DE_E118, 0xC271_4771_D40A_666E));
        assert_eq!((FLAKES.edits.len(), &FLAKES.tail[172..176]), (9, &[0x55, 0x4B, 0xAA, 0x0E][..]));
        // There, and back behind the two: 0 for the hail and the kinds of snow (v_bfe_u32 v82, which,
        // v12, 1; v_xor_b32 v82, 1, v82).
        let part = &FLAKES.tail[KINDS..BLOOD[0]];
        assert_eq!((&FLAKES.tail[8..16], part.len()), (&[43, 0, 0x82, 0xBF, 0, 0, 0x80, 0xBF][..], 20));
        assert_eq!((&part[..8], &part[12..]), (&[0x52, 0, 0x48, 0xD5, 0xFF, 0x18, 0x06, 0x02][..], &[0x81, 0xA4, 0xA4, 0x3A, 0xD1, 0xFF, 0x82, 0xBF][..]));
        assert_eq!(part[8..12], [1, 4, 9, 10].iter().map(|k| 1u32 << k).sum::<u32>().to_le_bytes());
        // How far the colour's second number is below 0, from 0 to 1 (v_max_f32 v84, -v38, -v38 clamp):
        // 0 by 0 or more. The red is taken times 1 less two fifths of it, the others 1 less it.
        let (much, left) = (&FLAKES.tail[BLOOD[0]..BLOOD[1]], &FLAKES.tail[BLOOD[1]..]);
        assert_eq!(much[..8], [0x54, 0x80, 0x10, 0xD5, 0x26, 0x4D, 0x02, 0x60]);
        assert_eq!((&much[8..16], &much[16..20]), (&[0x56, 0, 0x4B, 0xD5, 0x54, 0xFF, 0xC9, 0x03][..], &(-0.4f32).to_le_bytes()[..]));
        assert_eq!((&much[20..24], much.len()), (&[0xF2, 0xA8, 0xA8, 0x08][..], 28));
        assert_eq!((&left[..12], left.len()), (&[0x56, 0x13, 0x12, 0x10, 0x54, 0x0F, 0x0E, 0x10, 0x54, 0x11, 0x10, 0x10][..], 16));
    }

    /// The outline of a sole lies 7 mm to its inner side, as the soles' own tests have it, for each of the four prints
    /// that may lie on each other (v_add_f32 v48, -0.007, v48). It was 40.5 m from 0.9.0 to 0.9.2: no print was drawn.
    #[test]
    fn a_sole_is_where_its_print_is() {
        const ADD: [u8; 4] = [0xFF, 0x60, 0x60, 0x06];
        let by: Vec<f32> = SNOW_PASS.tail.chunks_exact(4).zip(SNOW_PASS.tail[4..].chunks_exact(4))
            .filter(|(op, _)| *op == ADD)
            .map(|(_, by)| f32::from_le_bytes(by.try_into().unwrap()))
            .collect();
        assert_eq!(by, [3.0, -0.007, -0.007, -0.007, -0.007]);
    }

    /// How much a wheel dug out is read as the points say it: the first of 16 steps is 5 more than the block's height, the
    /// last one 20 (each point's v_fma_f32 v, v, 4.0, -2.25 clamp of a part of 64, half of that more). Of the four about
    /// a pixel.
    #[test]
    fn what_a_wheel_dug_is_read_as_it_is_told() {
        let of = |n: f32| ((n / 64.0 + 0.5) * 4.0 - 2.25).clamp(0.0, 1.0);
        assert_eq!([0.0, 4.0, 5.0, 12.0, 20.0, 31.0].map(of), [0.0, 0.0, 0.0625, 0.5, 1.0, 1.0]);
        let there = SNOW_PASS.tail.windows(12).step_by(4).filter(|w| w[1..4] == [0x80, 0x4B, 0xD5] && w[5..8] == [0xED, 0xFD, 0x03] && w[8..] == (-2.25f32).to_le_bytes());
        assert_eq!(there.count(), 4);
    }

    /// With a container of the game's in DWS_SHADER: rebuilds it, into DWS_SHADER_OUT.
    #[test]
    #[ignore = "needs a shader of the game"]
    fn a_real_container_is_rebuilt() {
        let src = std::fs::read(std::env::var("DWS_SHADER").unwrap()).unwrap();
        let p = [&FLAKES, &SNOW_PASS, &FAR_GRASS, &FAR_FIELDS, &FAR_FIELDS_BURN].into_iter().find(|p| is_target(p, &src)).expect("one of them");
        std::fs::write(std::env::var("DWS_SHADER_OUT").unwrap(), build(p, &src).unwrap()).unwrap();
    }

    #[test]
    fn other_containers_are_left_alone() {
        for p in [&FLAKES, &SNOW_PASS, &FAR_GRASS, &FAR_FIELDS, &FAR_FIELDS_BURN] {
            assert!(!is_target(p, b"DXBC"));
            assert_eq!(build(p, &vec![0u8; p.size]), Err("not the target container"));
        }
    }
}
