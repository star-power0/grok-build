# star-power0 Grok Build 兼容性修复说明

这是基于 [`xai-org/grok-build`](https://github.com/xai-org/grok-build) 的非官方 Apache-2.0 兼容性 fork。

- 上游基线：`SOURCE_REV` 中记录的 revision。
- 配套桌面端：[star-power0/grok-app](https://github.com/star-power0/grok-app)。
- 当前发布：`v0.2.120-star-power0.1`。
- 适用平台：当前仅提供 Windows x64 二进制包。

## 为什么需要这个 fork

部分第三方 OpenAI 兼容中转会省略协议中看似“零值”的字段，或返回与官方实现略有不同的流式帧。上游严格反序列化后会中断 ACP 会话，表现为 `-32603 serialization error` 或 Agent 崩溃。

本 fork 只在严格解析已经失败时执行窄范围兼容处理；标准上游帧保持原解析路径和语义。

## 本 fork 的修复

### 1. Responses 稀疏流式帧兼容

适用于**任意**自定义站点与模型，只要其 Responses SSE 返回下列已证实的稀疏形状，不限于 VC 或 `deepseek-v4-flash`：

- 早期 `response.created` 缺少 `sequence_number` 或 `response.created_at`；
- 文本输出项 `type: "output_text"` 缺少空的 `annotations`；
- `response.completed` 的 `usage` 缺少零值 detail 对象。

处理方式是仅补充解析器要求、且下游不依赖的中性默认值。它不会强制任何站点使用 Responses 协议，也不会改变正常 Responses 帧。

VC 的 `deepseek-v4-flash` 是该问题的首个实测样本，修复机制本身是通用的。

### 2. Responses 非标准 ping 心跳

跳过仅包含 `type: "ping"` 的非标准 Responses 心跳帧，避免严格事件解析终止整个会话。正常错误帧和 HTTP 错误不会被吞掉。

### 3. Chat Completions 空 finish_reason

将流式非终止 chunk 的空字符串 `finish_reason: ""` 视为未提供；未知的非空结束原因仍然报错。

### 4. 工具结果图片块兼容

部分 OpenAI Chat Completions / Responses 网关不接受工具结果中的图片内容块，会返回 400 并造成 Agent 崩溃。此修复对所有对应后端生效，而不是特定于“射”站点：

- OpenAI Chat Completions 和 Responses：将工具结果图片降级为文本摘要；
- Anthropic Messages：保留原始工具结果图片块。

“射”站点只是该通用后端兼容问题的实测样本。

## 与 Grok App 配套使用

1. 从本仓库 Releases 下载 `grok-build-v0.2.120-star-power0.1-windows-x64.zip` 并解压；
2. 在 Grok App 的 CLI 路径设置中选择解压后的 `grok.exe`；
3. 从 [Grok App Releases](https://github.com/star-power0/grok-app/releases) 下载 GUI；
4. 在自定义站点中按原有方式配置模型与协议。

## 许可与商标

上游第一方代码采用 Apache License 2.0，修改和二进制发行保留原 LICENSE、版权声明、第三方 notices 与 `SOURCE_REV`。本 fork 与 xAI、SpaceXAI 没有隶属、授权或背书关系。`Grok`、`Grok Build`、`xAI`、`SpaceXAI` 等名称仅用于说明兼容性与代码来源。
