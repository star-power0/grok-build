# Grok Build 兼容性修复版

> 非官方 Apache-2.0 兼容性 fork。面向会返回非标准或稀疏 OpenAI 兼容流式协议的第三方中转站。

配套 GUI：[star-power0/grok-app](https://github.com/star-power0/grok-app)

下载：请前往 [Releases](https://github.com/star-power0/grok-build/releases) 获取 Windows x64 二进制包。配套 GUI 的下载地址见 [Grok App Releases](https://github.com/star-power0/grok-app/releases)。

## 本 fork 做了什么

本 fork 基于上游 `xai-org/grok-build`，上游 revision 记录在 `SOURCE_REV`。完整中文改动、适用范围、安装步骤和许可边界见 [FORK_CHANGES.md](./FORK_CHANGES.md)。

已包含的兼容修复：

- Responses 稀疏 SSE 帧：对任意自定义站点/模型的已证实缺失字段做回退补齐；VC 的 `deepseek-v4-flash` 只是首个实测样本，不是唯一适用对象。
- 非标准 Responses `ping` 心跳。
- Chat Completions 流式空 `finish_reason`。
- OpenAI Chat Completions / Responses 后端不接受工具结果图片块导致的 Agent 崩溃；“射”站点只是实测样本，修复按后端通用生效。
- Windows PTY harness：修复 Unix-only `process_has_exited_without_reap` 在 Windows 工作区的无条件导入，完整工作区不再因 `E0432` 中断编译。
- 兼容性默认值：Cursor 默认开启；Claude 默认关闭，需通过 `[compat.claude]` 或对应 `GROK_CLAUDE_*_ENABLED` 环境变量显式开启；Codex 当前仅提供 staged Sessions 单元。
- 三协议保真与安全降级：Responses 的 opaque input file/backend item 通过最终请求体位置恢复扩展字段；
  image/MCP/backend output、incomplete reason、stream lifecycle 可保留。Chat 兼容未建模 role/content，
  多 choice 不会拼接成单一回答。Messages 保留 redacted/multiple thinking 与未知合法 event/block/delta，
  同时拒绝已知类型的畸形 JSON，避免 opaque fallback 掩盖协议错误。
- 用户真实会话已确认 Chat Completions 与 Responses 的同会话续接、图片/文件识别传输和流式工具调用有改善。

正常标准协议帧仍优先走上游原有严格解析逻辑。以上是针对已覆盖帧形态的兼容修复，不代表 Chat Completions、Responses 与 Anthropic Messages 的所有合法扩展字段均可无损转发；跨协议无法安全表达的数据会变成可见 marker 而不是静默删除。**已知问题：部分第三方 Anthropic Messages 兼容端点在多轮或流式场景仍可能有协议问题，已记录为后续修复项。** 完整改动、测试矩阵与边界见 [FORK_CHANGES.md](./FORK_CHANGES.md)。

## 安装到 Grok App

1. 在本仓库 Releases 下载并解压 Windows 包；
2. 在 Grok App 设置中，将 CLI 路径指向解压目录中的 `grok.exe`；
3. 按原有方式添加自定义站点和模型。

## 上游说明

以下内容是 `xai-org/grok-build` 的上游 README，保留以便查阅上游构建、架构和许可信息。修改说明请优先阅读上方链接的 [FORK_CHANGES.md](./FORK_CHANGES.md)。

---

<div align="center">

<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://media.x.ai/v1/website/spacexai-symbol-white-transparent-0c31957f.png">
    <source media="(prefers-color-scheme: light)" srcset="https://media.x.ai/v1/website/spacexai-symbol-black-transparent-6435cf42.png">
    <img alt="SpaceXAI logo" src="https://media.x.ai/v1/website/spacexai-symbol-black-transparent-6435cf42.png" width="96">
  </picture>
  <br>
  Grok Build (<code>grok</code>)
</h1>

**Grok Build** is SpaceXAI's terminal-based AI coding agent. It runs as a
full-screen TUI that understands your codebase, edits files, executes shell
commands, searches the web, and manages long-running tasks — interactively,
headlessly for scripting/CI, or embedded in editors via the Agent Client
Protocol (ACP).

[Installing the released binary](#installing-the-released-binary) ·
[Building from source](#building-from-source) ·
[Documentation](#documentation) ·
[Repository layout](#repository-layout) ·
[Development](#development) ·
[Contributing](#contributing) ·
[License](#license)

![Grok Build TUI](https://media.x.ai/v1/website/universe-tui-screenshot-6f7a0837.png)

**Learn more about Grok Build at [x.ai/cli](https://x.ai/cli)**

This repository contains the Rust source for the `grok` CLI/TUI and its agent
runtime. It is synced periodically from the SpaceXAI monorepo.

A small `SOURCE_REV` file at the root records the full monorepo commit SHA
for the version of the code present in this tree.

</div>

---

## Installing the released binary

Prebuilt binaries are published for macOS, Linux, and Windows:

```sh
curl -fsSL https://x.ai/cli/install.sh | bash   # macOS / Linux / Git Bash
irm https://x.ai/cli/install.ps1 | iex          # Windows PowerShell
grok --version
```

See the [changelog](https://x.ai/build/changelog) for the latest fixes,
features, and improvements in each release.

## Building from source

Requirements:

- **Rust** — the toolchain is pinned by [`rust-toolchain.toml`](rust-toolchain.toml);
  `rustup` installs it automatically on first build.
- **[DotSlash](https://dotslash-cli.com)** — required so hermetic tools under
  [`bin/`](bin/) (notably [`bin/protoc`](bin/protoc)) can download and run.
  Install it and ensure `dotslash` is on your `PATH` **before** building:

  ```sh
  cargo install dotslash
  # or: prebuilt packages — https://dotslash-cli.com/docs/installation/
  /usr/bin/env dotslash --help   # sanity check
  ```

- **protoc** — proto codegen resolves [`bin/protoc`](bin/protoc) via DotSlash,
  or falls back to a `protoc` on `PATH` / `$PROTOC`.
- macOS and Linux are supported build hosts; Windows builds are best-effort
  and not currently tested from this tree.

```sh
cargo run -p xai-grok-pager-bin              # build + launch the TUI
cargo build -p xai-grok-pager-bin --release  # release binary: target/release/xai-grok-pager
cargo check -p xai-grok-pager-bin            # fast validation
```

The binary artifact is named `xai-grok-pager`; official installs ship it as
`grok`. On first launch it opens your browser to authenticate — see the
[authentication guide](crates/codegen/xai-grok-pager/docs/user-guide/02-authentication.md).

## Documentation

Full online documentation is available at
[docs.x.ai/build/overview](https://docs.x.ai/build/overview).

The user guide ships with the pager crate:
[`crates/codegen/xai-grok-pager/docs/user-guide/`](crates/codegen/xai-grok-pager/docs/user-guide/)
— getting started, keyboard shortcuts, slash commands, configuration, theming,
MCP servers, skills, plugins, hooks, headless mode, sandboxing, and more.

## Repository layout

| Path | Contents |
|------|----------|
| `crates/codegen/xai-grok-pager-bin` | Composition-root package; builds the `xai-grok-pager` binary |
| `crates/codegen/xai-grok-pager` | The TUI: scrollback, prompt, modals, rendering |
| `crates/codegen/xai-grok-shell` | Agent runtime + leader/stdio/headless entry points |
| `crates/codegen/xai-grok-tools` | Tool implementations (terminal, file edit, search, ...) |
| `crates/codegen/xai-grok-workspace` | Host filesystem, VCS, execution, checkpoints |
| `crates/codegen/...` | The rest of the CLI crate closure (config, MCP, markdown, sandbox, ...) |
| `crates/common/`, `crates/build/`, `prod/mc/` | Small shared leaf crates pulled in by the closure |
| `third_party/` | Vendored upstream source (Mermaid diagram stack) — see below |

> [!IMPORTANT]
> The root `Cargo.toml` (workspace members, dependency versions, lints,
> profiles) is **generated** — treat it as read-only. Prefer editing per-crate
> `Cargo.toml` files.

## Development

```sh
cargo check -p <crate>        # always target specific crates; full-workspace builds are slow
cargo test -p xai-grok-config # per-crate tests
cargo clippy -p <crate>       # lint config: clippy.toml at the repo root
cargo fmt --all               # rustfmt.toml at the repo root
```

## Contributing

> [!NOTE]
> External contributions are not accepted. See [`CONTRIBUTING.md`](CONTRIBUTING.md).

## License

First-party code in this repository is licensed under the **Apache License,
Version 2.0** — see [`LICENSE`](LICENSE).

Third-party and vendored code remains under its original licenses. See:

- [`THIRD-PARTY-NOTICES`](THIRD-PARTY-NOTICES) — crates.io / git dependencies,
  bundled UI themes, and **in-tree source ports** (including openai/codex and
  sst/opencode tool implementations)
- [`crates/codegen/xai-grok-tools/THIRD_PARTY_NOTICES.md`](crates/codegen/xai-grok-tools/THIRD_PARTY_NOTICES.md)
  — crate-local notice for the codex and opencode ports (license texts +
  Apache §4(b) change notice)
- [`third_party/NOTICE`](third_party/NOTICE) — vendored Mermaid-stack index
