# 账号模型体检 · Codex Proxy 插件

为 [Codex Proxy RS](https://github.com/zyycn/codex-proxy-rs) 提供独立的账号模型体检页面：选择已有账号，通过管理员诊断链路运行 **Meow / ModelTrace** 两种行为指纹检测，无需再次填写 API 地址或密钥；后台检测需要配套宿主支持。

[查看发布包](https://github.com/Const-Time/codex-model-health-plugin/releases) · [反馈问题](https://github.com/Const-Time/codex-model-health-plugin/issues) · [插件使用规范](https://github.com/zyycn/codex-proxy-rs/blob/main/docs/plugins.md)

![插件页面（模拟数据，不代表真实检测结果）](docs/screenshots/overview.png)

本仓库由 Const-Time 维护，fork 自 [R-lmmortal/codex-model-health-plugin](https://github.com/R-lmmortal/codex-model-health-plugin)。保留上游及第三方版权、署名与许可。

## 来源与致谢

本插件集成以下项目的检测算法与基线，感谢原作者；不是自行发明的“降智评分器”，也不是上游官方插件。

| 项目 | 集成内容与固定版本 | 许可证 |
| --- | --- | --- |
| [Meow LLM Detector — chen-006](https://github.com/chen-006/meow-llm-detector) | 题目、响应解析、答案归一化与行为概率评分；引擎 4.5.4 / 基线 4.5.4-predictive.20261003.1；[提交 dc608d5](https://github.com/chen-006/meow-llm-detector/tree/dc608d5c097abf96575d5b34f49952ddbd27c281) | [PolyForm Noncommercial 1.0.0](vendor/meow/LICENSE) |
| [ModelTrace — xqy2006](https://github.com/xqy2006/ModelTrace) | 原始指纹算法与统一候选库；[提交 9dfc8ae](https://github.com/xqy2006/ModelTrace/tree/9dfc8ae9e6a162b5a7f27e088bf7db7e2ecca6ab) | [MIT](vendor/modeltrace/LICENSE) |

宿主集成使用 [Codex Proxy 公开 SDK](https://github.com/zyycn/codex-proxy-rs/tree/dd529d07ec8e13b3d2b504f45e51b494d3215e2a/backend/crates/gateway-plugin/sdk)、[@codex-proxy/ui](https://github.com/zyycn/codex-proxy-ui) v0.3.2，并参考 [官方插件示例与规范](https://github.com/zyycn/codex-proxy-plugins)。

完整集成包按 [PolyForm Noncommercial 1.0.0](LICENSE) 分发，包含非商业用途条件；ModelTrace 等第三方文件仍保留各自的许可证。本仓库是源码公开项目，不将整个包宣称为 MIT 或无商业用途限制。原始版权声明、第三方组件声明与依赖许可证见 [NOTICE](NOTICE)，安装包中也附带相关文件。

## 安装与兼容性

| 项目 | 当前支持 |
| --- | --- |
| 插件 ID / 版本 | `local.model-health` / `0.13.0` |
| 进程协议 | RPC v7；必须与本次升级后的宿主配套，需要本项目 3.15.0+；旧 RPC v5 制品需重新构建 |
| 宿主清单范围 | `>=3.15.0, <4.0.0`；**还必须支持后台续调 v1 和 `host.account.probe` 管理员诊断扩展**（配套 Const-Time 宿主改动），版本号本身不代表支持；旧宿主拒绝开始 |
| Release 平台 | Linux x86_64，glibc 2.36+（如 Debian 12）；不适用于 ARM64、Alpine/musl 或 Windows |
| 运行方式 | `trustedProcess`，插件以宿主系统身份运行，安装代表完整信任；不是操作系统沙箱 |
| 扩展能力 | 独立管理页面和 maintenance v1 定时检查；不注册请求中间件、调度器或观察器 |

在 **插件管理 → 安装插件 → GitHub** 中填写：

```text
仓库：Const-Time/codex-model-health-plugin
版本标签：v0.13.0（或留空查询最新稳定版）
```

选择 `local.model-health-0.13.0-x86_64-unknown-linux-gnu.tar.gz`，核对平台与摘要后安装并启用。也可从 [Releases](https://github.com/Const-Time/codex-model-health-plugin/releases) 下载该文件，通过“上传包”安装。请不要上传 GitHub 自动生成的 **Source code (zip/tar.gz)**，它们是源码而不是插件制品。

Release 同时提供同名 `.tar.gz.sha256`；下载两个附件后可校验：

```sh
sha256sum -c local.model-health-0.13.0-x86_64-unknown-linux-gnu.tar.gz.sha256
# macOS：shasum -a 256 -c local.model-health-0.13.0-x86_64-unknown-linux-gnu.tar.gz.sha256
```

保留 `local.model-health` 是为了让原先本地安装的版本继续沿用同一插件身份与历史，不是更换发布账号。本 fork 维护者为 [Const-Time](https://github.com/Const-Time)。已有本地安装可在插件详情设置 GitHub 更新来源，或上传新版后确认切换；不要为了更新而删除原配置或私有数据。

## 使用

1. 按上述方式安装并启用插件。
2. 打开「账号模型体检」，选择已启用的 OpenAI 账号，无需选择 Key。账号优先显示去除首尾空白后的邮箱；没有邮箱时显示账号名称。新建检测保存该显示名称，旧历史仍保留检测当时的名称；请求绑定始终使用账号 ID。
3. 选择账号支持的请求模型和检测方法。手动检测与定时计划优先列出 [Codex 公开目录](https://github.com/openai/codex/blob/main/codex-rs/models-manager/models.json)（2026-12-12）的 12 个可见型号，保留其他内置模型和自定义输入。切换检测方法时保留账号和请求模型。Meow 需选择对照基线，手动检测使用 32 题。ModelTrace 使用统一候选库，固定 3 轮数字选择。
4. 点击「开始检测」。每次只执行一个请求。新检测由管理员诊断通道发送，消耗账号真实上游额度，不扣用户 Key 额度；旧的有 Key 历史任务继续按原 Key 权限与计费执行。
5. 失败会暂停；点「继续检测」才会继续。每档最多追加 50% 重试预算。离开菜单、隐藏页面或关闭浏览器后由宿主后台串行发送后续题目。宿主重启、插件停用或升级后不自动续发；重新打开并手动继续，未确认结果按一次未知尝试计入预算。
6. 从历史打开报告或续测。历史按最近更新时间倒序分页。手动和定时检测各有 16 个槽位，合并展示历史。各自的槽位用完后，插件会先归档可复用的完整报告，再创建新检测。

Meow 报告给出行为匹配、行为偏移或证据不足。ModelTrace v6 展示前 5 个候选、家族及库外概率，完整 23 个候选的结果保存在报告中。3 个有效样本齐全且候选优势达到阈值时，报告会给出「更接近」结论。样本齐全但未达阈值时，报告显示「未归因」。新报告逐项列出首选概率、首选与次选的概率比、首选与未知来源的概率比，以及各自的最低要求。点击「复制诊断摘要」可分享前两名候选、概率、判定条件和有效样本数。摘要不含账号、密钥、请求 ID 或回答。

两种方法都不是智商分数或模型身份认证，分数不混用。仍只选择宿主 OpenAI 账号；ModelTrace 候选库包含 GPT / Claude 家族，不等于新增 Claude 原生账号接入。只有相同方法、基线、模型与采样条件的复测才适合比较。

## 数据与执行

### 上游更新检查

右侧「项目来源」显示 [Meow](https://github.com/chen-006/meow-llm-detector) 和 [ModelTrace](https://github.com/xqy2006/ModelTrace) 的 GitHub 地址、内置提交与各自的「检查更新」按钮。内置来源来自 `vendor/meow-source.json` 和 `vendor/modeltrace/SOURCE.json`。宿主的隔离页面不开放新窗口，地址可点选或用旁边按钮复制，在浏览器打开；提交有差异时同样提供可复制的比较地址。

只有点击按钮才通过公开 SDK 的 `host.http.*` 读取对应仓库默认分支提交，并按 GitHub compare 的 ahead / behind / diverged / identical 区分结果。请求不使用账号、Key 或模型接口；打开页面不访问 GitHub，检查失败不影响开始、续测或检测历史。每个仓库的成功结果在插件进程内复用 5 分钟，展示实际检查时间；失败不缓存、不自动重试。每次检查限时 15 秒，单个响应最多 256 KiB。网络、限流或格式异常明确显示未确认，不当作最新版本。

检查比较的是上游仓库提交，不是可安装插件版本；文档等变化也会提示新提交。检测引擎、算法与基线随插件编译打包，保留「手动升级」：先适配并验证上游变更，再重新构建安装包，从插件管理更新同一插件。检查按钮不会下载或执行上游代码，不改正在运行任务的冻结基线与历史评分。

### 模型检测

- 使用 `host.auth.list/get_runtime` 的非秘密账号资料及 `host.account.probe`，新任务不读取 Key 列表或原始凭据；旧任务仍使用原 Key 模型调用。
- 每个 `host.model.execute_stream` 都显式指定 `account_id`、`client_key_id`、`provider=openai` 和 `protocol=openai`。主服务负责代理、鉴权、配额与最终计量；插件不搭建另一套 HTTP 出口。
- 完整保留 Meow 的题目、参数、SSE 解析、答案归一化和概率评分。原源码放在 `vendor/meow`，文件哈希没有改变。Meow 版本 4.5.4；基线内容哈希冻结在每次任务中。
- ModelTrace 的原始 `fingerprint.py`、`v6_portable.py` 和统一候选库固定在上游提交 `9dfc8ae9e6a162b5a7f27e088bf7db7e2ecca6ab`，来源及逐文件哈希见 `vendor/modeltrace/SOURCE.json`。复用随机题目生成、数字解析、v6 多视角归因与家族聚合。请求列表和指纹库分别更新。自 v0.13.0 起，ModelTrace 已纳入 `gpt-6.3-astra` 指纹，Meow 的对照基线保持不变。比较 Astra 相邻版本时，请在同一模型和推理强度下完成三轮独立采样。账号能否使用某个模型以实际权限为准。旧任务沿用其原有算法和候选库。详见[检测引擎变更和续测兼容性](docs/upstream-2026-12-24.md)。
- ModelTrace 生成 3 份独立题目后持久化，断点续测与失败重试保留题目和检测方法。通过现有 Responses 流发送单条用户消息，采样使用供应商默认值，不套用 Meow 的 256-token 短答参数。同一账号逐题执行。手动检测单题上限 90 秒，失败后人工续测，重试预算 50%（3 个有效样本、最多 5 次尝试）。
- `ready → running → ready/paused/completed`；显式停止转 `stopped`。发送前先写 pending，异常中断后按一次未知结果计入预算。首轮所有题优先于重试；成功样本不重复计数。
- 手动检测逐题执行，与定时批次互斥。不同账号的定时诊断可并行，等待网络响应时释放状态锁。用户暂停/结束保留当前题的结果；页面只轮询状态，不发送检测题目。每题发送前及续测时核对账号 ID、平台、启用状态和冻结的上游身份；Cookie 回写、令牌刷新导致的凭据版本变化不视作换号，认证类型或上游身份变化则中止续测。
- 缺少稳定上游身份的账号，在已有样本且凭据更新时要求新建检测。旧检测没有身份快照时，只有尚无样本或凭据版本未变才会补存当前身份；其他旧检测保留历史，结束后新建一次即可使用稳定身份校验。
- 手动检测及升级前的任务保存在 `runs`，新建的定时任务保存在 `scheduled-runs`，各有 16 个槽位。`schedule` 保存 1 条计划。插件使用 CAS 更新私有状态，无需更改主服务数据库结构。maintenance v1 只检查到期计划，默认关闭。
- 样本保留请求 ID、用量、错误与最多 256 字节回答摘录。Meow 保存归一化类别；ModelTrace 保存完整有序数字（最多 4096 个，超出则明确报错），用原评分器的有效长度判定剔除短答。评分不使用展示摘录，展示截短会标明。
- 历史报告保留检测方法、基线版本和内容哈希，不因表单切换或后续基线更新重新计算。缺少方法字段的旧记录按 Meow 读取和续测，不改变原来的账号身份校验。
- 主服务的模型映射、提示词或中间件可能影响实际响应，因此报告描述的是当前配置链路的行为，不把它解释成纯模型能力证明。
- Linux 安装包内含 Rust 插件及 Python/NumPy 检测引擎，不要求服务器另装 Python。引擎在宿主分配的插件实例目录内创建权限 0700 的工作目录，并将子进程的 `TMPDIR` 指向这里；支持非 root、空环境、只读根目录及 `/tmp:noexec`。宿主回收实例目录时会清理残留文件；不是 Alpine/musl 包。

## 构建与验证

构建工具：Docker Buildx、Node 24+、pnpm 10.10、Python 3.9+（安装包冒烟测试）、Rust 1.99.1（构建打包 CLI）。SDK 与 CLI 固定为同一个宿主提交 `dd529d07ec8e13b3d2b504f45e51b494d3215e2a`，前端依赖锁定在 `frontend/pnpm-lock.yaml`；不要直接换成浮动 `main`。在仓库根目录执行：

```sh
cargo install --git https://github.com/zyycn/codex-proxy-rs.git \
  --rev dd529d07ec8e13b3d2b504f45e51b494d3215e2a \
  --locked --root .tools/cpr-cli codex-proxy-plugin-cli
CPR_PLUGIN_BIN="$PWD/.tools/cpr-cli/bin/cpr-plugin" ./scripts/build-linux.sh
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend test
pnpm --dir frontend build
```

`build-linux.sh` 在 Docker 中构建内嵌 Python/NumPy 引擎、运行 Rust 的 `bundled-engine` 单测、编译 Linux 二进制、构建页面，最后使用官方 CLI 生成 `dist/*.tar.gz` 与校验文件。打包后在非 root、空环境、只读根目录和 `/tmp:noexec` 容器中运行离线协议验收；默认使用 `debian:bookworm-slim`，可通过 `SMOKE_IMAGE` 指定已准备好的 Debian 12 兼容镜像。

直接运行不带 `bundled-engine` 的本机 `cargo test` 另依赖开发用 `meow-llm-detector:4.5.4` Docker 镜像；首次构建优先使用上面的完整脚本，无需这个额外镜像。

浏览器预览显式标注「模拟」，生产构建会剔除模拟宿主与模拟数据模块。`scripts/browser-qa.mjs` 支持 `PLAYWRIGHT_PATH`、`CHROME_BINARY`、`PREVIEW_URL`，检查双方法切换、选择保留、报告隔离、开始→暂停→继续→结束→历史，以及浅/深/窄屏、空/错/加载状态。`scripts/updates-browser-qa.mjs` 使用相同环境变量，验证来源地址、更新检查状态和检查失败时模型表单仍可使用，并在 `sandbox="allow-scripts"` 的隔离页面验证生产资源与地址复制。

`python3 scripts/package-smoke.py /absolute/path/plugin.tar.gz --continuous --modeltrace --updates` 在离线 SDK 宿主夹具中检查安装包、两种检测、更新回调和互不干扰。另加 `--updates-live` 时仅由测试宿主访问两个公开 GitHub API（不调用真实模型），验证安装包实际解析和缓存上游提交；网络失败会让该项验收失败。

离线协议验收使用固定模拟回调，不向真实模型发送请求。安装后的最终验收是用一个账号分别执行 Meow 快速档和 ModelTrace 三轮检测，核对主项目使用记录中的账号与请求 ID。安装与真实计费检测由使用者主动触发。

## 回退

升级前保留旧安装包并备份插件状态，在插件管理中更新原实例。新版本首次写入 `scheduled-runs` 后，宿主会阻止直接切回 v0.12.0 等缺少该命名空间的版本。即使沿用原计划，只要新建了定时报告，也会触发此限制。

如需切换到兼容的旧制品，在插件详情中使用“回退版本”或“切换版本”。切换版本不会还原私有数据，请保留历史备份。停用本插件会停止插件功能，不修改主项目代码或其他插件。

## 后续开发提示词

```text
继续开发 codex-model-health-plugin。先读 README.md、plugin.json、engine/worker.py、backend/src 和现有协议测试。
沿用 @codex-proxy/ui 与当前管理桥；保持 Meow / ModelTrace 原源码不变、方法与基线冻结、旧 Meow 记录兼容、账号显式绑定（旧任务保留 Key 绑定）、预算保守计数、错误不参与评分。
只改所请求的功能；补充离线协议测试和真实浏览器交互检查；不要自动部署或执行付费检测。
```

## 本 fork 的后台协议与 Actions

后台调度的授权与生命周期属于宿主，详见 [后台续调协议](docs/background.md)。插件不保存 Key 明文、不在失效 HostClient 上创建游离任务。管理调用已接收的任务不会因浏览器关闭而取消；每题使用新回调作用域，错误停止，不自动重发。继续检测仍会实际计费。

`.github/workflows/build.yml` 对 main/codex 分支、PR 和手动触发执行版本一致性检查、Rust fmt/clippy、前端测试、Docker 构建、完整离线协议测试及受限容器安装包验收。制品保留 14 天。`.github/workflows/release.yml` 仅在本 fork 推送匹配版本的 `v*` 标签时发布同一批已测试制品，不重新构建。发布权限仅限 release job；PR 不使用写入凭据，不部署 VPS，也不调用真实模型。

发布前同步 plugin.json、backend/Cargo.toml 与 Cargo.lock、frontend/package.json、docs/release-notes.md；提交推送后再创建带注释标签。开启 fork 的 Actions 后，推送提交触发检查；本地改动并不会自动启用或执行远端流水线。

Actions 使用固定 SHA 的 [GitHub 官方 checkout](https://github.com/actions/checkout) 与 [artifact actions](https://github.com/actions/upload-artifact)，使用仓库 GITHUB_TOKEN 发布，不需要个人 PAT。

## RPC v7 升级

v0.9.0 使用固定上游 `dd529d07` SDK、RPC v7、management v2 和 maintenance v1，需要 Const-Time 宿主 3.15.0 或更高版本及原管理员诊断扩展。旧 RPC v5 宿主不能运行本制品。请先升级宿主，再在原实例切换制品；保留配置、检测历史、schedule v3 与 runs v2 状态，不需要删除实例。

手动检测与定时任务均可选择停止调度的 OpenAI 账号，列表以“已停止调度”标识。诊断不会将账号重新启用，也不会绕过管理员权限、实际凭据校验、代理或并发资源限制；正常请求仍不会选用该账号。

## 定时账号探测

默认关闭，只对手动选中的最多 50 个账号执行检测。检测方法可选择 Meow（新版 32/64/128 题并选择对照基线，旧任务沿用旧基线）、ModelTrace（三轮统一候选库）或仅短探测；完整检测产生与手动检测相同的指纹报告，可从计划账号的「查看检测报告」或检测历史打开。账号支持搜索多选，请求模型支持下拉选择和自定义。可以选择三种调度方式：

- **按间隔**：60–10080 分钟（默认 360 分钟），新增或重新启用后等待一个间隔。
- **每天指定时间**：选择 `HH:mm` 和执行时区，例如 `09:30`、`Asia/Shanghai` 表示每天北京时间上午 9:30。
- **Cron 表达式**：五段 `分 时 日 月 周`，不包含秒或年份。`0 9 * * *` 表示每天 09:00；`0 9,18 * * 1-5` 表示工作日 09:00 和 18:00；`0 */6 * * *` 表示每隔六个整点小时。支持数字、范围、列表、步进及星期/月名称；星期 0 或 7 都是周日，日与周同时受限时采用 OR 规则。

界面通过后端只读接口校验并预览后续三次执行时刻，不会发送模型请求。每天/Cron 使用持久化的 IANA 时区，后续浏览器或服务器时区改变不影响计划。夏令时跳过不存在的固定时刻时，会在跳变后的首个有效时刻执行；重复的固定时刻只执行第一次。高频 Cron 在重复小时内遵循实际时刻匹配，预览用于核对。

关闭浏览器不影响计划；关闭计划、停用插件或停止宿主后不再开始新请求，已发送请求可能已经消耗上游额度。宿主分批检查到期账号，轮次之间约间隔 30 秒，不保证在指定秒同时发起。维护延迟或服务恢复后，每个到期账号最多执行一次，随后从当前时刻重新计算下一次，不逐次补发积压的历史周期。

v0.8.0 会将插件私有 `schedule` 状态从 v1/v2 迁移到 v3，runs 从 v1 迁移到 v2。旧计划保留短探测模式、调度时间、账号、暂停状态和未决标记，不会自动改为多题检测；历史命名空间不变，不修改主程序数据库。旧插件不支持新版状态，不能直接降级覆盖。

新版宿主支持在「定时计划」中选择 1–16 个并行账号。新计划默认关闭，并发默认为 8，最多取宿主支持的数量。不同账号可以同时发送上游请求，同一账号每轮只创建一个任务或执行一道题。手动检测与定时批次互斥，所有账号共用一个检测引擎。调整并发从下一批次生效，保留已有进度，优先处理进行中的检测。

插件将 schedule v1–v4 迁移到 v5。v4 和 v5 计划保留已设置的并发数，无需重新保存。v1–v3 保持串行，如需并行请手动提高并发并保存。原有任务仍在 `runs` v2 中按原 ID 读取和续测。自 v0.12.1 起，新建的定时任务使用独立的 `scheduled-runs` 槽位，暂停或中断的手动任务不会占用计划名额。宿主通过 `maximum_concurrent_accounts` 声明各插件实例共享的上限。旧宿主声明 3 时至多并行 3 个账号，未声明时串行。

若暂无空闲任务槽，或宿主因容量不足明确拒绝发送，定时检测保留进度并稍后继续，不计入失败次数。每题失败后最多额外重试 2 次，第三次失败只暂停对应账号，其他账号继续；成功题不重跑，模型不匹配属于有效结果，不会为得到匹配结果重复请求。已写 pending 的中断尝试计一次失败，恢复后最多使用剩余重试次数。检测完成才安排该账号的下一个周期。暂停账号需勾选恢复并保存；仍在检测槽位内且配置一致的暂停任务从剩余题续测，其余情况新建任务。每个任务总尝试上限为 324。已结束或非活动的定时暂停记录在槽位复用时归档，保留报告及请求明细。历史最多包含 32 条槽位记录和 128 条归档记录，每页 16 条。

仅短探测每次请求 32 输出 token、最多等待 20 秒；一般失败同样最多重试 2 次，重启后结果未知的旧短探测直接暂停。完整检测最多等待 90 秒，支持该参数的上游输出上限 4096 token；维护调用总时限 120 秒。Codex OAuth 后端不支持输出 token 参数，由宿主适配移除，并发上限、超时、取消和响应大小限制仍生效。

完整定时检测需要配套主程序新增 `host.account.probe.capabilities` 和 probe `mode: "model_detection"`。旧宿主不会误用 20 秒/128 token 短探测限制：界面提示升级，后台拒绝启用完整检测；已有短探测仍可使用。

成功调用可能触发上游额度窗口计时，具体取决于平台；成功不证明没有风控。401 表示鉴权问题，403 可能涉及权限、区域或风控，429 可能限流或额度不足，均不直接当作封禁。

免 Key 诊断是本 fork 的宿主扩展，不是上游 RPC v7 的标准能力；需要成对升级宿主和插件。手动诊断请求的输出上限为 4096 token（仅适用于支持该参数的上游），最多等待 90 秒，以容纳 ModelTrace 的完整数字回答。
