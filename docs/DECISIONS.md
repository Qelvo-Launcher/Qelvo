# 技术决策记录

通俗说明：下面的选择都遵循“安全 > 功能正确 > 体验 > 体积 > 进度”。

## 1. 技术栈与依赖

- **Rust + GPUI + gpui-kit-material**：按规格要求，不使用 Electron/Tauri/WebView。
- 使用 `gpui-kit` 1.0.0（crates.io）与其配套的 `gpui-kit-material`；按库的 README，
  `Cargo.toml` 中通过 `[patch.crates-io]` 将 `gpui-kit`、`gpui`、`gpui_platform_apple`、
  `gpui_platform_web`、`gpui-fast` 指向同一个 git revision
  `8c8f858c37d347209861c225febd68b4b0bef223`。这与库自带
  `scripts/git-consumer/Cargo.toml.in` 的消费方式一致。
- **补丁替换了什么、来自哪里**：`gpui-kit-material` 的仓库内 `vendor/` 自带一份修改过的
  GPUI（来源即该仓库 `8c8f858c...`），补丁让整个应用使用这份修改版 GPUI，以匹配组件库
  依赖的 GPUI 接口（例如平台后端与部分渲染/输入 API）。不是我们自行修改 GPUI。
- **工具链**：固定 `rust-toolchain.toml` 为库要求的 `1.100.1`。
- **feature 最小化**：`gpui-kit-material` 只启用实际用到的组件 feature：`buttons`（含
  `menus`/`progress` 依赖）、`dialogs`、`dynamic-color`、`feedback`、`selection`、
  `window-chrome`；不启用 `full`、`adaptive`、`containment`、`inputs`、`loading`、
  `navigation`、`pickers`、`serde`、`shapes`，也不启用会编入四套 Material Symbols 字体
  （原始约 50MB）的 `embedded-symbols`。`gpui-kit` 的默认 `assets` feature 由
  `gpui-kit-material` 传递启用，无法仅通过应用 manifest 关闭（除非修改上游库 manifest，
  已禁止）；`gpui-kit-assets` 的 SVG 数据在链接期基本被丢弃，未构成主要体积来源。
- **本地 Material Symbols 子集**：仓库内 `crates/material-symbols`（`gpui-material-symbols`
  0.6.1 本地替换，用户已确认保留）只嵌入界面用到的 Rounded 符号可变字体子集，保留
  `FILL`/`wght`/`GRAD`/`opsz` 可变轴与矢量轮廓（未压缩 395,672 字节，gzip 后 212,140
  字节，运行时首次使用无损解压）。不引入旧 `gpui-material-symbols-rounded` 的完整字体或
  `app_spark/materialsymbols` 大目录；该替换不修改任何上游库源码。
- **构建配置与体积优化**：dev 依赖 `opt-level = 3`（GPUI 在未优化依赖下很慢）；release
  使用 `opt-level = "z"`、`lto = "fat"`、`codegen-units = 1`、`strip = true`、
  `panic = "abort"`。Linux x86_64 通过 `.cargo/config.toml` 使用 `clang` + `lld`
  （Linux CI 安装 `clang`/`lld`）；
  `crates/app/build.rs` 仅对 Linux release 的 `qelvo` 二进制添加 `--gc-sections`、
  `--icf=all`、`-Wl,-z,pack-relative-relocs`、`--no-eh-frame-hdr` 以及丢弃
  `.eh_frame`/`.eh_frame_hdr` 的 linker script（`crates/app/linker/discard-eh-frame.ld`）。
  `-Wl,-z,pack-relative-relocs` 会生成带 `GLIBC_ABI_DT_RELR` 的 RELR 重定位；不要改用
  `--pack-dyn-relocs=relr`（在本机 glibc 2.44 上会缺失该版本标记）。链接结果保留 PIE、
  `BIND_NOW` 与 `GNU_RELRO`。丢弃 `.eh_frame` 仅在 release 启用（dev/test 保留
  `.eh_frame`/`.eh_frame_hdr` 供 `catch_unwind`、测试与回栈使用）；release 使用
  `panic=abort` 且不引入 C++ 异常运行时，因此不依赖栈展开，代价是 release 不再包含
  DWARF 回栈元数据（`.gcc_except_table` 保留）。不使用 UPX，不减少 Linux 的原生
  Wayland/X11 支持，不删除 D-Bus/Accessibility/Portal/Notification 功能，也不修改
  `gpui`/`gpui-base`/`gpui-component`/`gpui-kit`/`gpui_platform_linux` 等上游库源码。
  构建时 Cargo 会提示 `[patch.crates-io]` 中的 `gpui-fast` 未使用：这是库 README 固定
  补丁清单的一部分，未启用 `gpui-kit/gpui-fast` feature，因此保留提示而不启用额外后端。
- **内嵌字体压缩**：保留 Google Sans Regular/Medium/Bold（400/500/700）与 Rounded
  Material Symbols；Google Sans 三个 TTF 原为 473,528 字节，无损 gzip 后 229,878 字节，
  启动时在注册前解压；Material Symbols 子集同样 gzip 嵌入（395,672 -> 212,140 字节）。
  两项合计在二进制中节省 427,182 字节，不改变字形、字体族或变量轴。
- **体积目标与实测**：在保留上述字体/图标、原生 Wayland/X11、D-Bus/Accessibility/
  Portal/Notification 且不修改上游库源码的约束下，15 MiB 目标无法安全达到；最终实测
  release 为 21,173,592 字节（20.19 MiB，21.17 MB），比此前记录的 45,684,376 字节
  （43.57 MiB）减少 24,510,784 字节（-53.65%），距 15 MiB 仍多 5,444,952 字节
  （5.19 MiB）。CI Linux 体积预算随后设为 24 MiB（25,165,824 字节），保留约 3.8 MiB 的
  链接器/工具链差异余量；Windows/macOS 预算仍为 50 MiB（本次未在 Linux 环境实测其最终
  体积）。`image` 的 workspace feature 裁剪为 `png`/`jpeg` 不会改变链接结果（上游 GPUI
  硬编码启用其他格式 feature），作为防御性配置保留但不计入收益。
- **TLS**：`reqwest` 关闭默认 feature，仅用 `rustls-tls`，不链接系统 OpenSSL。
- **异步**：`qelvo-core` 使用 tokio；界面不直接跑网络/磁盘。应用启动一个独立 tokio
  运行时线程（`qelvo-app` 的 `runtime` 模块），通过 channel 与 GPUI 主线程通信，
  结果回到 UI 线程更新状态。这样不会阻塞界面，也避免在 GPUI 执行器里嵌套 tokio。
- **系统密钥环**：`keyring` 3.x 调用各平台系统凭据库（Linux Secret Service、Windows
  Credential Manager、macOS Keychain）。检测或读写失败时降级为进程内 `MemorySecretStore`，
  界面明确提示“刷新令牌仅保存在内存中，退出后需重新登录”，**不写明文文件**。
- **依赖精简**：只保留实际用到的 crate；`cargo audit`/`cargo deny` 结果和每条告警的
  处置见本文末尾与 `PROGRESS.md`。
- **列表与虚拟化**：长列表使用可滚动容器；下载版本页对超过 80 项的结果只渲染前 80 项
  并提示用搜索缩小范围（未实现 GPUI `uniform_list` 虚拟化，属于已知限制，见
  `docs/FEATURE_PARITY.md`）。

## 2. 工程结构

- `crates/core`：纯逻辑库（无 UI 依赖），包含版本清单、下载与哈希校验、规则解析、
  启动参数、Java、账号、实例、设置、内容管理、NBT、加载器、Modrinth、CurseForge、
  整合包、日志打码、崩溃分析、更新验签等，全部可单独单元测试。
- `crates/app`：GPUI 应用。按页面拆模块（`pages/`），共用组件、主题、i18n、导航栈和
  后台任务运行时。字符串集中在 `i18n` 模块，方便以后添加语言。

## 3. 安全决策

- 官方域名集中在 `qelvo_core::domains`，默认只允许 HTTPS 且主机在允许列表内
  （含子域规则）。用户主动添加的认证服务器（authlib-injector）、整合包链接为显式例外，
  界面在添加/导入前提示目标来源。
- 所有下载项在写入前校验 SHA-1（或 SHA-256），先写临时文件、校验通过后原子改名；
  校验失败删除临时文件并重试/报错。
- 所有清单/压缩包路径视为不可信：拒绝绝对路径、`..`、盘符/根组件；解压/复制时拒绝
  符号链接并确认目标仍在允许目录内。
- 令牌、授权码、`accessToken`、`Authorization` 头等在日志、崩溃摘要、启动脚本中打码；
  打码器有单元测试覆盖。
- 不加遥测、广告或自动上传。
- 不实现任何绕过正版验证的功能；离线账户/外置登录仅在已有已验证的微软正版账户后
  才允许添加（界面与 core 均检查）。
- 更新包必须验证签名，且当前没有发布渠道和公钥，因此界面明确标记“更新检查受阻”，
  不下载未验签内容。
- **进程启动方式**：游戏本体使用 `std::process::Command` 参数列表直接启动，不经过 shell；
  启动器只把参数列表交给操作系统。`pre_launch_command`、`post_exit_command`、
  `wrapper_command` 属于用户显式填写的高级功能，按平台 shell 语义执行（Windows
  `cmd /C`，其他系统 `sh -c`），界面有中文警告，且整合包/主题包导入路径不会写入这些字段。
  加载器官方安装器通过 Java 参数列表执行（`java -jar ...` 或主类参数），不经过 shell；
  本地安装包先验证 zip/jar 文件头再由选中的 Java 执行。
- **代理密码**：`DownloadSettings.proxy` 只保存模式、URL、用户名；密码只通过
  `SecretStorage` 写入系统密钥环（`keyring` 条目 `qelvo/proxy-password`），无密钥环时仅
  存在内存并明确提示。`reqwest::Proxy::basic_auth` 在构建 HTTP 客户端时使用内存中的密码，
  不写入 `settings.json`。
- **下载源与镜像**：官方源为默认；镜像必须填写 `https://` 且默认关闭，启用后只替换 URL，
  哈希仍来自官方元数据且校验开关固定开启。CurseForge 文件缺少官方 SHA-1 时拒绝下载。
- **外置登录（authlib-injector）**：认证服务器由用户主动添加（默认强制 HTTPS、界面提示
  第三方风险、必须先有微软正版账户验证）。登录使用 Yggdrasil `/authserver/authenticate`，
  密码只用于单次请求、不保存、不写日志，错误信息截断并脱敏；返回的访问令牌按普通账户
  存入系统密钥环/内存（不写明文）。启动时如果账户属于外置服务器，`prepare_launch_plan`
  在本机用户配置的 `authlib-injector.jar` 路径上校验 zip/jar 文件头与大小，并生成
  `-javaagent:<jar>=<url>` 参数。Qelvo **不自动下载** authlib-injector 第三方程序
  （避免引入无哈希保证的第三方二进制）；未配置 jar 时启动前会给出中文错误。该流程的真实
  第三方服务器与真实启动注入未验证。
- **皮肤**：离线账户可设置本地 PNG 皮肤路径用于启动器内预览，并可切换 Classic/Slim
  模型；皮肤文件仅本机读取，不上传。微软账户的皮肤与披风由官方档案管理，当前没有在
  启动器内真实渲染 3D 皮肤模型（未验证/已知限制）。

## 4. 设计相关

- 粗粒度页面文案使用 M3 语义 token；界面颜色**只**通过 `color(ColorRole)` 获取，
  源码中无十六进制颜色字面量。
- 自定义主题色使用库的 `dynamic::SeedScheme` 从种子色生成整套配色，不手写每个颜色。
- 响应式断点按 `840dp`（完整侧边栏）和 `600dp`（导航轨/抽屉）。
- 切换主题使用 `theme::advance_component_theme`；有动画且未开启“减少动画”时按库的
  机制逐帧推进，开启“减少动画”时直接设置主题。
- 页面进入/返回过渡使用库的 `motion::curve(MotionToken::DefaultSpatial)` 曲线驱动
  侧边栏与内容一起位移/淡入，返回方向相反；开启“减少动画”时立即完成。侧边栏切换同一
  页面内的分类只替换内容区，不增加导航栈层级。
- 背景支持默认、纯色（语义 `SURFACE_CONTAINER_LOW` 层）和本地图片（读取本机文件并叠加
  语义遮罩，不透明度设置作用于背景图片）；配色只通过语义角色使用，首页不透明/遮罩色
  也由语义颜色派生。

## 5. 未验证/受阻项

见 `docs/FEATURE_PARITY.md` 与 `PROGRESS.md`。主要是：
- 真实微软登录需要用户提供 Azure Client ID 并完成 Minecraft API 权限审批（`docs/AZURE_SETUP.md`）。
- CurseForge 需要用户申请 API Key。
- 多人联机（陶瓦）为第三方程序，需先说明来源、许可证和风险并由用户决定。
- 真实游戏启动、各加载器安装器实际执行需要用户手动验收（启动器逻辑有自动化测试）。
- 更新检查缺少签名公钥与发布渠道。
- CurseForge 类别筛选使用官方数字类别 ID；真实筛选效果需配置 Key 后验证。
- GPUI 列表未使用 `uniform_list` 虚拟化；版本列表最多显示前 80 项并提示搜索缩小范围。
- 完整键盘遍历、中文 IME、真实桌面 DPI/字体回退与窗口关闭动画为未验证项，详见 README。

## 6. cargo audit / deny 记录

### cargo audit（实际运行）

`cargo-audit 0.23.0`，扫描 825 个依赖（RustSec 数据库 1701 条公告）：

- 首次运行发现 `zip 2.6.1` 存在 6 条漏洞公告（RUSTSEC-2026-0429/0368/0369/0367/0545/0548，
  涉及 zip 解压符号链接/权限/流解析等）。**已升级 `zip` 到 `9.10.1`**，并适配其 `entry.name()`
  返回 `Result` 的 API（非法条目名按不可信输入拒绝）。升级后重新运行 `cargo audit`：
  **0 个漏洞，exit 0**。
- 剩余 5 条“unmaintained”警告均来自传递依赖，无可用修复版本，本项目不直接调用：
  - `paste 1.0.15`（RUSTSEC-2024-0436）
  - `ttf-parser 0.25.1`（RUSTSEC-2026-0192）
  - `zbus_names 4.3.5` / `zvariant 5.15.1` / `zvariant_derive 5.15.1`
    （RUSTSEC-2026-0371/0370/0372）
  这些警告保留在 `cargo audit` 输出中，属于上游维护状态提示，不是已知可利用漏洞。

### cargo deny（实际运行）

`cargo-deny 0.22.3`（`deny.toml` 随仓库提交；配置 `targets = x86_64-unknown-linux-gnu`，
仅显式允许 `https://github.com/mizorewww/gpui-kit-material` git 源，允许 MIT/Apache-2.0/
BSD/ISC/Unicode-3.0/Zlib/MPL-2.0/BSL-1.0/CC0/CDLA/0BSD 等许可证）：

```
advisories ok, bans ok, licenses ok, sources ok
```

- 首次运行拦截了 `enum-iterator`/`enum-iterator-derive` 的 `0BSD` 许可证（已加入允许列表
  并记录）以及只允许 crates.io 默认源导致的 pinned git 依赖 `source-not-allowed`（已显式
  只允许 gpui-kit-material 仓库）。
- 输出 37 条 `warning[duplicate]`（例如 `ashpd`、`base64`、`fontdb`、`hashbrown`、`syn`、
  `zbus` 等各有两个版本）：来自固定 revision 的 gpui-kit-material 依赖图与其传递依赖
  版本差异，属于警告而非漏洞；`licenses`/`advisories`/`sources` 均通过，因此保留记录，
  不强行用 `cargo update` 破坏固定补丁的兼容性。
- `--offline` 运行使用本地缓存的 advisory 数据库与 `cargo metadata --filter-platform`
  输出（首次非离线 `cargo fetch` 会尝试下载未使用的 Windows 目标依赖，故 CI/本机验证采用
  Linux 目标过滤），完整命令与输出见 README。

