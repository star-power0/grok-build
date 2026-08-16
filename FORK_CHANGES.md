# star-power0 Grok Build 兼容性修复说明

这是基于 [`xai-org/grok-build`](https://github.com/xai-org/grok-build) 的非官方 Apache-2.0 兼容性 fork。

- 上游基线：`SOURCE_REV` 中记录的 revision。
- 配套桌面端：[star-power0/grok-app](https://github.com/star-power0/grok-app)。
- 当前发布：`v0.2.120-star-power0.3`。
- 适用平台：当前仅提供 Windows x64 二进制包。

## 为什么需要这个 fork

部分第三方 OpenAI 兼容中转会省略协议中看似“零值”的字段，或返回与官方实现略有不同的流式帧。上游严格反序列化后会中断 ACP 会话，表现为 `-32603 serialization error` 或 Agent 崩溃。

本 fork 只在严格解析已经失败时执行窄范围兼容处理；标准上游帧保持原解析路径和语义。

## 本 fork 的修复

### 0. 三协议保真与安全降级（2026-08-13）

本轮将 Chat Completions、Responses 与 Anthropic Messages 的兼容目标从“能解析已知帧”扩展为：
标准字段保持原语义；兼容端点新增的合法 provider-bound 数据尽量原样保存；无法在目标协议安全
表达的数据必须留下可见降级标记，绝不静默丢掉工具调用、附件或 reasoning 因果。

- **Responses**：保留 image generation 结果、MCP/file-search 等 backend output item、
  `incomplete_details.reason`、MCP/image lifecycle；对闭合 upstream enum 不能承载的 input file
  和 backend item，在 typed 序列化后按 input 位置恢复原始 JSON，避免 extension 字段被截断。
  output-only 或无法作为 input 的 item 会生成可见 marker，而不是发送会导致 400 的原始对象。
- **Chat Completions**：未建模 role/content part 走 opaque 保留；多 choice stream 在发出任一候选
  delta 前明确失败，不把多个 choice 拼成一条回答；reasoning channel、unknown finish reason、
  malformed tool arguments 有明确路径。
- **Anthropic Messages**：redacted thinking、多 thinking block、unknown event/content block/delta
  均可保留，不会因合法扩展中断已输出内容；但已知类型缺必填字段仍是确定性 serialization error，
  不会被 opaque fallback 吞掉。opaque 判断按顶层 event、content block、stream delta 各自的
  discriminant 作用域执行，允许兼容端点跨上下文复用名称。
- **计数与工具安全**：Messages usage 溢出明确失败而不是饱和截断；不完整工具 arguments 只缓存，
  直到明确完成才形成可执行 tool call。Chat-state 的内存/令牌估算也会计入 opaque wire JSON，
  不把可回放的 inline file/media 错估为零；相关 `ContentPart::Opaque` 非穷尽 match 已补齐并有
  定向回归。完整 pager release 构建状态以本节所列验证与实际部署记录为准。

验证：Chat conversion 24 项、Responses conversion 45 项、Messages conversion 15 项、
Responses stream 24 项、Messages stream 22 项、Chat stream 12 项、client 44 项、actor 14 项
已通过；新增的 Messages opaque scope 类型回归 8 项通过。用户随后在真实软件中确认：Chat Completions 与
Responses 可在同一会话中更稳定地续接，图片/文件传输识别和流式工具调用均有改善。

#### 已知问题：Anthropic Messages（后续修复）

上述 fixture 覆盖不代表所有第三方 Anthropic Messages 兼容端点均已解决。用户实测仍发现部分
Messages 多轮或流式会话有协议问题。本 fork 将它列为待修 bug：后续应以实际失败帧补充 fixture 与
解析/重放路径；在修复前，不把 Messages 宣称为完全无损或完全兼容。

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

需要说明降级的边界：模型侧的工具结果按各协议的原生语义编码，Chat Completions /
Responses 的工具结果本身就是文本语义，因此图片改为文本摘要是协议内的正确表达，而不是
丢弃证据。原始富结果不会消失——桌面端 Host 现在把完整工具输出写入会话私有工件，UI 可
展开查看全文（见 grok-app 的 `session_tool_artifact`）。也就是说：模型看到符合其协议
的内容，用户仍能看到完整原始结果。

### 5. Windows 构建与兼容性默认值（2026-08-15）

- 修复 PTY 测试 harness 在 Windows 工作区无条件导入 Unix-only `process_has_exited_without_reap` 导致的 `E0432` 编译失败。
- Cursor 兼容性默认开启；Claude 兼容性默认关闭，需通过 `[compat.claude]` 或对应环境变量显式开启；Codex 当前只启用 staged `sessions` 单元，其他单元仍为保留字段。
- 该默认值变化只影响未显式配置的兼容性单元，显式 TOML、环境变量和远程设置仍按既有优先级解析。


1. 从本仓库 Releases 下载 `grok-cli-v0.2.120-star-power0.3-windows-x64.zip` 并解压；
2. 在 Grok App 的 CLI 路径设置中选择解压后的 `grok.exe`；
3. 从 [Grok App Releases](https://github.com/star-power0/grok-app/releases) 下载 GUI；
4. 在自定义站点中按原有方式配置模型与协议。

## 许可与商标

上游第一方代码采用 Apache License 2.0，修改和二进制发行保留原 LICENSE、版权声明、第三方 notices 与 `SOURCE_REV`。本 fork 与 xAI、SpaceXAI 没有隶属、授权或背书关系。`Grok`、`Grok Build`、`xAI`、`SpaceXAI` 等名称仅用于说明兼容性与代码来源。
