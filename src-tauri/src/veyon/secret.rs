// AuthKeys 私钥的本地加密存储：Windows DPAPI 加密后落盘，明文仅存在于主进程内存。
// 严禁将私钥写入日志或下发渲染层。
use std::fs;
use std::path::PathBuf;

use tauri::AppHandle;

use crate::error::AppError;
use crate::paths::data_dir;

use super::VeyonAuthKey;

const KEY_FILE: &str = "veyon_authkey.dpapi";

fn file_path(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(data_dir(app)?.join(KEY_FILE))
}

pub fn exists(app: &AppHandle) -> bool {
    file_path(app).map(|p| p.is_file()).unwrap_or(false)
}

pub fn save(app: &AppHandle, key: &VeyonAuthKey) -> Result<(), AppError> {
    if key.keyname.trim().is_empty() {
        return Err(AppError::Invalid("密钥名称不能为空".into()));
    }
    if key.private_key_pem.trim().is_empty() {
        return Err(AppError::Invalid("私钥不能为空".into()));
    }
    let plain = serde_json::to_vec(key).map_err(|e| AppError::Crypto(e.to_string()))?;
    let encrypted = dpapi::protect(&plain)?;
    fs::write(file_path(app)?, encrypted)
        .map_err(|e| AppError::Crypto(format!("写入密钥文件失败: {e}")))
}

pub fn load(app: &AppHandle) -> Result<Option<VeyonAuthKey>, AppError> {
    let path = file_path(app)?;
    if !path.is_file() {
        return Ok(None);
    }
    let encrypted =
        fs::read(&path).map_err(|e| AppError::Crypto(format!("读取密钥文件失败: {e}")))?;
    let plain = dpapi::unprotect(&encrypted)?;
    let key = serde_json::from_slice::<VeyonAuthKey>(&plain)
        .map_err(|e| AppError::Crypto(format!("解析密钥失败: {e}")))?;
    Ok(Some(key))
}

pub fn clear(app: &AppHandle) -> Result<(), AppError> {
    let path = file_path(app)?;
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| AppError::Crypto(format!("删除密钥文件失败: {e}")))?;
    }
    Ok(())
}

/// Windows DPAPI 封装：与当前用户/机器绑定，无需自管主密钥
mod dpapi {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
    };

    use crate::error::AppError;

    // 禁止弹出 UI 提示（后台服务/桌面应用均适用）
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    fn input_blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        }
    }

    /// 取出输出 blob 内容并释放 DPAPI 分配的缓冲区
    unsafe fn take_output(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() || out.cbData == 0 {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as *mut c_void);
        bytes
    }

    fn empty_blob() -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        }
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, AppError> {
        unsafe {
            let input = input_blob(plain);
            let mut out = empty_blob();
            let ok = CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            );
            if ok == 0 {
                return Err(AppError::Crypto("DPAPI 加密失败".into()));
            }
            Ok(take_output(out))
        }
    }

    pub fn unprotect(encrypted: &[u8]) -> Result<Vec<u8>, AppError> {
        unsafe {
            let input = input_blob(encrypted);
            let mut out = empty_blob();
            let ok = CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            );
            if ok == 0 {
                return Err(AppError::Crypto(
                    "DPAPI 解密失败（密钥文件可能由其他用户加密）".into(),
                ));
            }
            Ok(take_output(out))
        }
    }
}
