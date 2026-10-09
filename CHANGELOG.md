## [1.0.50-star-power0.4] - 2026-10-09

### Fixed
- **API 426 Upgrade Required**: aligned base version to 1.0.50 (`1.0.50-star-power0.4`), completely resolving xAI official backend 426 minimum version enforcement (which required CLI >= 1.0.13).
- **Windows clipboard concurrency**: cherry-picked upstream exclusive locking protection for `arboard` operations on Windows, preventing sporadic clipboard collision and deadlocks during rapid copy-paste actions.

### Changed
- Preserved all custom fork capabilities (three-protocol preservation, sparse SSE frame tolerance for DeepSeek/third-party OpenAI relays, PTY/NUL compatibility).

## [0.2.120-star-power0.3] - 2026-08-15

### Fixed
- **Windows workspace compilation**: gated the Unix-only `process_has_exited_without_reap` import in the PTY harness, removing the Windows `E0432` unresolved-import failure.
- **Windows test compilation**: gated Unix-only login-environment capture tests with their Unix-only helper, so the `xai-grok-tools` test crate no longer references a function absent on Windows.

### Changed
- **Compatibility defaults**: Cursor compatibility remains enabled by default; Claude compatibility is now disabled by default until explicitly enabled; Codex keeps only the staged sessions cell enabled because the other cells do not yet have runtime consumers.
- Retained the `.2` protocol-preservation and safe-degradation behavior for Responses, Chat Completions, and Anthropic Messages, with the documented Messages compatibility boundary.

### Validation boundary
- Windows workspace `cargo check` is the compile gate for this release. Some Windows test binaries cannot start in the current environment (`STATUS_ENTRYPOINT_NOT_FOUND`), so that limitation is not reported as a passing test run.

## [0.2.120-star-power0.1] - 2026-08-09

基于上游 revision `d6937fe255dce4133c3d000a50f9cb94de12f06f`。

### Fixed

- **Responses 稀疏 SSE 帧兼容**：严格解析失败后的回退路径会补齐已证实会被某些 OpenAI 兼容中转省略、但解析器要求的字段：早期生命周期快照字段、`output_text.annotations` 与终态 usage detail 对象。适用于任意返回同类稀疏帧的自定义站点与模型；VC 的 `deepseek-v4-flash` 仅为首个实测样本。
- **Responses ping 心跳兼容**：跳过非标准 `{"type":"ping"}` 心跳，避免其被当成标准 Responses 事件而中断 ACP 会话。
- **Chat Completions 空 finish_reason**：将流式非终止 chunk 的空字符串 `finish_reason` 视为未提供，未知非空值仍保留错误行为。
- **工具结果图片块后端兼容**：OpenAI Chat Completions 与 Responses 的工具结果图片块降级为文本摘要，避免严格网关返回 400 并导致 Agent 崩溃；Anthropic Messages 保留图片块。“射”站点仅为该通用后端问题的实测样本。

### Changed

- 新增中文 fork 首页、完整修改说明与 GUI/CLI 配套下载步骤。
- 忽略 Windows shell 误生成的 `NUL` 设备文件。
