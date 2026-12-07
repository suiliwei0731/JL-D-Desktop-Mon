use std::collections::BTreeMap;

use hmac::{Hmac, Mac};
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use sha1::{Digest, Sha1};

use crate::error::{ManagerError, ManagerResult};

const COS_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

type HmacSha1 = Hmac<Sha1>;

pub fn encode_component(value: &str) -> String {
    utf8_percent_encode(value, COS_ENCODE_SET).to_string()
}

pub fn encode_path(path: &str) -> String {
    path.split('/')
        .map(encode_component)
        .collect::<Vec<_>>()
        .join("/")
}

pub fn authorization(
    method: &str,
    uri_pathname: &str,
    parameters: &BTreeMap<String, String>,
    headers: &BTreeMap<String, String>,
    secret_id: &str,
    secret_key: &str,
    key_time: &str,
) -> ManagerResult<String> {
    let sign_key = hmac_sha1(secret_key.as_bytes(), key_time.as_bytes())?;
    let (parameter_list, http_parameters) = canonical_map(parameters);
    let (header_list, http_headers) = canonical_map(headers);
    let http_string = format!(
        "{}\n{}\n{}\n{}\n",
        method.to_ascii_lowercase(),
        uri_pathname,
        http_parameters,
        http_headers
    );
    let http_string_sha1 = hex(&Sha1::digest(http_string.as_bytes()));
    let string_to_sign = format!("sha1\n{key_time}\n{http_string_sha1}\n");
    // COS 要求第二次 HMAC 的 key 是 SignKey 的小写十六进制字符串，而非原始字节。
    let signature = hmac_sha1(sign_key.as_bytes(), string_to_sign.as_bytes())?;
    Ok(format!(
        "q-sign-algorithm=sha1&q-ak={secret_id}&q-sign-time={key_time}&q-key-time={key_time}&q-header-list={header_list}&q-url-param-list={parameter_list}&q-signature={signature}"
    ))
}

fn canonical_map(values: &BTreeMap<String, String>) -> (String, String) {
    let normalized = values
        .iter()
        .map(|(key, value)| {
            (
                key.trim().to_ascii_lowercase(),
                encode_component(value.trim()),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let list = normalized
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(";");
    let encoded = normalized
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    (list, encoded)
}

fn hmac_sha1(key: &[u8], value: &[u8]) -> ManagerResult<String> {
    let mut mac = <HmacSha1 as Mac>::new_from_slice(key)
        .map_err(|_| ManagerError::protocol("COS_SIGNING", "COS 签名密钥无效"))?;
    mac.update(value);
    Ok(hex(&mac.finalize().into_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cos_signature_matches_fixed_pseudo_credential_vector() {
        let parameters = BTreeMap::from([
            ("Prefix".to_owned(), "livemon/快照".to_owned()),
            ("max-keys".to_owned(), "100".to_owned()),
        ]);
        let headers = BTreeMap::from([
            (
                "Host".to_owned(),
                "pseudo-bucket-123.cos.ap-shanghai.myqcloud.com".to_owned(),
            ),
            ("X-Test".to_owned(), "Value With Space".to_owned()),
        ]);
        let signed = authorization(
            "PUT",
            "/livemon/snapshots/1000_test.json",
            &parameters,
            &headers,
            "PSEUDO_SECRET_ID",
            "PSEUDO_SECRET_KEY",
            "1700000000;1700003600",
        )
        .expect("生成 COS 伪凭证签名");
        assert!(signed.contains("q-header-list=host;x-test"));
        assert!(signed.contains("q-url-param-list=max-keys;prefix"));
        assert!(signed.ends_with("q-signature=a702728d544d42c15f2109737ec0aa62228b9de1"));
    }
}
