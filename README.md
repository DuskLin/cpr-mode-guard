# CPR Mode Guard

本版支持 CPR 3.70.0 至 3.71.0 正式版。CPR 3.68.1 请保留 [v0.1.5](https://github.com/DuskLin/cpr-mode-guard/releases/tag/v0.1.5)。升级前请备份配置和实例数据。

在 Codex Proxy RS 中独立禁用或放行 Ultra 和 Persistent。受限请求在选路和选号前返回 400，提示文字可在插件设置中修改。

## 安装

1. 在 [GitHub Releases](https://github.com/DuskLin/cpr-mode-guard/releases/latest) 下载与**网关运行环境**匹配的 `.tar.gz` 安装包和同名 `.sha256` 文件。Docker 部署按容器系统与架构选包。
2. 在下载目录运行 `shasum -a 256 -c 安装包文件名.tar.gz.sha256`，核对校验结果。
3. 在 CPR 的「插件管理」里选择「安装」→「上传包」，核对发布者 `dusklin`、名称、版本、平台和摘要，确认信任后安装。插件与宿主使用相同的系统身份运行。
4. 打开「Codex 模式限制」→「设置」调整开关和提示，在「高级设置」中按需限定 Client Key、账号分组和模型。确认实例状态为运行中。

也可以在 CPR 的「插件管理」中选择 GitHub 安装，仓库填 `DuskLin/cpr-mode-guard`，标签留空选择最新稳定版。公开仓库无需配置下载凭据。

| 网关运行环境 | 安装包名称后缀 |
| --- | --- |
| Linux x86-64 | `x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM64 | `aarch64-unknown-linux-gnu.tar.gz` |
| macOS Apple Silicon | `aarch64-apple-darwin.tar.gz` |

支持 CPR 正式版 `>=3.70.0, <=3.71.0`，使用清单 v2、RPC v9 和中间件 v7。Linux 包面向 glibc 环境。仍使用 CPR 3.66.0-rc.1 至 rc.3 时，请保留 [v0.1.2](https://github.com/DuskLin/cpr-mode-guard/releases/tag/v0.1.2)。

## 选择生效的 API 密钥

**首次安装在兼容宿主上会自动启用，默认覆盖所有 Key 和模型。** 在「插件管理」打开「Codex 模式限制」→「设置」→「高级设置」，找到「请求中间件 · 请求开始」。按下表调整后点击「保存设置」。

| 需要的范围 | 操作 |
| --- | --- |
| 仅指定的多个 Key | 打开请求中间件，选择「自定义范围」（3.70.0 取消勾选「应用于所有请求」），在「API密钥」中多选。只按 Key 筛选时，账号分组和模型范围留空 |
| 所有 Key | 打开请求中间件，选择「所有请求」（3.70.0 勾选「应用于所有请求」）。以后新建的 Key 也会生效 |
| 所有 Key 都不拦截 | 关闭「请求中间件 · 请求开始」。若希望暂时放行并保留已选 Key，直接停用插件，恢复时再启用 |

同一列表内选中任意一个 Key 即可命中。如果同时限制账号分组或模型，请求还需满足这些条件。**清空密钥列表表示不限制 Key**，不要用清空列表来关闭拦截。

## 选择禁用的模式和提示

在「插件参数」中分别配置两个模式。它们共用上面选择的 Key 范围。

| 设置 | 配置字段 | 默认值 |
| --- | --- | --- |
| 禁用 Ultra | `blockUltra` | 开启 |
| 禁用 Persistent | `blockPersistent` | 关闭 |
| 拒绝提示 | `errorMessage` | 当前模式 {{reasoning_effort}} 已被禁止，请切换其他推理档位。 |

开关打开表示禁止，关闭表示放行。两个开关独立生效。放行后仍遵守网关和模型自身的权限策略。

提示模板支持 `{{reasoning_effort}}`、`{{ reasoning_effort }}` 和 ``{{ `reasoning_effort` }}``，会替换为 Ultra 或 Persistent。也可以只填固定提示。文案直接发给客户端，请勿填写敏感信息。

例如，保存以下配置后，使用 Persistent 的客户端会收到「当前模式 Persistent 已被禁止。」

```json
{
  "blockUltra": true,
  "blockPersistent": true,
  "errorMessage": "当前模式 {{reasoning_effort}} 已被禁止。"
}
```

## 适用范围

插件只处理外部 `/v1/responses` 生成请求。它按 [CPR 的主线程预设语义](https://github.com/zyycn/codex-proxy-rs/blob/8f13e01dc723aa819475e921c8bc2655e00089af/backend/crates/gateway-protocol/src/openai/codex.rs#L194-L202) 解析轮次元数据。

- HTTP 和 SSE 优先读取 `x-codex-turn-metadata` 请求头。WebSocket 优先读取当前帧 `client_metadata` 内的同名字段，握手头仅在宿主提供的首次请求可用。
- 只匹配元数据中的 `reasoning_effort`。带非空 `subagent_kind` 的子代理、普通 XHigh、Max 以及缺少可识别元数据的请求放行。插件不根据正文推理强度、消息历史或加速档位推断模式。
- HTTP 和 SSE 拒绝时返回 400 JSON。WebSocket 返回一组本地事件，从 `response.created` 到状态为 400 的 `error`。两条路径均使用 `error.code = codex_mode_blocked`，提示位于 `error.message`。
- 客户端或中间代理可以删除或修改元数据。需要控制实际资源用量时，请同时设置网关并发或预算限制。

## 接入 Sub2API

从 v0.1.2 开始，受限预设返回 HTTP 400，WebSocket 的错误事件也使用 400。错误类型为 `invalid_request_error`，错误码仍是 `codex_mode_blocked`。这样可以避免 Sub2API 默认的 OpenAI 403 账号冷却和换号逻辑。

原生 Responses 路径会保留错误码和提示。启用 OpenAI 透传时，Sub2API 可能将提示替换为通用文案。需要显示原提示时，可以在 Sub2API 中为 OpenAI 设置错误透传规则，同时匹配状态码 `400` 和关键词 `codex_mode_blocked`，开启状态码和响应体透传。自定义临时不可调度规则、池模式重试列表和提示中的限流关键词仍可能影响处理结果。

## 提交前检查

首次克隆后在仓库根目录执行一次，启用本仓库的提交钩子。

```sh
git config --local core.hooksPath .githooks
```

每次提交前，钩子将暂存内容导出到临时目录并执行 `cargo build --locked --release --all-targets`，编译失败会中止提交。未暂存的修改不参与检查。可用 `git hook run pre-commit` 单独验证暂存内容。

## 持续集成与发布

[GitHub Actions](https://github.com/DuskLin/cpr-mode-guard/actions/workflows/ci.yml) 在推送到 `main`、提交或更新 PR、推送 `v*` 标签和手动运行时，检查格式，执行 Clippy 和测试，生成并校验三个平台的安装包。Linux 使用对应架构的运行机。macOS 使用 Intel 运行机执行测试并交叉编译 Apple Silicon 安装包，打包后校验 ARM64 架构。在运行详情的 Artifacts 区下载对应平台的压缩文件，解压后取其中的 `.tar.gz` 和 `.sha256` 文件。

仅推送版本标签时自动发布 GitHub Release。标签必须与 `plugin.json` 和 `Cargo.toml` 中的版本一致，例如版本 `0.2.0` 对应 `v0.2.0`。三个平台全部通过后才会发布。带预发行后缀的标签生成预发行版，已有版本的附件不会被覆盖。

## 本地构建和测试

使用 Rust 1.99.1，按 [CPR 3.71.0 Plugin CLI 文档](https://github.com/zyycn/codex-proxy-rs/blob/8f13e01dc723aa819475e921c8bc2655e00089af/backend/apps/plugin-cli/README.md) 安装 `cpr-plugin`，或通过 `PLUGIN_CLI` 指定其路径。

```sh
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
bash scripts/package
```

打包脚本默认构建当前平台，将安装包和校验文件写入 `dist/`。可用首个参数选择已配置编译工具链的目标平台。
