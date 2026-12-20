//! OS Keychain + AES-256-GCM 零明文凭据保险箱。
//! - 所有 API Key（Cat API 受限子 Key、BYOK 模型密钥、公众号 AppSecret 等）均通过随机 96-bit Nonce + AAD 加密后落盘。
//! - 主密钥优先托管于操作系统原生凭据库（macOS Keychain `security`），不可用时退回 `0600` 独立本地密封密钥文件。
//! - WebView 前端永远只接收脱敏预览掩码（如 `nv_7fK2…9xQa`），绝不跨 IPC 暴露明文密钥。

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Key, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::RngCore;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{AppError, AppResult};

const KEYCHAIN_SERVICE: &str = "com.anning01.aimedia.vault.v2";
const KEYCHAIN_ACCOUNT: &str = "master-aes256-key";

#[derive(Clone)]
pub struct Vault {
    master_key: [u8; 32],
}

#[derive(Debug, Clone)]
pub struct SealedSecret {
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub preview: String,
}

impl Vault {
    /// 用于单元测试的内存临时保险箱（不触发系统 Keychain 弹窗）。
    pub fn ephemeral() -> Self {
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        Self { master_key: key }
    }

    pub fn from_raw_key(master_key: [u8; 32]) -> Self {
        Self { master_key }
    }

    /// 生产环境初始化：优先读写 macOS Keychain，其次使用 `0600` 权限独立本地密封密钥文件。
    pub fn load_or_init(app_data_dir: &Path, allow_os_keychain: bool) -> AppResult<Self> {
        fs::create_dir_all(app_data_dir)?;
        if allow_os_keychain {
            if let Some(key) = try_load_macos_keychain() {
                return Ok(Self { master_key: key });
            }
        }

        let seal_file = sealed_key_path(app_data_dir);
        if seal_file.is_file() {
            let encoded = fs::read_to_string(&seal_file)?;
            let raw = B64
                .decode(encoded.trim())
                .map_err(|_| AppError::Security("本地主密钥文件损坏，无法解码".into()))?;
            if raw.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&raw);
                if allow_os_keychain {
                    let _ = try_store_macos_keychain(&key);
                }
                return Ok(Self { master_key: key });
            }
        }

        let mut fresh = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut fresh);

        if allow_os_keychain && try_store_macos_keychain(&fresh) {
            return Ok(Self { master_key: fresh });
        }

        write_private_file(&seal_file, B64.encode(fresh).as_bytes())?;
        Ok(Self { master_key: fresh })
    }

    /// 使用 AES-256-GCM 加密敏感凭证，绑定 `aad_scope`（防止跨记录替换密文攻击）。
    pub fn seal(&self, aad_scope: &str, plaintext: &str) -> AppResult<SealedSecret> {
        let trimmed = plaintext.trim();
        if trimmed.is_empty() {
            return Err(AppError::Validation("密钥内容不能为空".into()));
        }
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.master_key));
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = cipher
            .encrypt(
                nonce,
                Payload {
                    msg: trimmed.as_bytes(),
                    aad: aad_scope.as_bytes(),
                },
            )
            .map_err(|_| AppError::Security("AES-256-GCM 加密失败".into()))?;

        Ok(SealedSecret {
            nonce_b64: B64.encode(nonce_bytes),
            ciphertext_b64: B64.encode(ciphertext),
            preview: mask_secret_preview(trimmed),
        })
    }

    /// 仅在 Rust 后端内部发起模型/平台请求前解密，绝不直接向前端返回返回值。
    pub fn open(&self, aad_scope: &str, nonce_b64: &str, ciphertext_b64: &str) -> AppResult<String> {
        let nonce_raw = B64
            .decode(nonce_b64.trim())
            .map_err(|_| AppError::Security("凭据 Nonce 解码失败".into()))?;
        if nonce_raw.len() != 12 {
            return Err(AppError::Security("凭据 Nonce 长度异常".into()));
        }
        let ciphertext = B64
            .decode(ciphertext_b64.trim())
            .map_err(|_| AppError::Security("凭据密文解码失败".into()))?;

        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.master_key));
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(&nonce_raw),
                Payload {
                    msg: &ciphertext,
                    aad: aad_scope.as_bytes(),
                },
            )
            .map_err(|_| AppError::Security("凭据校验或解密失败（AAD 不匹配或密钥已变更）".into()))?;

        String::from_utf8(plaintext)
            .map_err(|_| AppError::Security("解密后的凭据包含非法 UTF-8 字节".into()))
    }
}

pub fn mask_secret_preview(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 8 {
        return "••••••".to_string();
    }
    let head: String = chars[..6].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

fn sealed_key_path(dir: &Path) -> PathBuf {
    dir.join(".vault_master.key")
}

fn write_private_file(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let tmp = path.with_extension("tmp");
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        fs::write(&tmp, bytes)?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn try_load_macos_keychain() -> Option<[u8; 32]> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("/usr/bin/security")
            .args([
                "find-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let encoded = String::from_utf8(out.stdout).ok()?;
        let raw = B64.decode(encoded.trim()).ok()?;
        if raw.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            return Some(key);
        }
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT, Command::new("echo"));
        None
    }
}

fn try_store_macos_keychain(key: &[u8; 32]) -> bool {
    #[cfg(target_os = "macos")]
    {
        let encoded = B64.encode(key);
        Command::new("/usr/bin/security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
                &encoded,
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = key;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_and_open_roundtrip_and_aad_tamper_rejection() {
        let vault = Vault::ephemeral();
        let sealed = vault
            .seal("cat-api:primary", "nv_AbCdEfGhIjKlMnOpQrStUvWxYz123456")
            .expect("seal succeeds");
        assert!(sealed.preview.starts_with("nv_AbC…3456"));
        assert!(!sealed.ciphertext_b64.contains("nv_AbC"));

        let opened = vault
            .open("cat-api:primary", &sealed.nonce_b64, &sealed.ciphertext_b64)
            .expect("open succeeds");
        assert_eq!(opened, "nv_AbCdEfGhIjKlMnOpQrStUvWxYz123456");

        // AAD mismatch must fail (prevents cross-provider ciphertext swap)
        let wrong_aad = vault.open("byok:evil", &sealed.nonce_b64, &sealed.ciphertext_b64);
        assert!(wrong_aad.is_err());
    }
}
