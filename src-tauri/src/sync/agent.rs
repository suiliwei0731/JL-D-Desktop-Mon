// 只解析用户明确选择的 Agent JSON 文件，不执行文件中的任何内容。
use std::fs;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::Path;

use livemon_protocol::AgentDeviceInput;
use serde::Deserialize;

use crate::error::AppError;

const MAX_AGENT_FILE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentDocument {
    #[serde(rename = "type")]
    document_type: String,
    version: u16,
    device_name: String,
    hostname: String,
    ip_address: String,
    group_name: String,
    remark: String,
    webapi_port: Option<u16>,
    all_ipv4: Option<Vec<String>>,
    generated_at: Option<String>,
}

pub fn read_agent_file(path: &str) -> Result<AgentDeviceInput, AppError> {
    let path = Path::new(path);
    let is_json = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
    if !is_json || !fs::metadata(path).map_err(io_error)?.is_file() {
        return Err(AppError::Invalid("请选择单个 Agent JSON 文件".into()));
    }
    let file = fs::File::open(path).map_err(io_error)?;
    let mut bytes = Vec::new();
    file.take(MAX_AGENT_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > MAX_AGENT_FILE_BYTES {
        return Err(AppError::Invalid("Agent JSON 文件不能超过 64 KiB".into()));
    }
    parse_agent(&bytes)
}

pub fn parse_agent(bytes: &[u8]) -> Result<AgentDeviceInput, AppError> {
    let document: AgentDocument = serde_json::from_slice(bytes)
        .map_err(|error| AppError::Invalid(format!("Agent JSON 格式错误: {error}")))?;
    if document.document_type != "jl-d-device" || document.version != 1 {
        return Err(AppError::Invalid(
            "Agent JSON 必须为 type=jl-d-device、version=1".into(),
        ));
    }
    if document.webapi_port == Some(0) {
        return Err(AppError::Invalid("Agent WebAPI 端口无效".into()));
    }
    if let Some(generated_at) = document.generated_at.as_deref() {
        validate_length("生成时间", generated_at, 0, 64)?;
    }
    if let Some(addresses) = &document.all_ipv4 {
        if addresses.len() > 64 {
            return Err(AppError::Invalid("Agent IPv4 地址列表过长".into()));
        }
        for address in addresses {
            parse_ipv4(address)?;
        }
    }

    let device_name = required_text("设备名称", &document.device_name, 100)?;
    let hostname = required_text("主机名", &document.hostname, 255)?;
    let ip_address = parse_ipv4(&document.ip_address)?;
    let group_name = document.group_name.trim();
    validate_length("分组名称", group_name, 0, 100)?;
    let remark = document.remark.trim();
    validate_length("备注", remark, 0, 500)?;

    Ok(AgentDeviceInput {
        device_name,
        hostname,
        ip_address: ip_address.to_string(),
        group_name: group_name.to_string(),
        remark: remark.to_string(),
    })
}

fn required_text(field: &str, value: &str, max: usize) -> Result<String, AppError> {
    let value = value.trim();
    validate_length(field, value, 1, max)?;
    Ok(value.to_string())
}

fn validate_length(field: &str, value: &str, min: usize, max: usize) -> Result<(), AppError> {
    let length = value.chars().count();
    if !(min..=max).contains(&length) {
        return Err(AppError::Invalid(format!(
            "Agent {field}长度必须为 {min}–{max} 个字符"
        )));
    }
    Ok(())
}

fn parse_ipv4(value: &str) -> Result<Ipv4Addr, AppError> {
    let address = value
        .trim()
        .parse::<Ipv4Addr>()
        .map_err(|_| AppError::Invalid("Agent IP 地址必须是有效 IPv4".into()))?;
    if address.is_unspecified() {
        return Err(AppError::Invalid("Agent IP 地址不能为 0.0.0.0".into()));
    }
    Ok(address)
}

fn io_error(error: std::io::Error) -> AppError {
    AppError::Io(format!("读取 Agent JSON 失败: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_json() -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "type": "jl-d-device",
            "version": 1,
            "device_name": "PC-01",
            "hostname": "PC-01",
            "ip_address": "192.168.1.23",
            "group_name": "直播间",
            "remark": "由 Agent 安装器生成",
            "webapi_port": 11080,
            "all_ipv4": ["192.168.1.23"],
            "generated_at": "2026-12-06T17:31:01+08:00"
        }))
        .expect("生成测试 JSON")
    }

    #[test]
    fn official_agent_document_is_accepted() {
        let input = parse_agent(&valid_json()).expect("解析官方 Agent JSON");
        assert_eq!(input.device_name, "PC-01");
        assert_eq!(input.ip_address, "192.168.1.23");
        assert_eq!(input.group_name, "直播间");
    }

    #[test]
    fn wrong_type_version_and_unknown_fields_are_rejected() {
        let wrong_type = String::from_utf8(valid_json())
            .expect("测试文本")
            .replace("jl-d-device", "other");
        assert!(parse_agent(wrong_type.as_bytes()).is_err());
        let wrong_version = String::from_utf8(valid_json())
            .expect("测试文本")
            .replace("\"version\":1", "\"version\":2");
        assert!(parse_agent(wrong_version.as_bytes()).is_err());

        let mut value: serde_json::Value =
            serde_json::from_slice(&valid_json()).expect("解析测试 JSON");
        value["unexpected"] = serde_json::json!(true);
        assert!(parse_agent(&serde_json::to_vec(&value).expect("序列化测试 JSON")).is_err());
    }

    #[test]
    fn invalid_or_unspecified_ipv4_is_rejected() {
        for ip in ["0.0.0.0", "not-an-ip", "::1"] {
            let mut value: serde_json::Value =
                serde_json::from_slice(&valid_json()).expect("解析测试 JSON");
            value["ip_address"] = serde_json::json!(ip);
            assert!(parse_agent(&serde_json::to_vec(&value).expect("序列化测试 JSON")).is_err());
        }
    }

    #[test]
    fn missing_required_fields_and_overlong_values_are_rejected() {
        let mut missing: serde_json::Value =
            serde_json::from_slice(&valid_json()).expect("解析测试 JSON");
        missing.as_object_mut().expect("JSON 对象").remove("remark");
        assert!(parse_agent(&serde_json::to_vec(&missing).expect("序列化测试 JSON")).is_err());

        let mut long_name: serde_json::Value =
            serde_json::from_slice(&valid_json()).expect("解析测试 JSON");
        long_name["device_name"] = serde_json::json!("设".repeat(101));
        assert!(parse_agent(&serde_json::to_vec(&long_name).expect("序列化测试 JSON")).is_err());
    }
}
