// 大屏查看模式：覆盖层显示单台设备画面，支持全部屏/单屏整屏显示、局部放大、截图、录屏。
// 渲染：离屏 canvas 保存设备原始分辨率的完整帧，可见 canvas 按视图裁切/缩放绘制。
// 帧传输：VNC/RFB 推流，invoke 拉取只含脏区的 RGBA 二进制并直接 putImageData。
import { useCallback, useEffect, useRef, useState } from "react";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import { saveMp4, savePng, streamPoll, streamStart, streamStatus, streamStop } from "@/services/deviceService";
import { isTauri } from "@/lib/ipc";
import { Button } from "@/components/ui/button";
import { StatusBadge } from "@/components/device/StatusBadge";
import { Camera, LayoutGrid, Video, X, ZoomIn } from "lucide-react";

/** 脏区二进制头长度：seq/x/y/w/h/fbW/fbH */
const FRAME_HEADER_BYTES = 16;
/** 无新帧时的轮询间隔（毫秒），服务端更新间隔约 25ms */
const POLL_INTERVAL_MS = 8;
const MAX_ZOOM = 4;
const ZOOM_STEP = 0.25;
/** 单块屏幕基准宽高比（16:9），用于按整幅比例推算屏幕数量 */
const SCREEN_ASPECT = 16 / 9;

function screenCount(iw: number, ih: number): number {
  return Math.min(4, Math.max(1, Math.round(iw / ih / SCREEN_ASPECT)));
}
function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}
function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}
function fmtTime(s: number): string {
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}
/** 运行时探测支持的 MP4 mime；只接受 MP4 */
function pickMp4Mime(): string | null {
  if (typeof MediaRecorder === "undefined") return null;
  const candidates = ["video/mp4;codecs=avc1.42E01E", "video/mp4;codecs=avc1", "video/mp4;codecs=h264", "video/mp4"];
  return candidates.find((m) => MediaRecorder.isTypeSupported(m)) ?? null;
}

type ViewMode = "all" | "single";
interface View {
  mode: ViewMode;
  screen: number;
  zoom: number;
  cx: number | null;
  cy: number | null;
}
interface FrameSource {
  source: CanvasImageSource;
  w: number;
  h: number;
}

export function BigScreen() {
  const deviceId = useWorkbenchStore((s) => s.bigscreenDeviceId);
  const devices = useWorkbenchStore((s) => s.devices);
  const exitBigScreen = useWorkbenchStore((s) => s.exitBigScreen);
  const device = deviceId != null ? devices.find((d) => d.device_id === deviceId) ?? null : null;

  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const frameRef = useRef<FrameSource | null>(null);
  const viewRef = useRef<View>({ mode: "all", screen: 0, zoom: 1, cx: null, cy: null });
  const drawInfoRef = useRef({ sx: 0, sy: 0, vw: 1, vh: 1 });
  const draggingRef = useRef(false);
  const movedRef = useRef(false);
  const lastPosRef = useRef({ x: 0, y: 0 });

  const [viewUi, setViewUi] = useState({ mode: "all" as ViewMode, screen: 0, zoom: 1 });
  const [recording, setRecording] = useState(false);
  const [recSeconds, setRecSeconds] = useState(0);
  const [hint, setHint] = useState<string | null>(null);
  const [streamError, setStreamError] = useState<string | null>(null);
  const [retryKey, setRetryKey] = useState(0);
  const [message, setMessage] = useState<{ text: string; type: "success" | "error" } | null>(null);
  const msgTimerRef = useRef<number | null>(null);
  const recorderRef = useRef<MediaRecorder | null>(null);
  const chunksRef = useRef<Blob[]>([]);
  const recTimerRef = useRef<number | null>(null);
  const frameTimesRef = useRef<number[]>([]);
  const [stats, setStats] = useState({ fps: 0, w: 0, h: 0 });

  const showMessage = useCallback((text: string, type: "success" | "error" = "success") => {
    setMessage({ text, type });
    if (msgTimerRef.current != null) clearTimeout(msgTimerRef.current);
    msgTimerRef.current = window.setTimeout(() => setMessage(null), 3000);
  }, []);
  const syncUi = useCallback(() => {
    const v = viewRef.current;
    setViewUi({ mode: v.mode, screen: v.screen, zoom: v.zoom });
  }, []);

  /** 绘制：目标区域（整图或选中屏）→ 可视源区域（缩放/平移）→ 满 canvas */
  const draw = useCallback(() => {
    const canvas = canvasRef.current;
    const cur = frameRef.current;
    if (!canvas || !cur) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const iw = cur.w;
    const ih = cur.h;
    const view = viewRef.current;
    const sc = screenCount(iw, ih);
    // 目标区域
    let rx = 0;
    let rw = iw;
    if (view.mode === "single") {
      const sw = iw / sc;
      rx = view.screen * sw;
      rw = sw;
    }
    const ry = 0;
    const rh = ih;
    // canvas 像素 = 目标区域尺寸
    const cw = Math.round(rw);
    const ch = Math.round(rh);
    if (canvas.width !== cw) canvas.width = cw;
    if (canvas.height !== ch) canvas.height = ch;
    // 可视源区域（缩放/平移）
    const vw = rw / view.zoom;
    const vh = rh / view.zoom;
    const cx = view.cx ?? rx + rw / 2;
    const cy = view.cy ?? ry + rh / 2;
    const sx = clamp(cx - vw / 2, rx, rx + rw - vw);
    const sy = clamp(cy - vh / 2, ry, ry + rh - vh);
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, cw, ch);
    ctx.drawImage(cur.source, sx, sy, vw, vh, 0, 0, cw, ch);
    drawInfoRef.current = { sx, sy, vw, vh };
    // CSS contain
    const wrap = wrapRef.current;
    if (wrap) {
      const cs = Math.min(wrap.clientWidth / cw, wrap.clientHeight / ch);
      canvas.style.width = `${Math.round(cw * cs)}px`;
      canvas.style.height = `${Math.round(ch * cs)}px`;
    }
  }, []);

  const setView = useCallback(
    (v: Partial<View>) => {
      Object.assign(viewRef.current, v);
      syncUi();
      draw();
    },
    [syncUi, draw],
  );

  /** 全部屏幕 */
  const showAll = useCallback(() => {
    setView({ mode: "all", screen: 0, zoom: 1, cx: null, cy: null });
    setHint(null);
  }, [setView]);

  /** 单屏：从全部屏进入显示主屏；已在单屏则循环切换到下一屏 */
  const showSingle = useCallback(() => {
    const cur = frameRef.current;
    const sc = cur ? screenCount(cur.w, cur.h) : 1;
    const v = viewRef.current;
    if (v.mode !== "single") {
      setView({ mode: "single", screen: 0, zoom: 1, cx: null, cy: null });
    } else {
      setView({ screen: (v.screen + 1) % sc, zoom: 1, cx: null, cy: null });
    }
    setHint(sc > 1 ? "单屏：点「单屏」切换屏幕，点击画面选屏，滚轮放大看细节" : "单屏：滚轮放大看细节，拖拽平移");
  }, [setView]);

  // 进入大屏：建立 VNC 推流并轮询脏区帧；退出时停止推流并恢复总览
  useEffect(() => {
    if (deviceId == null) return;
    let cancelled = false;
    frameRef.current = null;
    frameTimesRef.current = [];

    const off = document.createElement("canvas");
    const offCtx = off.getContext("2d");
    let statusTimer: number | null = null;

    const recordFrame = (w: number, h: number) => {
      const now = Date.now();
      const times = frameTimesRef.current;
      times.push(now);
      while (times.length && now - times[0] > 1000) times.shift();
      setStats({ fps: times.length, w, h });
    };

    const loop = async () => {
      while (!cancelled) {
        let buf: ArrayBuffer | null = null;
        try {
          buf = await streamPoll();
        } catch {
          /* IPC 暂不可用，稍后重试 */
        }
        if (cancelled) return;
        if (buf && buf.byteLength >= FRAME_HEADER_BYTES) {
          // 兼容 WebView 把二进制响应暴露为 ArrayBuffer 或 Uint8Array 两种情况
          const raw: ArrayBuffer =
            buf instanceof ArrayBuffer ? buf : (buf as unknown as Uint8Array).slice().buffer;
          const header = new DataView(raw);
          const x = header.getUint16(4);
          const y = header.getUint16(6);
          const w = header.getUint16(8);
          const h = header.getUint16(10);
          const fbW = header.getUint16(12);
          const fbH = header.getUint16(14);
          if (w > 0 && h > 0 && offCtx && fbW > 0 && fbH > 0) {
            if (off.width !== fbW || off.height !== fbH) {
              off.width = fbW;
              off.height = fbH;
            }
            const pixels = new Uint8ClampedArray(raw, FRAME_HEADER_BYTES, w * h * 4);
            offCtx.putImageData(new ImageData(pixels, w, h), x, y);
            frameRef.current = { source: off, w: fbW, h: fbH };
            recordFrame(fbW, fbH);
            draw();
          }
        }
        await sleep(POLL_INTERVAL_MS);
      }
    };

    const init = async () => {
      const res = await streamStart(deviceId);
      if (cancelled) {
        void streamStop();
        return;
      }
      if (!res.ok || !res.data) {
        setStreamError(res.error?.message ?? "无法建立推流连接");
        return;
      }
      off.width = res.data.width;
      off.height = res.data.height;
      frameRef.current = { source: off, w: off.width, h: off.height };
      draw();
      // 线程异常退出时提示并恢复总览，避免停在黑屏
      statusTimer = window.setInterval(async () => {
        const s = await streamStatus();
        if (!cancelled && s.ok && s.data && !s.data.running) {
          setStreamError(s.data.error ?? "推流已断开");
          void streamStop();
        }
      }, 1000);
      void loop();
    };
    void init();

    return () => {
      cancelled = true;
      if (statusTimer != null) clearInterval(statusTimer);
      void streamStop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [deviceId, retryKey]);

  // 容器尺寸变化时重算 contain
  useEffect(() => {
    const wrap = wrapRef.current;
    if (!wrap) return;
    const ro = new ResizeObserver(() => draw());
    ro.observe(wrap);
    draw();
    return () => ro.disconnect();
  }, [deviceId, draw]);

  const stopRecording = useCallback(() => {
    if (recTimerRef.current != null) {
      clearInterval(recTimerRef.current);
      recTimerRef.current = null;
    }
    recorderRef.current?.stop();
    recorderRef.current = null;
  }, []);

  const handleExit = useCallback(() => {
    if (recording) stopRecording();
    exitBigScreen();
  }, [recording, stopRecording, exitBigScreen]);

  // ESC 退出
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") handleExit();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [handleExit]);

  const capturePng = useCallback(async () => {
    const canvas = canvasRef.current;
    if (!canvas || !frameRef.current) {
      showMessage("暂无画面可截取", "error");
      return;
    }
    canvas.toBlob(async (blob) => {
      if (!blob) return;
      const buf = new Uint8Array(await blob.arrayBuffer());
      const r = await savePng(device?.device_name ?? "device", buf);
      if (r.ok && r.data) showMessage(`已保存截图：${r.data}`, "success");
      else showMessage(r.error?.message ?? "保存截图失败", "error");
    }, "image/png");
  }, [device, showMessage]);

  const toggleRecording = useCallback(() => {
    if (recording) {
      stopRecording();
      return;
    }
    const canvas = canvasRef.current;
    if (!canvas || !frameRef.current) {
      showMessage("暂无画面，等待首帧后再录屏", "error");
      return;
    }
    const mime = pickMp4Mime();
    if (!mime) {
      showMessage("当前 WebView2 不支持 MP4 录制，请升级 WebView2 Runtime", "error");
      return;
    }
    try {
      const stream = canvas.captureStream();
      const rec = new MediaRecorder(stream, { mimeType: mime });
      chunksRef.current = [];
      rec.ondataavailable = (e) => {
        if (e.data.size > 0) chunksRef.current.push(e.data);
      };
      rec.onstop = async () => {
        const blob = new Blob(chunksRef.current, { type: "video/mp4" });
        chunksRef.current = [];
        const buf = new Uint8Array(await blob.arrayBuffer());
        const r = await saveMp4(device?.device_name ?? "device", buf);
        if (r.ok && r.data) showMessage(`已保存录屏：${r.data}`, "success");
        else showMessage(r.error?.message ?? "保存录屏失败", "error");
        setRecording(false);
        setRecSeconds(0);
      };
      rec.start();
      recorderRef.current = rec;
      setRecording(true);
      setRecSeconds(0);
      recTimerRef.current = window.setInterval(() => setRecSeconds((s) => s + 1), 1000);
    } catch (e) {
      showMessage(`启动录屏失败：${String(e)}`, "error");
    }
  }, [recording, stopRecording, device, showMessage]);

  // ---- 鼠标交互：点击选屏 / 滚轮缩放 / 拖拽平移 ----
  const onPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    draggingRef.current = true;
    movedRef.current = false;
    lastPosRef.current = { x: e.clientX, y: e.clientY };
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  };

  const onPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!draggingRef.current) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const cur = frameRef.current;
    if (!cur) return;
    const rect = canvas.getBoundingClientRect();
    const k = rect.width > 0 ? canvas.width / rect.width : 1;
    const dxCss = e.clientX - lastPosRef.current.x;
    const dyCss = e.clientY - lastPosRef.current.y;
    if (Math.abs(dxCss) > 3 || Math.abs(dyCss) > 3) movedRef.current = true;
    lastPosRef.current = { x: e.clientX, y: e.clientY };
    const view = viewRef.current;
    if (view.zoom <= 1) return; // 未放大无需平移
    const info = drawInfoRef.current;
    const iw = cur.w;
    const ih = cur.h;
    view.cx = clamp((view.cx ?? iw / 2) - (dxCss * k * info.vw) / canvas.width, 0, iw);
    view.cy = clamp((view.cy ?? ih / 2) - (dyCss * k * info.vh) / canvas.height, 0, ih);
    draw();
  };

  const onPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const wasDragging = movedRef.current;
    draggingRef.current = false;
    movedRef.current = false;
    try {
      (e.target as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      /* ignore */
    }
    if (wasDragging) return;
    const canvas = canvasRef.current;
    const cur = frameRef.current;
    if (!canvas || !cur) return;
    const rect = canvas.getBoundingClientRect();
    const k = rect.width > 0 ? canvas.width / rect.width : 1;
    const px = (e.clientX - rect.left) * k;
    const py = (e.clientY - rect.top) * k;
    const info = drawInfoRef.current;
    const ix = info.sx + (px * info.vw) / canvas.width;
    const iy = info.sy + (py * info.vh) / canvas.height;
    const sc = screenCount(cur.w, cur.h);
    const view = viewRef.current;
    if (view.mode === "all" && sc > 1) {
      // 全部屏点击：选中点击位置所在的屏，整屏显示
      const sw = cur.w / sc;
      const idx = clamp(Math.floor(ix / sw), 0, sc - 1);
      setView({ mode: "single", screen: idx, zoom: 1, cx: null, cy: null });
      setHint("单屏：点「单屏」切换屏幕，滚轮放大看细节，「全部屏幕」返回");
    } else {
      // 单屏/单屏设备点击：以点击点为中心放大（再点回到整屏用「单屏」）
      const nz = view.zoom >= MAX_ZOOM ? 1 : Math.min(MAX_ZOOM, view.zoom + 1);
      setView({ zoom: nz, cx: ix, cy: iy });
    }
  };

  const onWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    e.preventDefault();
    const view = viewRef.current;
    const nz = clamp(view.zoom + (e.deltaY < 0 ? ZOOM_STEP : -ZOOM_STEP), 1, MAX_ZOOM);
    setView({ zoom: nz });
    setHint(null);
  };

  if (!isTauri()) {
    return (
      <div className="fixed inset-0 z-50 flex flex-col items-center justify-center gap-3 bg-black text-white">
        <div className="text-sm text-red-300">大屏查看需在桌面端运行</div>
        <Button variant="secondary" size="sm" onClick={exitBigScreen}>
          退出
        </Button>
      </div>
    );
  }

  if (deviceId == null) return null;

  const sc = stats.w > 0 ? screenCount(stats.w, stats.h) : 1;

  return (
    <div className="fixed inset-0 z-50 flex flex-col bg-black text-white">
      {/* 顶部常驻工具栏 */}
      <div className="flex items-center justify-between gap-3 border-b border-white/10 bg-black/70 px-4 py-2 backdrop-blur">
        <div className="flex min-w-0 items-center gap-3">
          <span className="truncate text-sm font-medium">{device?.device_name ?? "未知设备"}</span>
          {device && <span className="text-xs text-white/50">{device.ip_address}</span>}
          {device && <StatusBadge status={device.status} />}
          <span className="text-xs text-white/60">
            {viewUi.mode === "single" ? `单屏 ${viewUi.screen + 1}/${sc}` : "全部屏幕"}
            {viewUi.zoom > 1 ? ` · ${viewUi.zoom.toFixed(2)}x` : ""}
          </span>
        </div>
        <div className="flex items-center gap-2">
          <Button variant="ghost" size="sm" className="text-white hover:bg-white/10" onClick={showAll}>
            <LayoutGrid className="mr-1 h-4 w-4" />
            全部屏幕
          </Button>
          <Button variant="ghost" size="sm" className="text-white hover:bg-white/10" onClick={showSingle}>
            <ZoomIn className="mr-1 h-4 w-4" />
            单屏
          </Button>
          <Button variant="ghost" size="sm" className="text-white hover:bg-white/10" onClick={capturePng}>
            <Camera className="mr-1 h-4 w-4" />
            截屏
          </Button>
          <Button
            variant="ghost"
            size="sm"
            className={recording ? "text-red-400 hover:bg-white/10" : "text-white hover:bg-white/10"}
            onClick={toggleRecording}
          >
            <Video className="mr-1 h-4 w-4" />
            {recording ? `停止 ${fmtTime(recSeconds)}` : "录屏"}
          </Button>
          <Button variant="ghost" size="sm" className="text-white hover:bg-white/10" onClick={handleExit}>
            <X className="mr-1 h-4 w-4" />
            退出
          </Button>
        </div>
      </div>

      {/* 画面区 */}
      <div ref={wrapRef} className="relative flex flex-1 items-center justify-center overflow-hidden">
        <canvas
          ref={canvasRef}
          className="block touch-none"
          style={{ cursor: viewUi.zoom > 1 ? "grab" : "crosshair" }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
          onWheel={onWheel}
        />
        {hint && (
          <div className="pointer-events-none absolute left-1/2 top-4 -translate-x-1/2 rounded-md bg-black/60 px-3 py-1.5 text-xs text-white/80">
            {hint}
          </div>
        )}
        {stats.w === 0 && !streamError && (
          <div className="absolute inset-0 flex items-center justify-center text-sm text-white/40">等待画面…</div>
        )}
        {streamError && (
          <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-black/80 px-6 text-center">
            <div className="max-w-lg text-sm text-red-300">推流失败：{streamError}</div>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                setStats({ fps: 0, w: 0, h: 0 });
                setStreamError(null);
                setRetryKey((k) => k + 1);
              }}
            >
              重试推流
            </Button>
          </div>
        )}
      </div>

      {/* 底部状态条：推流模式 / 实时帧率 / 分辨率 */}
      <div className="flex items-center justify-end gap-4 border-t border-white/10 bg-black/70 px-4 py-1 font-mono text-xs text-white/70">
        <span className="text-white/50">VNC 推流</span>
        <span className={stats.fps >= 15 ? "text-emerald-400" : "text-amber-400"}>{stats.fps} FPS</span>
        <span>{stats.w > 0 ? `${stats.w}×${stats.h}` : "—"}</span>
      </div>

      {message && (
        <div
          className={`pointer-events-none absolute bottom-10 left-1/2 -translate-x-1/2 rounded-md px-4 py-2 text-sm text-white shadow-lg ${
            message.type === "error" ? "bg-red-600/90" : "bg-emerald-600/90"
          }`}
        >
          {message.text}
        </div>
      )}
    </div>
  );
}
