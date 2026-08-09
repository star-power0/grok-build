# Changelog

本文件记录 `star-power0/grok-build` 兼容性 fork 相对上游的修改。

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
