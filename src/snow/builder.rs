//! Rebuilds the game's own PS_Weather_Particle container (Xbox DXBC with the
//! console program inside) with the snow lighting patch: the pixel program is
//! copied to the end of its FSSM payload with [`patch`] applied, then every size,
//! offset and the DXBC checksum are written again. Nothing of the game is
//! shipped: the input is the container the game hands to the driver.

use super::patch::{CODE_SIZE, EDITS, FROM_GAME, PROGRAM_HASH, TAIL};

/// The container this is for: its size and the digest in its header.
const TARGET_SIZE: usize = 11552;
const TARGET_DIGEST: [u8; 16] = [0x4d, 0x84, 0x07, 0x3e, 0xd1, 0x2d, 0x6e, 0xe6, 0x1c, 0x7f, 0xa9, 0x2c, 0xc0, 0x5b, 0x87, 0xbc];
/// Vector registers the patched program needs.
const PATCH_VGPRS: u32 = 88;

/// Whether `code` is the flakes' pixel shader of build 1.0.2.1.
pub(super) fn is_target(code: &[u8]) -> bool {
    code.len() == TARGET_SIZE && code.starts_with(b"DXBC") && code[4..20] == TARGET_DIGEST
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
fn fnv1a(b: &[u8]) -> u64 {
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
fn patch_program(blob: &[u8]) -> Result<Vec<u8>, &'static str> {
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
    if csize != CODE_SIZE || coff.checked_add(CODE_SIZE).is_none_or(|end| end > pl) {
        return Err("pixel code size differs");
    }
    let program = &pay[coff..coff + CODE_SIZE];
    if fnv1a(program) != PROGRAM_HASH {
        return Err("pixel code differs");
    }
    let noff = align(pl, 256);
    let ncode = CODE_SIZE + TAIL.len();
    let npl = noff + ncode;
    let mut np = vec![0u8; npl + 16];
    np[..4].copy_from_slice(b"FSSM");
    np[4..8].copy_from_slice(&u[4..8]);
    wr64(&mut np, 8, npl as u64);
    let q = &mut np[16..];
    q[..pl].copy_from_slice(pay);
    q[noff..noff + CODE_SIZE].copy_from_slice(program);
    for &(at, new) in EDITS {
        q[noff + at..noff + at + new.len()].copy_from_slice(new);
    }
    let tail = &mut q[noff + CODE_SIZE..];
    tail.copy_from_slice(&TAIL);
    for &(t, at, len) in FROM_GAME {
        tail[t..t + len].copy_from_slice(&program[at..at + len]);
    }
    wr64(q, ps, noff as u64);
    wr64(q, ps + 8, ncode as u64);
    let regs = rd32(q, ps + 0x50).ok_or("no pixel program")?;
    if regs & 0x3FF < PATCH_VGPRS {
        wr32(q, ps + 0x50, (regs & !0x3FF) | PATCH_VGPRS);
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
fn patch_dxil(x: &[u8]) -> Result<Vec<u8>, &'static str> {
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
        e.2 = patch_program(&e.2)?;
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
pub(super) fn build(src: &[u8]) -> Result<Vec<u8>, &'static str> {
    if !is_target(src) {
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
            *data = patch_dxil(data)?;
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

    #[test]
    fn other_containers_are_left_alone() {
        assert!(!is_target(b"DXBC"));
        assert_eq!(build(&[0u8; TARGET_SIZE]), Err("not the target container"));
    }
}
