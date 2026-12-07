// 单机大屏推流状态：后台 RFB 线程 + 最新脏区帧，前端通过 invoke 拉取二进制。
// 同一时刻只允许一个推流会话；启动失败会恢复总览轮询。
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde::Serialize;

use crate::error::AppError;

use super::rfb::{Dirty, RfbSession};

/// 推流启动结果：设备原始（多屏合并）分辨率
#[derive(Debug, Clone, Serialize)]
pub struct StreamInfo {
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Serialize)]
pub struct StreamStatus {
    pub running: bool,
    pub error: Option<String>,
    pub width: u16,
    pub height: u16,
}

pub struct StreamState {
    shared: Arc<Shared>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

struct Shared {
    stop: AtomicBool,
    running: AtomicBool,
    error: Mutex<Option<String>>,
    width: AtomicU32,
    height: AtomicU32,
    frame: Mutex<FrameBuf>,
}

#[derive(Default)]
struct FrameBuf {
    /// 尚未被前端取走的最新一批脏区（已合并为包围盒）
    pending: Option<Batch>,
    seq: u64,
}

struct Batch {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    fb_width: u16,
    fb_height: u16,
    seq: u64,
    rgba: Vec<u8>,
}

impl StreamState {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                stop: AtomicBool::new(false),
                running: AtomicBool::new(false),
                error: Mutex::new(None),
                width: AtomicU32::new(0),
                height: AtomicU32::new(0),
                frame: Mutex::new(FrameBuf::default()),
            }),
            handle: Mutex::new(None),
        }
    }

    /// 建立连接并启动推流线程；返回设备分辨率。失败时不改动调用方的暂停状态。
    pub fn start(
        &self,
        ip: &str,
        keyname: &str,
        private_key_pem: &str,
    ) -> Result<StreamInfo, AppError> {
        self.stop();

        self.shared.stop.store(false, Ordering::SeqCst);
        let session = RfbSession::connect(ip, keyname, private_key_pem, &self.shared.stop)?;
        let (width, height) = session.size();
        self.shared.width.store(width as u32, Ordering::SeqCst);
        self.shared.height.store(height as u32, Ordering::SeqCst);
        if let Ok(mut error) = self.shared.error.lock() {
            *error = None;
        }
        if let Ok(mut frame) = self.shared.frame.lock() {
            frame.pending = None;
            frame.seq = 0;
        }

        // 先置 running，避免线程瞬间失败时把状态改回 false 后又被这里覆盖
        self.shared.running.store(true, Ordering::SeqCst);
        let shared = self.shared.clone();
        let handle = match thread::Builder::new()
            .name("veyon-rfb-stream".into())
            .spawn(move || {
                let result = session.run(&shared.stop, |fb, fw, fh, dirty| {
                    shared.publish(fb, fw, fh, dirty);
                });
                if let Err(e) = result {
                    if !shared.stop.load(Ordering::SeqCst) {
                        tracing::warn!("单机推流中断: {e}");
                        if let Ok(mut error) = shared.error.lock() {
                            *error = Some(e.to_string());
                        }
                    }
                }
                shared.running.store(false, Ordering::SeqCst);
            }) {
            Ok(handle) => handle,
            Err(e) => {
                self.shared.running.store(false, Ordering::SeqCst);
                return Err(AppError::Io(format!("创建推流线程失败: {e}")));
            }
        };

        if let Ok(mut slot) = self.handle.lock() {
            *slot = Some(handle);
        }
        Ok(StreamInfo { width, height })
    }

    /// 停止推流并等待线程退出（读取超时 500ms，最多阻塞约 0.5s）
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.running.store(false, Ordering::SeqCst);
        let handle = self.handle.lock().ok().and_then(|mut slot| slot.take());
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    pub fn status(&self) -> StreamStatus {
        StreamStatus {
            running: self.shared.running.load(Ordering::SeqCst),
            error: self.shared.error.lock().ok().and_then(|e| e.clone()),
            width: self.shared.width.load(Ordering::SeqCst) as u16,
            height: self.shared.height.load(Ordering::SeqCst) as u16,
        }
    }

    /// 取走最新脏区帧；无新帧返回空。
    /// 返回 `[u32 seq][u16 x][u16 y][u16 w][u16 h][u16 fbW][u16 fbH][RGBA]`
    pub fn take_frame(&self) -> Vec<u8> {
        let batch = self
            .shared
            .frame
            .lock()
            .ok()
            .and_then(|mut frame| frame.pending.take());
        let Some(batch) = batch else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(16 + batch.rgba.len());
        out.extend_from_slice(&(batch.seq as u32).to_be_bytes());
        out.extend_from_slice(&batch.x.to_be_bytes());
        out.extend_from_slice(&batch.y.to_be_bytes());
        out.extend_from_slice(&batch.w.to_be_bytes());
        out.extend_from_slice(&batch.h.to_be_bytes());
        out.extend_from_slice(&batch.fb_width.to_be_bytes());
        out.extend_from_slice(&batch.fb_height.to_be_bytes());
        out.extend_from_slice(&batch.rgba);
        out
    }
}

impl Default for StreamState {
    fn default() -> Self {
        Self::new()
    }
}

impl Shared {
    /// 把本次更新的脏区合并进待取批次；若上一批未被取走，则扩大包围盒后重新拷贝，
    /// 保证前端每次拿到的都是当前帧缓冲的最新像素，不会丢区域。
    fn publish(&self, fb: &[u8], fb_width: u16, fb_height: u16, dirty: Dirty) {
        let rect = clamp_rect(dirty, fb_width, fb_height);
        if rect.w == 0 || rect.h == 0 {
            return;
        }
        let Ok(mut frame) = self.frame.lock() else {
            return;
        };
        let merged = match &frame.pending {
            Some(pending) if pending.fb_width == fb_width && pending.fb_height == fb_height => {
                dirty.union(Dirty {
                    x: pending.x,
                    y: pending.y,
                    w: pending.w,
                    h: pending.h,
                })
            }
            _ => dirty,
        };
        let merged = clamp_rect(merged, fb_width, fb_height);
        let rgba = copy_rect(fb, fb_width, merged);
        frame.seq += 1;
        frame.pending = Some(Batch {
            x: merged.x,
            y: merged.y,
            w: merged.w,
            h: merged.h,
            fb_width,
            fb_height,
            seq: frame.seq,
            rgba,
        });
    }
}

fn clamp_rect(rect: Dirty, width: u16, height: u16) -> Dirty {
    let x = rect.x.min(width);
    let y = rect.y.min(height);
    let w = rect.w.min(width.saturating_sub(x));
    let h = rect.h.min(height.saturating_sub(y));
    Dirty { x, y, w, h }
}

fn copy_rect(fb: &[u8], fb_width: u16, rect: Dirty) -> Vec<u8> {
    let stride = fb_width as usize * 4;
    let row_len = rect.w as usize * 4;
    let mut out = Vec::with_capacity(row_len * rect.h as usize);
    for row in 0..rect.h as usize {
        let off = (rect.y as usize + row) * stride + rect.x as usize * 4;
        out.extend_from_slice(&fb[off..off + row_len]);
    }
    out
}
