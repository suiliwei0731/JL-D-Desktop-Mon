use chrono::{SecondsFormat, Utc};
use reqwest::Url;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

use crate::error::{ManagerError, ManagerResult};
use crate::models::{CosConfigInput, CosConfigView};

pub const DEFAULT_BUCKET: &str = "jl-d-1432296263";
pub const DEFAULT_REGION: &str = "ap-shanghai";
pub const DEFAULT_PREFIX: &str = "livemon";

pub(crate) struct ResolvedConfig {
    pub secret_id: String,
    pub secret_key: String,
    pub bucket: String,
    pub region: String,
    pub endpoint: Option<String>,
    pub object_prefix: String,
}

impl ResolvedConfig {
    pub fn host(&self) -> String {
        self.endpoint
            .clone()
            .unwrap_or_else(|| format!("{}.cos.{}.myqcloud.com", self.bucket, self.region))
    }

    pub fn public_view(&self) -> CosConfigView {
        CosConfigView {
            bucket: self.bucket.clone(),
            region: self.region.clone(),
            endpoint: self.endpoint.clone(),
            object_prefix: self.object_prefix.clone(),
            configured: true,
        }
    }
}

struct StoredConfig {
    legacy_secret_id: String,
    encrypted_secret_id: Option<Vec<u8>>,
    encrypted_secret_key: Vec<u8>,
    bucket: String,
    region: String,
    endpoint: Option<String>,
    object_prefix: String,
}

impl StoredConfig {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            legacy_secret_id: row.get(0)?,
            encrypted_secret_id: row.get(1)?,
            encrypted_secret_key: row.get(2)?,
            bucket: row.get(3)?,
            region: row.get(4)?,
            endpoint: row.get(5)?,
            object_prefix: row.get(6)?,
        })
    }
}

pub fn default_view() -> CosConfigView {
    CosConfigView {
        bucket: DEFAULT_BUCKET.to_owned(),
        region: DEFAULT_REGION.to_owned(),
        endpoint: None,
        object_prefix: DEFAULT_PREFIX.to_owned(),
        configured: false,
    }
}

pub fn public_config(connection: &Connection) -> ManagerResult<CosConfigView> {
    let Some(stored) = load_stored(connection)? else {
        return Ok(default_view());
    };
    Ok(CosConfigView {
        bucket: stored.bucket,
        region: stored.region,
        endpoint: stored.endpoint,
        object_prefix: stored.object_prefix,
        configured: true,
    })
}

pub(crate) fn resolve_input(
    connection: &Connection,
    input: CosConfigInput,
) -> ManagerResult<ResolvedConfig> {
    let existing = load_resolved(connection)?;
    resolve_with_existing(input, existing)
}

fn resolve_with_existing(
    input: CosConfigInput,
    existing: Option<ResolvedConfig>,
) -> ManagerResult<ResolvedConfig> {
    let bucket = validate_bucket(&input.bucket)?;
    let region = validate_region(&input.region)?;
    let endpoint = validate_endpoint(input.endpoint.as_deref(), &bucket)?;
    let object_prefix = validate_prefix(&input.object_prefix)?;
    let secret_id = input.secret_id.trim();
    let secret_key = input.secret_key.trim();
    let (secret_id, secret_key) = if secret_id.is_empty() && secret_key.is_empty() {
        let existing = existing.ok_or_else(|| {
            ManagerError::protocol("COS_CREDENTIALS_REQUIRED", "首次配置必须输入 COS 凭证")
        })?;
        (existing.secret_id, existing.secret_key)
    } else {
        validate_secret(secret_id, secret_key)?;
        (secret_id.to_owned(), secret_key.to_owned())
    };
    Ok(ResolvedConfig {
        secret_id,
        secret_key,
        bucket,
        region,
        endpoint,
        object_prefix,
    })
}

pub(crate) fn load_resolved(connection: &Connection) -> ManagerResult<Option<ResolvedConfig>> {
    let Some(stored) = load_stored(connection)? else {
        return Ok(None);
    };
    let secret_id = match stored.encrypted_secret_id {
        Some(encrypted) => String::from_utf8(dpapi::unprotect(&encrypted)?).map_err(|_| {
            ManagerError::protocol("COS_SECRET_DECRYPT", "COS SecretId 解密结果无效")
        })?,
        None => {
            // 兼容开发期旧配置：首次读取即迁移，之后不再保留明文 SecretId。
            let encrypted = dpapi::protect(stored.legacy_secret_id.as_bytes())?;
            connection.execute(
                "UPDATE cos_config SET secret_id = '', secret_id_dpapi = ?1 WHERE id = 1",
                [encrypted],
            )?;
            stored.legacy_secret_id
        }
    };
    let secret_key = dpapi::unprotect(&stored.encrypted_secret_key)?;
    let secret_key = String::from_utf8(secret_key)
        .map_err(|_| ManagerError::protocol("COS_SECRET_DECRYPT", "COS SecretKey 解密结果无效"))?;
    Ok(Some(ResolvedConfig {
        secret_id,
        secret_key,
        bucket: stored.bucket,
        region: stored.region,
        endpoint: stored.endpoint,
        object_prefix: stored.object_prefix,
    }))
}

fn load_stored(connection: &Connection) -> ManagerResult<Option<StoredConfig>> {
    Ok(connection
        .query_row(
            "SELECT secret_id, secret_id_dpapi, secret_key_dpapi, bucket, region, endpoint, object_prefix
             FROM cos_config WHERE id = 1",
            [],
            StoredConfig::from_row,
        )
        .optional()?)
}

pub(crate) fn save_resolved(
    transaction: &Transaction<'_>,
    config: &ResolvedConfig,
) -> ManagerResult<()> {
    let encrypted_id = dpapi::protect(config.secret_id.as_bytes())?;
    let encrypted_key = dpapi::protect(config.secret_key.as_bytes())?;
    transaction.execute(
        "INSERT INTO cos_config (
            id, secret_id, secret_id_dpapi, secret_key_dpapi,
            bucket, region, endpoint, object_prefix, updated_at
         ) VALUES (1, '', ?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
            secret_id = '',
            secret_id_dpapi = excluded.secret_id_dpapi,
            secret_key_dpapi = excluded.secret_key_dpapi,
            bucket = excluded.bucket,
            region = excluded.region,
            endpoint = excluded.endpoint,
            object_prefix = excluded.object_prefix,
            updated_at = excluded.updated_at",
        params![
            encrypted_id,
            encrypted_key,
            config.bucket,
            config.region,
            config.endpoint,
            config.object_prefix,
            Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        ],
    )?;
    Ok(())
}

pub fn join_key(prefix: &str, suffix: &str) -> String {
    if prefix.is_empty() {
        suffix.to_owned()
    } else {
        format!("{prefix}/{suffix}")
    }
}

fn validate_bucket(value: &str) -> ManagerResult<String> {
    let value = value.trim();
    if value.len() > 100
        || value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(ManagerError::protocol(
            "COS_INVALID_BUCKET",
            "COS bucket 只能包含小写字母、数字和连字符",
        ));
    }
    Ok(value.to_owned())
}

fn validate_region(value: &str) -> ManagerResult<String> {
    let value = value.trim();
    if value.len() > 50
        || value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(ManagerError::protocol(
            "COS_INVALID_REGION",
            "COS region 格式无效",
        ));
    }
    Ok(value.to_owned())
}

fn validate_endpoint(value: Option<&str>, bucket: &str) -> ManagerResult<Option<String>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let with_scheme = if value.contains("://") {
        value.to_owned()
    } else {
        format!("https://{value}")
    };
    let url = Url::parse(&with_scheme)
        .map_err(|_| ManagerError::protocol("COS_INVALID_ENDPOINT", "COS endpoint 格式无效"))?;
    let valid_path = url.path().is_empty() || url.path() == "/";
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let cos_suffix = host.strip_prefix(&format!("{bucket}.cos."));
    let valid_host = cos_suffix.is_some_and(|suffix| {
        let Some(region) = suffix.strip_suffix(".myqcloud.com") else {
            return false;
        };
        !region.is_empty()
            && region
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    });
    if url.scheme() != "https"
        || !valid_path
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !valid_host
    {
        return Err(ManagerError::protocol(
            "COS_INVALID_ENDPOINT",
            "endpoint 仅允许当前 bucket 的腾讯云 COS HTTPS 域名",
        ));
    }
    Ok(Some(host))
}

fn validate_prefix(value: &str) -> ManagerResult<String> {
    let value = value.trim().trim_matches('/');
    if value.len() > 200
        || value.split('/').any(|segment| {
            segment.is_empty()
                || segment == "."
                || segment == ".."
                || !segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        })
    {
        return Err(ManagerError::protocol(
            "COS_INVALID_PREFIX",
            "object_prefix 须为 1–200 字符的安全相对路径",
        ));
    }
    Ok(value.to_owned())
}

fn validate_secret(secret_id: &str, secret_key: &str) -> ManagerResult<()> {
    let valid_id = !secret_id.is_empty()
        && secret_id.len() <= 256
        && secret_id.bytes().all(|byte| byte.is_ascii_graphic());
    let valid_key = !secret_key.is_empty()
        && secret_key.len() <= 1024
        && secret_key.bytes().all(|byte| byte.is_ascii_graphic());
    if !valid_id || !valid_key {
        return Err(ManagerError::protocol(
            "COS_INVALID_CREDENTIALS",
            "COS SecretId 或 SecretKey 格式无效",
        ));
    }
    Ok(())
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
    };

    use crate::error::{ManagerError, ManagerResult};

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    fn input_blob(data: &[u8]) -> ManagerResult<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(data.len())
                .map_err(|_| ManagerError::protocol("COS_SECRET_TOO_LONG", "COS 密钥过长"))?,
            pbData: data.as_ptr() as *mut u8,
        })
    }

    fn empty_blob() -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        }
    }

    unsafe fn take_output(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() || out.cbData == 0 {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as *mut c_void);
        bytes
    }

    pub fn protect(plain: &[u8]) -> ManagerResult<Vec<u8>> {
        unsafe {
            let input = input_blob(plain)?;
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
                return Err(ManagerError::protocol(
                    "COS_DPAPI_PROTECT",
                    "Windows DPAPI 加密 COS SecretKey 失败",
                ));
            }
            Ok(take_output(out))
        }
    }

    pub fn unprotect(encrypted: &[u8]) -> ManagerResult<Vec<u8>> {
        unsafe {
            let input = input_blob(encrypted)?;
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
                return Err(ManagerError::protocol(
                    "COS_DPAPI_UNPROTECT",
                    "Windows DPAPI 解密 COS SecretKey 失败，请确认当前 Windows 用户",
                ));
            }
            Ok(take_output(out))
        }
    }
}

#[cfg(not(windows))]
mod dpapi {
    use crate::error::{ManagerError, ManagerResult};

    pub fn protect(_plain: &[u8]) -> ManagerResult<Vec<u8>> {
        Err(ManagerError::protocol(
            "COS_DPAPI_UNAVAILABLE",
            "COS SecretKey 仅支持在 Windows 管理机使用 DPAPI 保存",
        ))
    }

    pub fn unprotect(_encrypted: &[u8]) -> ManagerResult<Vec<u8>> {
        Err(ManagerError::protocol(
            "COS_DPAPI_UNAVAILABLE",
            "COS SecretKey 仅支持在 Windows 管理机使用 DPAPI 读取",
        ))
    }
}
