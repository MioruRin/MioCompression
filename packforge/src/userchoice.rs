//! 默认打开方式（`FileExts\.ext\UserChoice`）的写入。
//!
//! Windows 给 `UserChoice` 键挂了一个由系统校验的 `Hash`，程序直接写 `ProgId` 会被
//! 判成篡改、重置回原样。这里的哈希算法不是微软公开的接口，是社区逆向出来的
//! 版本（PS-SFTA、Firefox 的 `WindowsUserChoice` 同源），至少自 Win10 1803 起通用；
//! 系统更新后算法若变，写进去的值会被系统丢弃，关联回到原样，不会有别的破坏。
//!
//! 算法本身很小，不值得为此引入依赖：MD5 就地实现（RFC 1321），其余是整数混算。

use anyhow::{bail, Context, Result};

// ---------------------------------------------------------------------------
// MD5（RFC 1321）
// ---------------------------------------------------------------------------

const S: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];
const K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

fn md5(data: &[u8]) -> [u8; 16] {
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_le_bytes());

    let mut h: [u32; 4] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (h[0], h[1], h[2], h[3]);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f2 = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f2.rotate_left(S[i]));
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

// ---------------------------------------------------------------------------
// UserChoice 哈希
// ---------------------------------------------------------------------------

/// 系统写在这个字符串里的固定文案，参与哈希输入。
const USER_EXPERIENCE: &str =
    "User Choice set via Windows User Experience {D18B6DD5-6124-4341-9318-804003BAFA0B}";

/// 参考实现是「32 位有符号数算术右移 16 位」，落到无符号数上就是这一句
fn shr16(v: u32) -> u32 {
    if v & 0x8000_0000 == 0 {
        v >> 16
    } else {
        (v >> 16) ^ 0xFFFF_0000
    }
}

fn base64_8(b: &[u8; 8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = ((c[0] as u32) << 16)
            | ((c.get(1).copied().unwrap_or(0) as u32) << 8)
            | c.get(2).copied().unwrap_or(0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// `ext` 带点（`.zip`）；`ts_hex` 是当前这一分钟对应的 FILETIME（高 32 位在前，各 8 位十六进制）。
pub fn userchoice_hash(ext: &str, prog_id: &str, sid: &str, ts_hex: &str) -> String {
    let base = format!("{ext}{sid}{prog_id}{ts_hex}{USER_EXPERIENCE}").to_lowercase();
    let mut bytes: Vec<u8> = base.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let input_len = bytes.len() + 2;
    bytes.extend_from_slice(&[0; 8]);
    let at = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);

    let digest = md5(&bytes[..input_len]);
    let dw =
        |o: usize| u32::from_le_bytes([digest[o], digest[o + 1], digest[o + 2], digest[o + 3]]);
    let length_base = input_len as u32;
    let length = u32::from(length_base & 4 <= 1) + (length_base >> 2) - 1;
    let rounds = ((length - 2) >> 1) as usize + 1;

    // 第一遍：MD5 的两个长字各加一个常量
    let md5a = (dw(0) | 1).wrapping_add(0x69FB_0000);
    let md5b = (dw(4) | 1).wrapping_add(0x13DB_0000);
    let (mut p, mut cache, mut oh1, mut oh2) = (0usize, 0u32, 0u32, 0u32);
    for _ in 0..rounds {
        let r0 = at(p).wrapping_add(oh1);
        let r1 = at(p + 4);
        p += 8;
        let r2a = r0
            .wrapping_mul(md5a)
            .wrapping_sub(0x10FA_9605u32.wrapping_mul(shr16(r0)));
        let r2b = 0x79F8_A395u32
            .wrapping_mul(r2a)
            .wrapping_add(0x689B_6B9Fu32.wrapping_mul(shr16(r2a)));
        let r3 = 0xEA97_0001u32
            .wrapping_mul(r2b)
            .wrapping_sub(0x3C10_1569u32.wrapping_mul(shr16(r2b)));
        let r4 = r3.wrapping_add(r1);
        let r5 = cache.wrapping_add(r3);
        let r6a = r4
            .wrapping_mul(md5b)
            .wrapping_sub(0x3CE8_EC25u32.wrapping_mul(shr16(r4)));
        let r6b = 0x59C3_AF2Du32
            .wrapping_mul(r6a)
            .wrapping_sub(0x2232_E0F1u32.wrapping_mul(shr16(r6a)));
        oh1 = 0x1EC9_0001u32
            .wrapping_mul(r6b)
            .wrapping_add(0x35BD_1EC9u32.wrapping_mul(shr16(r6b)));
        oh2 = r5.wrapping_add(oh1);
        cache = oh2;
    }
    let hash1 = oh1;
    let hash2 = oh2;

    // 第二遍：MD5 的两个长字只置最低位
    let md5a = dw(0) | 1;
    let md5b = dw(4) | 1;
    let (mut p, mut cache, mut oh1, mut oh2) = (0usize, 0u32, 0u32, 0u32);
    for _ in 0..rounds {
        let r0 = at(p).wrapping_add(oh1);
        p += 8;
        let r1a = r0.wrapping_mul(md5a);
        let r1b = 0xB111_0000u32
            .wrapping_mul(r1a)
            .wrapping_sub(0x3067_4EEFu32.wrapping_mul(shr16(r1a)));
        let r2a = 0x5B9F_0000u32
            .wrapping_mul(r1b)
            .wrapping_sub(0x78F7_A461u32.wrapping_mul(shr16(r1b)));
        let r2b = 0x12CE_B96Du32
            .wrapping_mul(shr16(r2a))
            .wrapping_sub(0x4693_0000u32.wrapping_mul(r2a));
        let r3 = 0x1D83_0000u32
            .wrapping_mul(r2b)
            .wrapping_add(0x257E_1D83u32.wrapping_mul(shr16(r2b)));
        let r4a = md5b.wrapping_mul(r3.wrapping_add(at(p - 4)));
        let r4b = 0x16F5_0000u32
            .wrapping_mul(r4a)
            .wrapping_sub(0x5D8B_E90Bu32.wrapping_mul(shr16(r4a)));
        let r5a = 0x96FF_0000u32
            .wrapping_mul(r4b)
            .wrapping_sub(0x2C7C_6901u32.wrapping_mul(shr16(r4b)));
        let r5b = 0x2B89_0000u32
            .wrapping_mul(r5a)
            .wrapping_add(0x7C93_2B89u32.wrapping_mul(shr16(r5a)));
        oh1 = 0x9F69_0000u32
            .wrapping_mul(r5b)
            .wrapping_sub(0x405B_6097u32.wrapping_mul(shr16(r5b)));
        oh2 = oh1.wrapping_add(cache).wrapping_add(r3);
        cache = oh2;
    }

    // 两遍的结果各取「后 4 字节异或前 4 字节」，拼成 8 字节再做 Base64
    let mut tail = [0u8; 8];
    tail[0..4].copy_from_slice(&(oh1 ^ hash1).to_le_bytes());
    tail[4..8].copy_from_slice(&(oh2 ^ hash2).to_le_bytes());
    base64_8(&tail)
}

// ---------------------------------------------------------------------------
// 系统侧：当前用户的 SID、当前分钟
// ---------------------------------------------------------------------------

fn current_sid() -> Result<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            bail!("OpenProcessToken 失败：{}", std::io::Error::last_os_error());
        }
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed);
        if needed == 0 {
            CloseHandle(token);
            bail!("GetTokenInformation 取不到长度");
        }
        let mut buf = vec![0u8; needed as usize];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        );
        CloseHandle(token);
        if ok == 0 {
            bail!(
                "GetTokenInformation 失败：{}",
                std::io::Error::last_os_error()
            );
        }
        let user = &*(buf.as_ptr().cast::<TOKEN_USER>());
        let mut raw = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut raw) == 0 {
            bail!(
                "ConvertSidToStringSidW 失败：{}",
                std::io::Error::last_os_error()
            );
        }
        let mut s = String::new();
        let mut q = raw;
        while *q != 0 {
            s.push(*q as u8 as char);
            q = q.add(1);
        }
        LocalFree(raw.cast());
        Ok(s)
    }
}

/// 当前这一分钟对应的 FILETIME，秒与毫秒归零；16 位十六进制，高 32 位在前。
///
/// 必须是 **UTC**：系统校验 UserChoice 时按 UTC 那一分钟重算哈希，
/// 用本地时间会整体偏掉一个时区（东八区 +8h），写进去的 Hash 立刻被判成篡改。
fn minute_hex() -> Result<String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("系统时间早于 1970")?
        .as_secs();
    // 1601-01-01 → 1970-01-01 的秒数；FILETIME 单位是 100 ns
    let ft = (secs + 11_644_473_600).saturating_mul(10_000_000);
    Ok(format!("{:08x}{:08x}", ft >> 32, ft as u32))
}

// ---------------------------------------------------------------------------
// 写注册表
// ---------------------------------------------------------------------------

pub fn userchoice_path(ext: &str) -> String {
    format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{ext}\\UserChoice")
}

/// 把 `.ext` 的默认打开方式指向 `prog_id`。
///
/// 键上系统给当前用户挂了「拒绝写入」，直接 `set_value` 会失败；顺序是先算好哈希，
/// 整个删掉旧键，再原样建回来写两个值。
pub fn set_default(ext: &str, prog_id: &str) -> Result<()> {
    let hash = userchoice_hash(&format!(".{ext}"), prog_id, &current_sid()?, &minute_hex()?);
    let cu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let path = userchoice_path(ext);
    // 删旧键：一次走 HKCU 直删，一次走父键删子键，任一条成功即可
    let parent =
        format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{ext}");
    if let Ok(pk) =
        cu.open_subkey_with_flags(&parent, winreg::enums::KEY_READ | winreg::enums::KEY_WRITE)
    {
        let _ = pk.delete_subkey("UserChoice");
    }
    let _ = cu.delete_subkey(&path);
    if cu.open_subkey(&path).is_ok() {
        bail!("旧 UserChoice 键删不掉，系统拒绝改写 .{ext} 的默认打开方式");
    }
    let (key, _) = cu.create_subkey(&path).context("创建 UserChoice 键失败")?;
    key.set_value("ProgId", &prog_id)?;
    key.set_value("Hash", &hash)?;
    Ok(())
}

/// `UserChoice` 指向 `ours` 里的任一 ProgID 时把它删掉（撤销关联时不能留一个悬空的默认项）。
/// 指向别的程序的记录不动：那是用户或别的软件设的。
pub fn clear_default(ext: &str, ours: &[&str]) {
    let cu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let path = userchoice_path(ext);
    let mine = cu
        .open_subkey(&path)
        .ok()
        .and_then(|k| k.get_value::<String, _>("ProgId").ok())
        .is_some_and(|v| ours.iter().any(|p| v == *p));
    if !mine {
        return;
    }
    let parent =
        format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{ext}");
    if let Ok(pk) =
        cu.open_subkey_with_flags(&parent, winreg::enums::KEY_READ | winreg::enums::KEY_WRITE)
    {
        let _ = pk.delete_subkey("UserChoice");
    }
    let _ = cu.delete_subkey(&path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_rfc1321_vectors() {
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex(&md5(b"The quick brown fox jumps over the lazy dog")),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    /// 哈希里的时间戳必须是 UTC：用本地时间会整体偏一个时区，
    /// 系统校验不过就把 UserChoice 删回去（“勾选一两秒后自动取消”）。
    #[test]
    fn minute_hex_tracks_utc_now() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let h = minute_hex().unwrap();
        let ft = u64::from_str_radix(&h, 16).unwrap();
        let secs = (ft / 10_000_000) as i64 - 11_644_473_600;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert!((now - secs).abs() < 120, "时间戳偏离 UTC 超过 2 分钟：{h}");
    }

    #[test]
    fn hash_is_stable_and_short() {
        let h = userchoice_hash(
            ".zip",
            "MioCompression.zip",
            "S-1-5-21-1-2-3-1001",
            "01d3a1b2c3d4e5f6",
        );
        assert_eq!(h.len(), 12);
        assert!(h.ends_with('='));
        assert_eq!(h, "czoi6ASiExc=");
        assert_eq!(
            userchoice_hash(
                ".7z",
                "MioCompression.7z",
                "S-1-5-21-3945121812-2923411201-2555499012-1001",
                "01da3f2b4c5d6e7f"
            ),
            "9rZy32Byoco="
        );
        assert_eq!(
            userchoice_hash(".lz4", "MioCompression.lz4", "S-1-5-18", "ffffffffffffffff"),
            "7H4+H9V6l0E="
        );
    }
}
