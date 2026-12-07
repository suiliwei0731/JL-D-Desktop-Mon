// 单机大屏 VNC 推流客户端（RFB 3.8 + Veyon KeyFile 认证）。
// 只解码画面、不上报任何输入事件，因此不提供远程控制能力。
// 协议事实与抓包结论见 .agentdocs/workflow/261206-single-device-vnc-stream.md。
use std::io::{BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use flate2::{Decompress, FlushDecompress, Status};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::sha2::{Digest, Sha512};
use rsa::{Pkcs1v15Sign, RsaPrivateKey};

use crate::error::AppError;

/// Veyon 服务在 11100 端口暴露 RFB 端点（11200 仅监听 127.0.0.1）
const RFB_PORT: u16 = 11100;
/// Veyon 自定义安全类型
const SEC_TYPE_VEYON: u8 = 40;
/// AuthKeys（KeyFile）认证类型
const AUTH_TYPE_KEYFILE: i32 = 3;
/// Veyon 挑战固定 128 字节
const CHALLENGE_SIZE: usize = 128;
/// 读超时用于定期检查停止标志；每次超时都继续读取同一段数据，不破坏消息边界
const READ_TIMEOUT: Duration = Duration::from_millis(500);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_VARIANT_MESSAGE: usize = 64 * 1024 * 1024;
const MAX_ZRLE_PAYLOAD: usize = 64 * 1024 * 1024;

const ENC_RAW: i32 = 0;
const ENC_COPY_RECT: i32 = 1;
const ENC_HEXTILE: i32 = 5;
const ENC_ZRLE: i32 = 16;
const ENC_LAST_RECT: i32 = -224;
const ENC_NEW_FB_SIZE: i32 = -223;

/// 一块脏矩形（帧缓冲像素坐标）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dirty {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl Dirty {
    fn full(w: u16, h: u16) -> Self {
        Self { x: 0, y: 0, w, h }
    }

    /// 合并两块脏区，取包围盒；空矩形不参与合并
    pub fn union(self, other: Dirty) -> Dirty {
        if self.w == 0 || self.h == 0 {
            return other;
        }
        if other.w == 0 || other.h == 0 {
            return self;
        }
        let x1 = self.x.min(other.x) as u32;
        let y1 = self.y.min(other.y) as u32;
        let x2 = (self.x as u32 + self.w as u32).max(other.x as u32 + other.w as u32);
        let y2 = (self.y as u32 + self.h as u32).max(other.y as u32 + other.h as u32);
        Self {
            x: x1 as u16,
            y: y1 as u16,
            w: (x2 - x1) as u16,
            h: (y2 - y1) as u16,
        }
    }
}

/// 带超时重试的阻塞连接：超时只中断本次 read，下次继续读剩余字节
struct Conn {
    reader: BufReader<TcpStream>,
}

impl Conn {
    fn open(ip: &str) -> Result<Self, AppError> {
        let addrs = (ip, RFB_PORT)
            .to_socket_addrs()
            .map_err(|e| AppError::Veyon(format!("无法解析设备地址 {ip}: {e}")))?;
        let mut last_error = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
                Ok(stream) => {
                    // 推流是小包高频交互，禁用 Nagle 降低延迟
                    let _ = stream.set_nodelay(true);
                    stream
                        .set_read_timeout(Some(READ_TIMEOUT))
                        .map_err(|e| AppError::Veyon(format!("设置读超时失败: {e}")))?;
                    stream
                        .set_write_timeout(Some(CONNECT_TIMEOUT))
                        .map_err(|e| AppError::Veyon(format!("设置写超时失败: {e}")))?;
                    return Ok(Self {
                        reader: BufReader::with_capacity(64 * 1024, stream),
                    });
                }
                Err(e) => last_error = Some(e),
            }
        }
        Err(AppError::Veyon(format!(
            "连接 {ip}:{RFB_PORT} 失败: {}",
            last_error
                .map(|e| e.to_string())
                .unwrap_or_else(|| "无可解析地址".to_string())
        )))
    }

    fn read_exact(&mut self, buf: &mut [u8], stop: &AtomicBool) -> Result<(), AppError> {
        let mut filled = 0;
        while filled < buf.len() {
            if stop.load(Ordering::SeqCst) {
                return Err(AppError::Veyon("推流已停止".into()));
            }
            match self.reader.read(&mut buf[filled..]) {
                Ok(0) => return Err(AppError::Veyon("设备已断开推流连接".into())),
                Ok(n) => filled += n,
                Err(e) => match e.kind() {
                    std::io::ErrorKind::WouldBlock
                    | std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::Interrupted => continue,
                    _ => return Err(AppError::Veyon(format!("读取推流数据失败: {e}"))),
                },
            }
        }
        Ok(())
    }

    fn read_u8(&mut self, stop: &AtomicBool) -> Result<u8, AppError> {
        let mut buf = [0u8; 1];
        self.read_exact(&mut buf, stop)?;
        Ok(buf[0])
    }

    fn read_u16(&mut self, stop: &AtomicBool) -> Result<u16, AppError> {
        let mut buf = [0u8; 2];
        self.read_exact(&mut buf, stop)?;
        Ok(u16::from_be_bytes(buf))
    }

    fn read_u32(&mut self, stop: &AtomicBool) -> Result<u32, AppError> {
        let mut buf = [0u8; 4];
        self.read_exact(&mut buf, stop)?;
        Ok(u32::from_be_bytes(buf))
    }

    fn read_i32(&mut self, stop: &AtomicBool) -> Result<i32, AppError> {
        Ok(self.read_u32(stop)? as i32)
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), AppError> {
        self.reader
            .get_mut()
            .write_all(data)
            .map_err(|e| AppError::Veyon(format!("发送推流数据失败: {e}")))
    }
}

/// Veyon 认证消息里的 QVariant 子集
enum Variant {
    Int(i32),
    Text(String),
    Bytes(Vec<u8>),
}

struct VariantCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> VariantCursor<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], AppError> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| AppError::Veyon("认证消息长度异常".into()))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, AppError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, AppError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

fn read_message(conn: &mut Conn, stop: &AtomicBool) -> Result<Vec<u8>, AppError> {
    let len = conn.read_u32(stop)? as usize;
    if len > MAX_VARIANT_MESSAGE {
        return Err(AppError::Veyon("认证消息过大".into()));
    }
    let mut payload = vec![0u8; len];
    conn.read_exact(&mut payload, stop)?;
    Ok(payload)
}

/// 解析 VariantArrayMessage 负载：u32 typeId + u8 isNull + 值（QDataStream Qt_5_5）
fn parse_variants(payload: &[u8]) -> Result<Vec<Variant>, AppError> {
    let mut cursor = VariantCursor {
        data: payload,
        pos: 0,
    };
    let mut out = Vec::new();
    while cursor.pos < payload.len() {
        let type_id = cursor.u32()?;
        let is_null = cursor.u8()? != 0;
        match type_id {
            2 => {
                let bytes = cursor.take(4)?;
                let value = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                out.push(Variant::Int(if is_null { 0 } else { value }));
            }
            10 => {
                if is_null {
                    out.push(Variant::Text(String::new()));
                    continue;
                }
                let len = cursor.u32()? as usize;
                if len == u32::MAX as usize {
                    out.push(Variant::Text(String::new()));
                    continue;
                }
                let bytes = cursor.take(len)?;
                let mut units = Vec::with_capacity(bytes.len() / 2);
                for pair in bytes.chunks(2) {
                    if let [hi, lo] = pair {
                        units.push(u16::from_be_bytes([*hi, *lo]));
                    }
                }
                out.push(Variant::Text(String::from_utf16_lossy(&units)));
            }
            12 => {
                if is_null {
                    out.push(Variant::Bytes(Vec::new()));
                    continue;
                }
                let len = cursor.u32()? as usize;
                if len == u32::MAX as usize {
                    out.push(Variant::Bytes(Vec::new()));
                    continue;
                }
                out.push(Variant::Bytes(cursor.take(len)?.to_vec()));
            }
            other => {
                return Err(AppError::Veyon(format!(
                    "不支持的 Veyon 认证字段类型: {other}"
                )))
            }
        }
    }
    Ok(out)
}

fn write_message(conn: &mut Conn, variants: &[Variant]) -> Result<(), AppError> {
    let mut payload = Vec::new();
    for variant in variants {
        match variant {
            Variant::Int(value) => {
                payload.extend_from_slice(&2u32.to_be_bytes());
                payload.push(0);
                payload.extend_from_slice(&value.to_be_bytes());
            }
            Variant::Text(text) => {
                payload.extend_from_slice(&10u32.to_be_bytes());
                payload.push(0);
                let units: Vec<u16> = text.encode_utf16().collect();
                payload.extend_from_slice(&((units.len() * 2) as u32).to_be_bytes());
                for unit in units {
                    payload.extend_from_slice(&unit.to_be_bytes());
                }
            }
            Variant::Bytes(bytes) => {
                payload.extend_from_slice(&12u32.to_be_bytes());
                payload.push(0);
                payload.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                payload.extend_from_slice(bytes);
            }
        }
    }
    conn.write_all(&(payload.len() as u32).to_be_bytes())?;
    conn.write_all(&payload)
}

/// RSA PKCS#1 v1.5 + SHA-512（Veyon CryptoCore::DefaultSignatureAlgorithm = EMSA3_SHA512）
fn sign_challenge(private_key_pem: &str, challenge: &[u8]) -> Result<Vec<u8>, AppError> {
    let key = RsaPrivateKey::from_pkcs8_pem(private_key_pem)
        .or_else(|_| RsaPrivateKey::from_pkcs1_pem(private_key_pem))
        .map_err(|e| AppError::Crypto(format!("私钥解析失败（需未加密的 PEM 私钥）: {e}")))?;
    let digest = Sha512::digest(challenge);
    key.sign(Pkcs1v15Sign::new::<Sha512>(), &digest)
        .map_err(|e| AppError::Crypto(format!("认证签名失败: {e}")))
}

/// 已建立的推流会话：维护服务端原始像素格式的完整帧缓冲（RGBA，alpha 固定 255）
pub struct RfbSession {
    conn: Conn,
    width: u16,
    height: u16,
    fb: Vec<u8>,
    zrle: Decompress,
    zrle_buf: Vec<u8>,
    compressed: Vec<u8>,
}

impl RfbSession {
    pub fn connect(
        ip: &str,
        keyname: &str,
        private_key_pem: &str,
        stop: &AtomicBool,
    ) -> Result<Self, AppError> {
        let mut conn = Conn::open(ip)?;

        // 协议版本：客户端回显服务端版本
        let mut version = [0u8; 12];
        conn.read_exact(&mut version, stop)?;
        if !version.starts_with(b"RFB 003.") {
            return Err(AppError::Veyon("目标端口不是 RFB 服务".into()));
        }
        conn.write_all(&version)?;

        // 安全类型列表（原始字节）：[count, types...]
        let count = conn.read_u8(stop)?;
        if count == 0 {
            return Err(AppError::Veyon("设备拒绝了 RFB 连接".into()));
        }
        let mut sec_types = vec![0u8; count as usize];
        conn.read_exact(&mut sec_types, stop)?;
        if !sec_types.contains(&SEC_TYPE_VEYON) {
            return Err(AppError::Veyon(
                "设备未启用 Veyon 认证（security type 40），请检查被管端认证配置".into(),
            ));
        }
        conn.write_all(&[SEC_TYPE_VEYON])?;

        // 认证类型列表（VariantArrayMessage）
        let auth_payload = read_message(&mut conn, stop)?;
        let auth_types: Vec<i32> = parse_variants(&auth_payload)?
            .into_iter()
            .filter_map(|v| match v {
                Variant::Int(n) => Some(n),
                _ => None,
            })
            .collect();
        if !auth_types.contains(&AUTH_TYPE_KEYFILE) {
            return Err(AppError::Veyon(
                "设备未启用 KeyFile 认证（Authentication/Method 需为 1）".into(),
            ));
        }

        let username = std::env::var("USERNAME").unwrap_or_else(|_| "LiveMon".to_string());
        write_message(
            &mut conn,
            &[Variant::Int(AUTH_TYPE_KEYFILE), Variant::Text(username)],
        )?;

        // 空 ack，随后是 128 字节挑战
        let _ack = read_message(&mut conn, stop)?;
        let challenge_payload = read_message(&mut conn, stop)?;
        let challenge = match parse_variants(&challenge_payload)?.into_iter().next() {
            Some(Variant::Bytes(bytes)) => bytes,
            _ => return Err(AppError::Veyon("未收到 Veyon 认证挑战".into())),
        };
        if challenge.len() != CHALLENGE_SIZE {
            return Err(AppError::Veyon(format!(
                "认证挑战长度异常: {}",
                challenge.len()
            )));
        }

        let signature = sign_challenge(private_key_pem, &challenge)?;
        write_message(
            &mut conn,
            &[
                Variant::Text(keyname.to_string()),
                Variant::Bytes(signature),
            ],
        )?;

        let auth_result = conn.read_u32(stop)?;
        if auth_result != 0 {
            return Err(AppError::Veyon(format!(
                "Veyon 认证被拒绝（code {auth_result}），请检查密钥名与私钥是否匹配"
            )));
        }

        // ClientInit（shared=1）
        conn.write_all(&[1])?;

        // ServerInit
        let width = conn.read_u16(stop)?;
        let height = conn.read_u16(stop)?;
        if width == 0 || height == 0 {
            return Err(AppError::Veyon("设备返回了无效的画面尺寸".into()));
        }
        let mut pixel_format = [0u8; 16];
        conn.read_exact(&mut pixel_format, stop)?;
        let name_len = conn.read_u32(stop)? as usize;
        if name_len > 1024 * 1024 {
            return Err(AppError::Veyon("设备名称字段异常".into()));
        }
        if name_len > 0 {
            let mut name = vec![0u8; name_len];
            conn.read_exact(&mut name, stop)?;
        }

        let mut session = Self {
            conn,
            width,
            height,
            fb: vec![0u8; width as usize * height as usize * 4],
            zrle: Decompress::new(true),
            zrle_buf: Vec::new(),
            compressed: Vec::new(),
        };
        session.send_pixel_format()?;
        session.send_encodings()?;
        session.request_update(false)?;
        Ok(session)
    }

    pub fn size(&self) -> (u16, u16) {
        (self.width, self.height)
    }

    /// 请求 32bpp/depth24/小端，使线上字节序即 R,G,B,pad → 内存直接当 RGBA 用
    fn send_pixel_format(&mut self) -> Result<(), AppError> {
        let mut msg = Vec::with_capacity(20);
        msg.extend_from_slice(&[0, 0, 0, 0]);
        msg.extend_from_slice(&[32, 24, 0, 1]);
        msg.extend_from_slice(&255u16.to_be_bytes());
        msg.extend_from_slice(&255u16.to_be_bytes());
        msg.extend_from_slice(&255u16.to_be_bytes());
        msg.extend_from_slice(&[0, 8, 16, 0, 0, 0]);
        self.conn.write_all(&msg)
    }

    fn send_encodings(&mut self) -> Result<(), AppError> {
        let encodings = [
            ENC_ZRLE,
            ENC_HEXTILE,
            ENC_COPY_RECT,
            ENC_RAW,
            ENC_LAST_RECT,
            ENC_NEW_FB_SIZE,
        ];
        let mut msg = Vec::with_capacity(4 + encodings.len() * 4);
        msg.push(2);
        msg.push(0);
        msg.extend_from_slice(&(encodings.len() as u16).to_be_bytes());
        for enc in encodings {
            msg.extend_from_slice(&enc.to_be_bytes());
        }
        self.conn.write_all(&msg)
    }

    fn request_update(&mut self, incremental: bool) -> Result<(), AppError> {
        let mut msg = [0u8; 10];
        msg[0] = 3;
        msg[1] = u8::from(incremental);
        msg[2..4].copy_from_slice(&0u16.to_be_bytes());
        msg[4..6].copy_from_slice(&0u16.to_be_bytes());
        msg[6..8].copy_from_slice(&self.width.to_be_bytes());
        msg[8..10].copy_from_slice(&self.height.to_be_bytes());
        self.conn.write_all(&msg)
    }

    /// 读一条服务端消息；FramebufferUpdate 返回合并后的脏区，其他消息返回 None
    pub fn read_update(&mut self, stop: &AtomicBool) -> Result<Option<Dirty>, AppError> {
        match self.conn.read_u8(stop)? {
            0 => {
                let _padding = self.conn.read_u8(stop)?;
                let rects = self.conn.read_u16(stop)?;
                let mut dirty = Dirty::default();
                for _ in 0..rects {
                    let x = self.conn.read_u16(stop)?;
                    let y = self.conn.read_u16(stop)?;
                    let w = self.conn.read_u16(stop)?;
                    let h = self.conn.read_u16(stop)?;
                    let encoding = self.conn.read_i32(stop)?;
                    match encoding {
                        ENC_RAW => {
                            self.decode_raw(x, y, w, h, stop)?;
                            dirty = dirty.union(Dirty { x, y, w, h });
                        }
                        ENC_COPY_RECT => {
                            let sx = self.conn.read_u16(stop)?;
                            let sy = self.conn.read_u16(stop)?;
                            self.copy_rect(sx, sy, x, y, w, h)?;
                            dirty = dirty.union(Dirty { x, y, w, h });
                        }
                        ENC_HEXTILE => {
                            self.decode_hextile(x, y, w, h, stop)?;
                            dirty = dirty.union(Dirty { x, y, w, h });
                        }
                        ENC_ZRLE => {
                            self.decode_zrle(x, y, w, h, stop)?;
                            dirty = dirty.union(Dirty { x, y, w, h });
                        }
                        ENC_LAST_RECT => break,
                        ENC_NEW_FB_SIZE => {
                            self.resize(w, h)?;
                            dirty = Dirty::full(w, h);
                        }
                        other => {
                            return Err(AppError::Veyon(format!("不支持的 RFB 编码: {other}")))
                        }
                    }
                }
                Ok(Some(dirty))
            }
            1 => {
                // SetColorMapEntries
                let _padding = self.conn.read_u8(stop)?;
                let _first = self.conn.read_u16(stop)?;
                let entries = self.conn.read_u16(stop)? as usize;
                let mut skip = vec![0u8; entries * 6];
                self.conn.read_exact(&mut skip, stop)?;
                Ok(None)
            }
            2 => Ok(None), // Bell
            41 => {
                // Veyon FeatureMessage（类型 41 + VariantArrayMessage），画面推流不使用，直接跳过
                let _ = read_message(&mut self.conn, stop)?;
                Ok(None)
            }
            3 => {
                // ServerCutText
                let mut padding = [0u8; 3];
                self.conn.read_exact(&mut padding, stop)?;
                let len = self.conn.read_u32(stop)? as usize;
                if len > MAX_VARIANT_MESSAGE {
                    return Err(AppError::Veyon("剪贴板消息过大".into()));
                }
                if len > 0 {
                    let mut skip = vec![0u8; len];
                    self.conn.read_exact(&mut skip, stop)?;
                }
                Ok(None)
            }
            other => Err(AppError::Veyon(format!("未知的 RFB 消息类型: {other}"))),
        }
    }

    fn resize(&mut self, width: u16, height: u16) -> Result<(), AppError> {
        if width == 0 || height == 0 {
            return Err(AppError::Veyon("设备返回了无效的画面尺寸".into()));
        }
        self.width = width;
        self.height = height;
        self.fb = vec![0u8; width as usize * height as usize * 4];
        Ok(())
    }

    fn check_rect(&self, x: u16, y: u16, w: u16, h: u16) -> Result<(), AppError> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        if x as u32 + w as u32 > self.width as u32 || y as u32 + h as u32 > self.height as u32 {
            return Err(AppError::Veyon("RFB 矩形超出帧缓冲范围".into()));
        }
        Ok(())
    }

    fn decode_raw(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        stop: &AtomicBool,
    ) -> Result<(), AppError> {
        self.check_rect(x, y, w, h)?;
        let stride = self.width as usize * 4;
        for row in 0..h as usize {
            let off = (y as usize + row) * stride + x as usize * 4;
            let end = off + w as usize * 4;
            self.conn.read_exact(&mut self.fb[off..end], stop)?;
        }
        fix_alpha(&mut self.fb, self.width, x, y, w, h);
        Ok(())
    }

    fn copy_rect(
        &mut self,
        sx: u16,
        sy: u16,
        dx: u16,
        dy: u16,
        w: u16,
        h: u16,
    ) -> Result<(), AppError> {
        self.check_rect(sx, sy, w, h)?;
        self.check_rect(dx, dy, w, h)?;
        if sx == dx && sy == dy {
            return Ok(());
        }
        let stride = self.width as usize * 4;
        let row_len = w as usize * 4;
        let mut temp = vec![0u8; row_len * h as usize];
        for row in 0..h as usize {
            let src = (sy as usize + row) * stride + sx as usize * 4;
            let dst = row * row_len;
            temp[dst..dst + row_len].copy_from_slice(&self.fb[src..src + row_len]);
        }
        for row in 0..h as usize {
            let src = row * row_len;
            let dst = (dy as usize + row) * stride + dx as usize * 4;
            self.fb[dst..dst + row_len].copy_from_slice(&temp[src..src + row_len]);
        }
        Ok(())
    }

    fn decode_hextile(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        stop: &AtomicBool,
    ) -> Result<(), AppError> {
        self.check_rect(x, y, w, h)?;
        let stride = self.width as usize * 4;
        let mut background = [0u8; 4];
        let mut foreground = [0u8; 4];
        let mut ty = 0u16;
        while ty < h {
            let tile_h = (h - ty).min(16);
            let mut tx = 0u16;
            while tx < w {
                let tile_w = (w - tx).min(16);
                let sub = self.conn.read_u8(stop)?;
                if sub & 1 != 0 {
                    // Raw tile
                    for row in 0..tile_h as usize {
                        let off = (y as usize + ty as usize + row) * stride
                            + (x as usize + tx as usize) * 4;
                        let end = off + tile_w as usize * 4;
                        self.conn.read_exact(&mut self.fb[off..end], stop)?;
                    }
                    fix_alpha(&mut self.fb, self.width, x + tx, y + ty, tile_w, tile_h);
                } else {
                    if sub & 2 != 0 {
                        self.conn.read_exact(&mut background, stop)?;
                        background[3] = 255;
                    }
                    fill_rect(
                        &mut self.fb,
                        self.width,
                        x + tx,
                        y + ty,
                        tile_w,
                        tile_h,
                        background,
                    );
                    if sub & 4 != 0 {
                        self.conn.read_exact(&mut foreground, stop)?;
                        foreground[3] = 255;
                    }
                    if sub & 8 != 0 {
                        let count = self.conn.read_u8(stop)?;
                        let coloured = sub & 16 != 0;
                        for _ in 0..count {
                            let color = if coloured {
                                let mut px = [0u8; 4];
                                self.conn.read_exact(&mut px, stop)?;
                                px[3] = 255;
                                px
                            } else {
                                foreground
                            };
                            let pos = self.conn.read_u8(stop)?;
                            let size = self.conn.read_u8(stop)?;
                            let sub_x = tx + (pos >> 4) as u16;
                            let sub_y = ty + (pos & 0x0f) as u16;
                            if sub_x >= w || sub_y >= h {
                                continue;
                            }
                            let sub_w = (((size >> 4) + 1) as u16).min(w - sub_x);
                            let sub_h = (((size & 0x0f) + 1) as u16).min(h - sub_y);
                            fill_rect(
                                &mut self.fb,
                                self.width,
                                x + sub_x,
                                y + sub_y,
                                sub_w,
                                sub_h,
                                color,
                            );
                        }
                    }
                }
                tx += 16;
            }
            ty += 16;
        }
        Ok(())
    }

    fn decode_zrle(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        stop: &AtomicBool,
    ) -> Result<(), AppError> {
        self.check_rect(x, y, w, h)?;
        let compressed_len = self.conn.read_u32(stop)? as usize;
        if compressed_len > MAX_ZRLE_PAYLOAD {
            return Err(AppError::Veyon("ZRLE 数据过大".into()));
        }
        self.compressed.resize(compressed_len, 0);
        self.conn.read_exact(&mut self.compressed, stop)?;

        // 解压输出上限：raw tile 为 3 字节/像素，这里按 4 字节/像素留足余量
        let need = w as usize * h as usize * 4 + 1024;
        if self.zrle_buf.len() < need {
            self.zrle_buf.resize(need, 0);
        }
        let out_len = inflate(&mut self.zrle, &self.compressed, &mut self.zrle_buf[..need])?;

        let data = &self.zrle_buf[..out_len];
        let mut cursor = SliceCursor { data, pos: 0 };
        let fb = &mut self.fb;
        let stride = self.width as usize;
        let mut ty = 0u16;
        while ty < h {
            let tile_h = (h - ty).min(64) as usize;
            let mut tx = 0u16;
            while tx < w {
                let tile_w = (w - tx).min(64) as usize;
                let base_x = x as usize + tx as usize;
                let base_y = y as usize + ty as usize;
                let sub = cursor.u8()?;
                match sub {
                    0 => {
                        for row in 0..tile_h {
                            for col in 0..tile_w {
                                let px = cursor.cpixel()?;
                                put_pixel(fb, stride, base_x + col, base_y + row, px);
                            }
                        }
                    }
                    1 => {
                        let px = cursor.cpixel()?;
                        fill_rect_usize(fb, stride, base_x, base_y, tile_w, tile_h, px);
                    }
                    2..=127 => {
                        let palette_len = sub as usize;
                        let mut palette = [[0u8; 4]; 128];
                        for entry in palette.iter_mut().take(palette_len) {
                            *entry = cursor.cpixel()?;
                        }
                        let bits = if palette_len > 4 {
                            if palette_len > 16 {
                                8
                            } else {
                                4
                            }
                        } else if palette_len > 2 {
                            2
                        } else {
                            1
                        };
                        let mask = (1u8 << bits) - 1;
                        for row in 0..tile_h {
                            let mut shift = 8 - bits;
                            let mut byte = cursor.u8()?;
                            for col in 0..tile_w {
                                let idx = ((byte >> shift) & mask) as usize;
                                if idx >= palette_len {
                                    return Err(AppError::Veyon("ZRLE 调色板索引越界".into()));
                                }
                                put_pixel(fb, stride, base_x + col, base_y + row, palette[idx]);
                                shift -= bits;
                                if shift < 0 {
                                    shift = 8 - bits;
                                    if col + 1 < tile_w {
                                        byte = cursor.u8()?;
                                    }
                                }
                            }
                        }
                    }
                    128 => {
                        let mut row = 0usize;
                        let mut col = 0usize;
                        while row < tile_h {
                            let px = cursor.cpixel()?;
                            let mut run = 1usize;
                            loop {
                                let ext = cursor.u8()? as usize;
                                run += ext;
                                if ext != 255 {
                                    break;
                                }
                            }
                            while row < tile_h && run > 0 {
                                put_pixel(fb, stride, base_x + col, base_y + row, px);
                                run -= 1;
                                col += 1;
                                if col >= tile_w {
                                    col = 0;
                                    row += 1;
                                }
                            }
                        }
                    }
                    129 => return Err(AppError::Veyon("ZRLE 使用了保留子编码 129".into())),
                    _ => {
                        let palette_len = (sub - 128) as usize;
                        let mut palette = [[0u8; 4]; 128];
                        for entry in palette.iter_mut().take(palette_len) {
                            *entry = cursor.cpixel()?;
                        }
                        let mut row = 0usize;
                        let mut col = 0usize;
                        while row < tile_h {
                            let head = cursor.u8()?;
                            let index = (head & 0x7f) as usize;
                            if index >= palette_len {
                                return Err(AppError::Veyon("ZRLE 调色板索引越界".into()));
                            }
                            let px = palette[index];
                            let mut run = 1usize;
                            if head & 0x80 != 0 {
                                loop {
                                    let ext = cursor.u8()? as usize;
                                    run += ext;
                                    if ext != 255 {
                                        break;
                                    }
                                }
                            }
                            while row < tile_h && run > 0 {
                                put_pixel(fb, stride, base_x + col, base_y + row, px);
                                run -= 1;
                                col += 1;
                                if col >= tile_w {
                                    col = 0;
                                    row += 1;
                                }
                            }
                        }
                    }
                }
                tx += 64;
            }
            ty += 64;
        }
        Ok(())
    }

    /// 推流主循环：每收到一次 FramebufferUpdate 就立刻请求下一次增量
    pub fn run(
        mut self,
        stop: &AtomicBool,
        mut on_frame: impl FnMut(&[u8], u16, u16, Dirty),
    ) -> Result<(), AppError> {
        loop {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            if let Some(dirty) = self.read_update(stop)? {
                if dirty.w > 0 && dirty.h > 0 {
                    on_frame(&self.fb, self.width, self.height, dirty);
                }
                self.request_update(true)?;
            }
        }
    }
}

/// ZRLE 的 CPIXEL：当前像素格式为 32bpp/depth24/小端，线上取 3 字节 R,G,B
struct SliceCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SliceCursor<'a> {
    fn u8(&mut self) -> Result<u8, AppError> {
        let byte = *self
            .data
            .get(self.pos)
            .ok_or_else(|| AppError::Veyon("ZRLE 数据不足".into()))?;
        self.pos += 1;
        Ok(byte)
    }

    fn cpixel(&mut self) -> Result<[u8; 4], AppError> {
        let r = self.u8()?;
        let g = self.u8()?;
        let b = self.u8()?;
        Ok([r, g, b, 255])
    }
}

fn inflate(dec: &mut Decompress, input: &[u8], out: &mut [u8]) -> Result<usize, AppError> {
    let mut in_pos = 0usize;
    let mut out_pos = 0usize;
    while in_pos < input.len() {
        let before_in = dec.total_in();
        let before_out = dec.total_out();
        let status = dec
            .decompress(&input[in_pos..], &mut out[out_pos..], FlushDecompress::Sync)
            .map_err(|e| AppError::Veyon(format!("ZRLE 解压失败: {e}")))?;
        let used_in = (dec.total_in() - before_in) as usize;
        let used_out = (dec.total_out() - before_out) as usize;
        in_pos += used_in;
        out_pos += used_out;
        if status == Status::StreamEnd {
            break;
        }
        if used_in == 0 && used_out == 0 {
            return Err(AppError::Veyon("ZRLE 解压停滞".into()));
        }
        if out_pos >= out.len() && in_pos < input.len() {
            return Err(AppError::Veyon("ZRLE 解压输出超出缓冲".into()));
        }
    }
    Ok(out_pos)
}

fn fill_rect(fb: &mut [u8], width: u16, x: u16, y: u16, w: u16, h: u16, pixel: [u8; 4]) {
    fill_rect_usize(
        fb,
        width as usize,
        x as usize,
        y as usize,
        w as usize,
        h as usize,
        pixel,
    );
}

fn fill_rect_usize(
    fb: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    pixel: [u8; 4],
) {
    for row in 0..h {
        let off = (y + row) * stride * 4 + x * 4;
        for col in 0..w {
            fb[off + col * 4..off + col * 4 + 4].copy_from_slice(&pixel);
        }
    }
}

fn put_pixel(fb: &mut [u8], stride: usize, x: usize, y: usize, pixel: [u8; 4]) {
    let off = y * stride * 4 + x * 4;
    fb[off..off + 4].copy_from_slice(&pixel);
}

/// 请求的像素格式留了 1 字节填充位，统一补成不透明
fn fix_alpha(fb: &mut [u8], width: u16, x: u16, y: u16, w: u16, h: u16) {
    let stride = width as usize * 4;
    for row in 0..h as usize {
        let start = (y as usize + row) * stride + x as usize * 4;
        for col in 0..w as usize {
            fb[start + col * 4 + 3] = 255;
        }
    }
}
