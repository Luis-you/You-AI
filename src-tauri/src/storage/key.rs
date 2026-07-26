use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

use std::fs;
use std::path::Path;

/// 额外熵把 DPAPI blob 绑定到本应用的密钥用途，防止其他进程的 DPAPI 数据被误用。
const KEY_ENTROPY: &[u8] = b"you-ai.sqlcipher.database-key.v1";
const RAW_KEY_BYTES: usize = 32;

/// 读取或创建数据库密钥，返回 64 位十六进制字符串（SQLCipher raw key）。
/// 明文密钥只存在于进程内存；磁盘上只保留经当前 Windows 用户 DPAPI 包装的 blob。
pub(crate) fn load_or_create_key(wrapped_key_path: &Path) -> Result<String, String> {
    if wrapped_key_path.exists() {
        let wrapped = fs::read(wrapped_key_path)
            .map_err(|error| format!("无法读取数据库密钥文件：{error}"))?;
        let key = dpapi_unprotect(&wrapped)?;
        if key.len() != RAW_KEY_BYTES {
            return Err("数据库密钥文件内容无效，长度不符合预期。".to_string());
        }
        return Ok(hex_encode(&key));
    }

    let mut key = [0u8; RAW_KEY_BYTES];
    getrandom::fill(&mut key).map_err(|error| format!("无法生成随机数据库密钥：{error}"))?;
    let wrapped = dpapi_protect(&key)?;

    let temp_path = wrapped_key_path.with_extension("tmp");
    fs::write(&temp_path, &wrapped).map_err(|error| format!("无法写入数据库密钥文件：{error}"))?;
    fs::rename(&temp_path, wrapped_key_path)
        .map_err(|error| format!("无法保存数据库密钥文件：{error}"))?;

    Ok(hex_encode(&key))
}

fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let input = blob(plaintext);
    let entropy = blob(KEY_ENTROPY);
    let mut output = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|error| format!("DPAPI 包装数据库密钥失败：{error}"))?;
        Ok(take_blob(output))
    }
}

fn dpapi_unprotect(wrapped: &[u8]) -> Result<Vec<u8>, String> {
    let input = blob(wrapped);
    let entropy = blob(KEY_ENTROPY);
    let mut output = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|error| {
            format!("DPAPI 解封数据库密钥失败（密钥属于当前 Windows 用户）：{error}")
        })?;
        Ok(take_blob(output))
    }
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    }
}

/// 拷贝 DPAPI 输出并释放其 LocalAlloc 缓冲。
unsafe fn take_blob(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(output.pbData as *mut _)));
    bytes
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_preserves_key() {
        let plaintext = b"0123456789abcdef0123456789abcdef";
        let wrapped = dpapi_protect(plaintext).expect("wrap key");
        assert_ne!(wrapped.as_slice(), plaintext.as_slice());

        let unwrapped = dpapi_unprotect(&wrapped).expect("unwrap key");
        assert_eq!(unwrapped.as_slice(), plaintext.as_slice());
    }

    #[test]
    fn key_is_created_once_and_reloaded() {
        let dir = std::env::temp_dir().join(format!(
            "you-ai-key-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("you-ai.key.dpapi");

        let first = load_or_create_key(&path).expect("create key");
        let second = load_or_create_key(&path).expect("reload key");

        assert_eq!(first, second);
        assert_eq!(first.len(), RAW_KEY_BYTES * 2);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));

        let on_disk = fs::read(&path).expect("read wrapped key");
        assert!(!contains_bytes(&on_disk, first.as_bytes()));

        let _ = fs::remove_dir_all(&dir);
    }

    fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }
}
