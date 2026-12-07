use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Version};
use livemon_protocol::SESSION_TTL_SECS;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::error::{ManagerError, ManagerResult};

const PASSWORD_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
const INITIAL_PASSWORD_LENGTH: usize = 20;

fn argon2id() -> Argon2<'static> {
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        argon2::Params::default(),
    )
}

pub fn random_hex(byte_count: usize) -> ManagerResult<String> {
    let mut bytes = vec![0_u8; byte_count];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| ManagerError::Random)?;
    Ok(to_hex(&bytes))
}

pub fn generate_server_id() -> ManagerResult<String> {
    Ok(format!("manager-{}", random_hex(16)?))
}

pub fn generate_session_token() -> ManagerResult<String> {
    random_hex(32)
}

pub fn session_token_hash(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    to_hex(&Sha256::digest(bytes))
}

pub fn session_expiry(now: i64) -> i64 {
    now + SESSION_TTL_SECS
}

pub fn generate_initial_password() -> ManagerResult<String> {
    let mut output = String::with_capacity(INITIAL_PASSWORD_LENGTH);
    let mut random = [0_u8; 32];
    let limit = (PASSWORD_ALPHABET.len() * (256 / PASSWORD_ALPHABET.len())) as u8;
    while output.len() < INITIAL_PASSWORD_LENGTH {
        OsRng
            .try_fill_bytes(&mut random)
            .map_err(|_| ManagerError::Random)?;
        for byte in random {
            if byte < limit {
                let index = usize::from(byte) % PASSWORD_ALPHABET.len();
                output.push(char::from(PASSWORD_ALPHABET[index]));
                if output.len() == INITIAL_PASSWORD_LENGTH {
                    break;
                }
            }
        }
    }
    Ok(output)
}

pub fn hash_password(password: &str) -> ManagerResult<String> {
    let mut salt = [0_u8; 16];
    OsRng
        .try_fill_bytes(&mut salt)
        .map_err(|_| ManagerError::Random)?;
    let salt = SaltString::encode_b64(&salt).map_err(|_| ManagerError::PasswordHash)?;
    argon2id()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| ManagerError::PasswordHash)
}

pub fn verify_password(password: &str, encoded_hash: &str) -> ManagerResult<bool> {
    let hash = PasswordHash::new(encoded_hash).map_err(|_| ManagerError::PasswordHash)?;
    Ok(argon2id()
        .verify_password(password.as_bytes(), &hash)
        .is_ok())
}

pub fn validate_new_password(password: &str) -> ManagerResult<()> {
    let length = password.chars().count();
    if !(12..=128).contains(&length) {
        return Err(ManagerError::protocol(
            "WEAK_PASSWORD",
            "新密码长度须为 12–128 个字符",
        ));
    }
    Ok(())
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}
