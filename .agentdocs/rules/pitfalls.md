# 高频陷阱

记录真实发生过的坑，只写有复用价值的。每条必须能回答：怎么发现、为什么会这样、以后怎么避免。

| 症状 | 根因 | 预防 | 关联文件 |
| --- | --- | --- | --- |
| 单机大屏帧率只有 5–10fps，放大后模糊/截断 | WebAPI `/framebuffer` 每次都要 JPEG 编码整幅图，抓帧频率受编码耗时限制 | 单机大屏改用 VNC/RFB 推流（`veyon_stream_*`），只传脏区；总览继续用 WebAPI | `src-tauri/src/veyon/rfb.rs`、`src/components/bigscreen/BigScreen.tsx` |
| RFB 握手成功、收到 ServerInit 后立刻报「未知的 RFB 消息类型: 41」并断开 | 41 是 Veyon 私有 `FeatureMessage`，不是标准 RFB 消息 | 读到 41 时继续读一个 `VariantArrayMessage` 并丢弃，保持消息边界 | `src-tauri/src/veyon/rfb.rs` |
| 单机推流帧率达不到 60fps | UltraVNC 服务端 `MaxCPU=100` 时强制 `MIN_UPDATE_INTERVAL=25ms`，上限约 40fps | 不修改被管端的前提下按 25–40fps 预期；不要用 60fps 作为验收标准 | `.agentdocs/rules/veyon-integration.md` |
| 源码只有几 MB，磁盘却被占用几十 GB；`%LOCALAPPDATA%\Temp` 下出现多个 `livemon-*-target` | 每次构建使用不同的临时 `CARGO_TARGET_DIR`，每个目录都是一套完整 Rust 编译缓存（debug/release、rlib/rmeta、PDB），互不复用 | 默认使用项目内 `target`；确需外置时固定同一个目录，不要按构建批次新建；需要回收空间时用 `cargo clean`，不要动辄手动删除 | `src-tauri/target`、`manager/src-tauri/target` |

## 记录规范

- 症状写现象，不写猜测；根因写已验证的结论
- 预防要可执行（改哪个文件、跑哪个命令），不写「注意一下」
- 问题修好后若已有 ADR 覆盖，在相关列同时引用 ADR 编号
