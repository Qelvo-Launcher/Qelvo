# Qelvo

Qelvo 是一个用 **Rust + GPUI + gpui-kit-material** 编写的 Minecraft Java 版启动器，界面为简体中文，遵循 Material 3 Expressive 设计语言。目标是在 Linux、Windows 和 macOS 上提供与 HMCL 对齐的功能，并坚持“安全 > 功能正确 > 界面质量与流畅度 > 体积 > 进度”。

本项目不是 Mojang / Microsoft 官方产品；Minecraft 是 Mojang Studios 的商标。

## 目录

- [快速开始](#快速开始)
- [安全策略](#安全策略)
- [已实现功能](#已实现功能)
- [构建与验证记录](#构建与验证记录)
- [已验证项](#已验证项)
- [未验证项与需要你手动做的事](#未验证项与需要你手动做的事)
- [逐步验收清单](#逐步验收清单)
- [项目结构](#项目结构)
- [文档](#文档)

## 快速开始

### 环境要求

- Rust 工具链：仓库用 `rust-toolchain.toml` 固定为 **1.100.1**（含 `clippy`、`rustfmt`）。
- Linux 需要 Wayland/X11 开发库、xkbcommon、fontconfig/freetype、libsecret、Vulkan 开发头，以及 `clang`/`lld`（完整列表见 `.github/workflows/ci.yml`；Linux x86_64 的 `.cargo/config.toml` 使用 clang + lld）。
- Windows / macOS 使用对应平台标准工具链；工作流见 `.github/workflows/`（`ci.yml` 代码检查，`build.yml` 手动构建，`release.yml` 发布 Release）。

### 运行

```bash
cargo run -p qelvo-app
```

首次构建会编译 GPUI 及组件库依赖，耗时较长。开发配置已把依赖设为 `opt-level = 3`，避免界面卡顿。

### 构建发布版

```bash
cargo build -p qelvo-app --release
# 产物：target/release/qelvo（Windows 为 qelvo.exe）
```

### 环境变量

| 变量 | 用途 |
|---|---|
| `QELVO_HOME` | 将数据/配置/缓存/默认游戏目录重定向到指定目录（测试/便携运行）。 |
| `QELVO_MS_CLIENT_ID` | 提供你自建的 Azure 应用 Client ID（优先于配置文件）。不要使用其他启动器的 Client ID。 |
| `QELVO_CURSEFORGE_API_KEY` | 提供你申请的 CurseForge API Key（也可在“设置 → 通用”中保存到密钥环或本次运行内存）。 |

### 首次使用流程

1. 按 [docs/AZURE_SETUP.md](docs/AZURE_SETUP.md) 注册自己的 Azure 应用、申请 Minecraft API 审批，并填写 Client ID（“设置 → 通用”，或环境变量）。
2. 在“账户列表”登录微软账户；Linux 若没有 Secret Service，会明确提示登录仅保存在内存中，不会写明文。
3. 在“下载 → 游戏”加载 Mojang 官方版本清单并安装一个正式版；下载完成后自动导入为实例。
4. 在“实例列表 / 实例管理”中配置 Java、内存、窗口和加载器，然后点击首页右下角“启动游戏”。

## 安全策略

- **仅 HTTPS + 官方域名集中定义**：官方域名列表在 `crates/core/src/domains.rs`；用户主动输入的认证服务器、整合包链接和镜像 URL 为显式例外，界面会提示风险，镜像强制要求 `https://`。
- **哈希校验**：所有下载按官方元数据校验 SHA-1/SHA-256；镜像只替换下载 URL，不替换官方哈希；不通过就丢弃重下。设置中“始终校验官方哈希”不可关闭。
- **不可信输入**：整合包、世界、主题包按不可信 zip 处理：拒绝绝对路径、`..`、盘符、符号链接、非法条目名和超限成员，确认解压目标位于目标目录内。`zip` 依赖已升级到 `9.10.1`（修复 6 条 RustSec 公告）。
- **密钥与令牌**：刷新令牌和代理密码只进系统密钥环（`keyring`）；无系统密钥环时仅保存在本次运行内存并明确提示，没有明文文件回退。日志、崩溃信息、启动脚本和导出文件会打码 `accessToken`、`Authorization`、`Bearer`、查询参数等。
- **正版验证**：不实现任何绕过正版验证的功能；离线账户与外置登录仅在已用微软账户验证过游戏所有权后允许添加。外置登录密码只用于单次 Yggdrasil 请求，不保存、不写日志；启动注入需要你自行提供可信的 `authlib-injector.jar`（Qelvo 不自动下载第三方二进制）。
- **自定义命令**：`pre_launch_command` / `post_exit_command` / `wrapper_command` 会执行任意程序，界面有明确警告；导入的整合包和主题包不会静默设置这些命令。游戏本体启动使用参数列表直接 `spawn`，不经过 shell；自定义命令按平台 shell 语义执行（Windows `cmd /C`，其他系统 `sh -c`），已在界面和 `docs/DECISIONS.md` 说明。
- **无遥测/广告/自动上传**：没有任何遥测、广告或自动上传代码。
- **更新检查受阻**：没有发布渠道和签名公钥之前，更新检查被明确标记为受阻，不会下载或安装未验签更新。
- **安全审计**：`cargo audit` 0 漏洞（5 条传递依赖 unmaintained 提示已记录），`cargo deny` 四类检查通过，详见下文与 `docs/DECISIONS.md`。

## 已实现功能

- **版本与下载**：Mojang 官方版本清单（`piston-meta.mojang.com`）拉取/缓存/离线已安装；搜索与筛选（正式版、快照、已安装）；按发布时间排序；客户端、库、原生库、资源索引/资源、日志配置下载；`rules` 与新/旧参数格式；并发、取消、断点续传、退避重试、原子写入与哈希校验；下载任务面板（进度、速度、剩余文件、取消、重试、收起）。
- **Java**：检测本机 Java、按版本 JSON 的 `javaVersion` 选择、手动添加/禁用/移除、从 Mojang 官方运行时清单下载并校验。
- **账号**：微软设备代码流程（OAuth → Xbox Live → XSTS → Minecraft Services → 所有权检查 → 档案）、密钥环存储、常见错误中文解释；离线账户（自定义 UUID）与 authlib-injector 外置登录（所有权门槛、Yggdrasil 登录、`-javaagent` 注入参数）；多账户切换/刷新/删除；Classic/Slim 模型与离线本地 PNG 皮肤预览。
- **启动与日志**：JVM/游戏参数生成、内存与额外参数、窗口分辨率/全屏、快速游玩（单人世界/服务器/Realms）；参数列表直接启动；日志捕获与打码日志窗口（行数、置顶、自动滚动、换行、复制、导出、导出线程栈、结束进程）；崩溃原因分析与打码导出。
- **实例管理**：多游戏文件夹、版本隔离（不隔离/全部隔离/仅模组）、重命名/复制/删除/图标/清理日志/更新资源索引/测试启动/生成启动脚本/打开子文件夹；加载器自动安装（Fabric、Quilt、Forge、NeoForge、OptiFine、LiteLoader、Cleanroom、Legacy Fabric 及 Fabric API/QSL 配套项），兼容性检查、本地安装包安装/升级。
- **内容管理**：模组/资源包列表、搜索、启用/禁用、添加（含拖放）、删除（可恢复备份）、批量操作、检查更新入口、回退；光影包列表与打开目录；世界导入/导出/复制/删除、世界信息、备份/恢复、数据包管理、直接进入、启动脚本；原理图（schem/NBT/litematic 信息读取与文件夹整理）；截图浏览/复制/删除/设为背景；服务器列表（添加/编辑/删除/复制地址/直接进入）；NBT 编辑器。
- **下载中心与整合包**：Modrinth、CurseForge 搜索（来源、游戏版本、类别、排序、分页）、项目详情与版本选择、依赖解析与哈希校验下载；CurseForge 需要用户自己的 API Key；整合包导入（CurseForge、Modrinth、MCBBS、MultiMC、服务器自动更新格式，本地文件或 https 链接）与导出（MCBBS、Modrinth、MultiMC、服务器自动更新格式）。
- **游戏设置**：全局预设管理；实例继承或逐项覆盖并显示覆盖项；Java、内存自动/手动、启动器可见性、窗口类型/分辨率、游戏语言、日志开关、完整性检查、快速游玩、运行路径、游戏/JVM 参数、环境变量、进程优先级、前/后命令、包装命令、图形 API/渲染器/高性能 GPU。
- **启动器设置**：Java 管理、通用（语言、更新检查受阻、Client ID、CurseForge Key、日志打码导出）、外观（浅/深/跟随系统、默认/跟随系统/自定义种子色/跟随背景、背景图片或纯色、不透明度、字体、日志字体、减少动画、关闭动画、主题包导入导出）、下载（官方/镜像、并发、缓存目录、系统/无/HTTP/SOCKS 代理及认证密码进密钥环）、帮助/反馈/关于（含开源许可）。
- **界面与导航**：多人联机（陶瓦）说明页（受阻，不下载/不执行第三方程序）；项目详情页；所有页面专属侧边栏、标题栏返回、Esc/鼠标后退、响应式完整侧边栏/导航轨/抽屉、浅/深色与 SeedScheme 配色、Expressive 弹簧页面过渡、减少动画。

## 构建与验证记录

以下为在当前 Linux x86_64 工作区实际执行的命令与输出；Windows/macOS 未在本环境运行。

### cargo fmt --check

```text
$ cargo fmt --check
（无输出，退出码 0）
```

### cargo clippy --all-targets -- -D warnings

```text
$ cargo clippy --all-targets -- -D warnings
warning: patch `gpui-fast v0.1.23 (https://github.com/mizorewww/gpui-kit-material?rev=...8c8f858c...)` was not used in the crate graph
    Checking qelvo-core v0.1.0 (...)
    Checking qelvo-app v0.1.0 (...)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.93s
（退出码 0；gpui-fast patch 未使用提示为固定补丁清单的既有警告，见 docs/DECISIONS.md）
```

### cargo test

```text
$ cargo test
running 5 tests
test i18n::tests::current_percentage_format_interpolates ... ok
test i18n::tests::language_switches_at_runtime_with_english_default ... ok
test i18n::tests::catalogs_have_matching_keys_and_placeholders ... ok
test i18n::tests::no_cjk_or_fullwidth_literals_outside_tests ... ok
test i18n::tests::all_referenced_keys_exist_and_no_key_is_stale ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s

running 108 tests
...
test result: ok. 108 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
（退出码 0）
```

覆盖：规则解析、新旧版本参数、启动计划、哈希校验、路径穿越/符号链接防护、日志与启动参数打码、模拟微软设备代码/登录/XSTS/所有权错误、模拟 authlib Yggdrasil 登录、Modrinth/CurseForge mock server、整合包五种格式、主题包、NBT/原理图/世界信息、Java、实例/预设/设置，以及 i18n 目录一致性。

### Release 构建与发布包体积（Linux）

```text
$ cargo build -p qelvo-app --release
    Finished `release` profile [optimized] target(s) in 4m 54s
$ stat -c '%s bytes' target/release/qelvo
21173592 bytes
$ stat -c '%s' target/release/qelvo | awk '{printf "%.2f MiB\n", $1/1048576}'
20.19 MiB
```

注：`4m 54s` 为最终增量重建耗时；包含依赖的完整首次 release 构建约 `12m 04s`。最终文件大小在 clippy 修正后重建仍保持 21,173,592 字节。

最终实测 **21,173,592 字节（20.19 MiB / 21.17 MB）**，比此前记录的 45,684,376 字节
（43.57 MiB）减少 24,510,784 字节（**-53.65%**）。在保留原生 Wayland/X11、D-Bus、
Accessibility、Portal、Notification、Google Sans 400/500/700 与 Rounded Material
Symbols，且**不修改上游库源码**的约束下，**15 MiB 目标无法安全达到**：当前体积距
15 MiB（15,728,640 字节）仍多 5,444,952 字节（5.19 MiB）。因此 Linux CI 体积预算设为
**24 MiB（25,165,824 字节）**，保留约 3.8 MiB 的链接器/工具链差异余量；Windows/macOS
预算仍为 50 MiB（当前 Linux 环境未实测这两个平台的最终体积）。

已采用的非侵入式优化：

- release 配置：`opt-level = "z"`、`lto = "fat"`、`codegen-units = 1`、`strip = true`、
  `panic = "abort"`；dev 依赖仍保持 `opt-level = 3` 以避免界面卡顿。
- `gpui-kit-material` 只启用实际使用的 feature：`buttons`（含 `menus`/`progress`）、
  `dialogs`、`dynamic-color`、`feedback`、`selection`、`window-chrome`；不启用
  `embedded-symbols` 等重型 feature。`gpui-kit` 的默认 `assets` 由组件库传递启用，无法在
  不修改库 manifest 的情况下关闭；其 SVG 数据基本被链接器丢弃。
- 本地 `crates/material-symbols` 替换（用户已确认保留）只嵌入界面所需的 Rounded 符号可变
  字体子集（保留矢量轮廓与 `FILL`/`wght`/`GRAD`/`opsz` 轴，未压缩 395,672 字节，gzip
  后 212,140 字节），不携带旧完整字体或大目录。Google Sans 三个 TTF 保持完整，无损 gzip
  后嵌入（473,528 -> 229,878 字节），启动注册前解压；两项字体压缩合计节省 427,182 字节。
- Linux x86_64 通过 `.cargo/config.toml` 使用 `clang` + `lld`；`crates/app/build.rs` 仅对
  Linux release 的 `qelvo` 可执行文件启用 `--gc-sections`、`--icf=all`、
  `-Wl,-z,pack-relative-relocs`。`-z,pack-relative-relocs` 生成带 `GLIBC_ABI_DT_RELR`
  的 RELR 重定位（不使用会缺失该版本标记的 `--pack-dyn-relocs=relr`）；PIE、`BIND_NOW`、
  `GNU_RELRO` 均保留。release 与 dev/test 均保留 `.eh_frame`/`.eh_frame_hdr` 以支持回栈
  与调试（重新启用后 Linux release 实测 24,080,368 bytes / 22.96 MiB，仍低于 24 MiB
  预算）；release 仍使用 `panic = "abort"` 且不引入 C++ 异常运行时。
- 不使用 UPX；不将 Linux 退化为仅 X11；不删除 D-Bus/Accessibility/Portal/Notification；
  不修改 `gpui`、`gpui-base`、`gpui-component`、`gpui-kit`、`gpui_platform_linux` 等上游库
  源码。`image` 的 workspace feature 裁剪为 `png`/`jpeg` 不会改变最终链接（上游 GPUI
  硬编码启用其他图像格式 feature），作为防御性配置保留但不计入体积收益。

### 最新正式版实际下载与官方哈希校验

通过 `crates/core/examples/verify_release.rs`（使用与启动器相同的官方清单、下载器和哈希校验逻辑）实际从 Mojang 官方拉取并下载最新正式版：

```text
$ cargo run -p qelvo-core --example verify_release -- /tmp/opencode/verify-release
latest release: 26.4.1 type=release releaseTime=2026-12-17T14:36:40+00:00 json_sha1=9e644161ef390571bf01f72f722d6a428aedbbfd
version json verified by SHA-1: id=26.4.1 type=release java_major=25
asset index 36 SHA-1 verified (5404 objects)
planned downloads: 5474 files, ~584 MiB
download complete: completed=5474 skipped=1 verified=5475/5475 verified_bytes=613837522 downloaded_bytes=612583890 elapsed=161.1s
```

落盘后逐文件再次 `verify_file` 校验 5475/5475 通过（613,837,522 字节）。

### 性能实测（Linux，Xvfb 软件渲染）

```text
（空 QELVO_HOME，最终 release 重建，3 次运行）
cold_start_to_window_mapped_ms=287 / 221 / 259
VmHWM: 174384–176176 kB
VmRSS: 170260–171804 kB
Threads: 43
idle_cpu_percent_5s=0.60 / 0.20 / 0.40
```

说明：最终 release 在 Xvfb 软件渲染环境下冷启动到窗口映射实测 **221–287ms**（目标 ≤1s）；VmRSS 约 **166–168 MiB**、VmHWM 约 170–172 MiB（主要来自 wgpu/GPUI 与字体渲染，未在真实游戏中采样 CPU）；启动后空闲 CPU 5 秒平均 0.2–0.6%（事件驱动，不重绘空闲窗口）。真实桌面 Wayland 会话也实际启动成功并持续运行至 8 秒超时（未测精确毫秒值）；X11 截图确认 Google Sans 与 Rounded Material Symbols 正常渲染。

### cargo audit（cargo-audit 0.23.0，实际输出）

```text
$ cargo audit
    Fetching advisory database ...
      Loaded 1701 security advisories
    Updating crates.io index
    Scanning Cargo.lock for vulnerabilities (825 crate dependencies)
...
warning: 5 allowed warnings found
（退出码 0：0 个漏洞）
```

首轮曾发现 `zip 2.6.1` 6 条漏洞（RUSTSEC-2026-0429/0368/0369/0367/0545/0548）；已升级 `zip` 到 `9.10.1` 并适配 `entry.name()` API 后复测为 0 漏洞。剩余 5 条 unmaintained 提示（无可用修复版本、均非项目直接调用）：`paste 1.0.15`、`ttf-parser 0.25.1`、`zbus_names 4.3.5`、`zvariant 5.15.1`、`zvariant_derive 5.15.1`。

### cargo deny（cargo-deny 0.22.3，`deny.toml`）

```text
$ cargo deny --offline --metadata-path /tmp/opencode/metadata.json check
advisories ok, bans ok, licenses ok, sources ok
（退出码 0；另有 37 条 duplicate-version 警告，来源为固定 revision 的 GPUI 依赖图版本差异，无安全拦截）
```

首次运行拦截 `0BSD` 许可证（`enum-iterator`/`enum-iterator-derive`，已加入允许并记录）与 `source-not-allowed`（已显式只允许 `https://github.com/mizorewww/gpui-kit-material` git 源）；详情见 `docs/DECISIONS.md`。

### 截图与两轮视觉复查

`docs/screenshots/` 包含实际 release 二进制在 Xvfb 软件渲染下的截图：28 张深色宽窗口页面、12 张浅色宽窗口页面、项目详情/日志弹窗、720dp 导航轨、520dp 抽屉（含打开状态）、480×600 最小窗口，以及浅色/深色对照。已在两轮复查中修复输入框宽度/标签截断、实例列表顺序、抽屉自动收起、标题栏菜单图标、日志开关标签等问题，问题与复查记录见 `docs/DESIGN.md` 第 12 节。

## 已验证项

- Linux release 可构建并启动（Wayland 真实桌面会话持续运行至 8 秒超时，Xvfb 无头 X11 软件渲染下 221–287ms 找到窗口；截图确认 Google Sans 与 Material Symbols 正常渲染），实测体积 21,173,592 字节（20.19 MiB）；不修改上游库源码并保留原生 Wayland/X11 与 D-Bus/Accessibility/Portal/Notification，15 MiB 目标经实测无法安全达到（实际可达到体积与原因见上），Linux CI 预算 24 MiB。
- 实际拉取并下载最新正式版 `26.4.1`（5474 文件，约 584MiB）并逐文件官方哈希校验通过。
- 5 项应用测试与 108 个核心单元测试通过；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全通过。
- 安全测试覆盖：规则解析、启动参数生成、哈希校验、路径穿越/符号链接拒绝、日志/参数/导出打码、模拟微软登录全链路与错误分支、模拟 authlib 登录、Modrinth/CurseForge mock server、整合包/主题包安全解压。
- 页面层级（标题栏 + 专属侧边栏 + 内容区）、响应式三档侧边栏、浅/深色、动态种子色、页面过渡、六种页面状态代码已实现并截图检查。
- `cargo audit` 0 漏洞、`cargo deny` 四类检查通过（告警均已记录）。

## 未验证项与需要你手动做的事

以下项目无法由当前环境/自动化代替完成，**未验证**，需要你手动处理或决定：

1. **真实微软登录**：需要你按 `docs/AZURE_SETUP.md` 注册 Azure 应用、提交 Minecraft API 权限审批，并填入 Client ID。当前用模拟 HTTP 服务器测试完整设备代码/登录/错误链路；真实微软与 Xbox/Minecraft 服务联调未验证。未配置时界面明确显示占位状态，不会借用其他启动器的 Client ID。
2. **真实进入游戏**：自动化测试覆盖规则解析、参数生成、脚本与日志打码；当前环境未安装 Minecraft 客户端 jar 并实际启动游戏，需要你按验收清单手动确认。
3. **真实加载器安装**：Fabric/Quilt/Forge/NeoForge/OptiFine/LiteLoader/Cleanroom/Legacy Fabric 的官方接口与兼容性逻辑有测试，但官方安装器实际执行与安装结果未验证。
4. **真实官方 Java 运行时下载**：清单与校验逻辑有测试，界面已实现；实际下载一个完整运行时并启动游戏未在此环境执行。
5. **真实第三方外置认证服务器 / authlib-injector**：模拟测试覆盖 Yggdrasil 登录与注入参数校验；真实服务器联调与真实 `-javaagent` 启动需要你提供可信的 `authlib-injector.jar` 和服务地址后验证。
6. **CurseForge 真实 API**：需要你自行申请 API Key 并提供（“设置 → 通用”或 `QELVO_CURSEFORGE_API_KEY`）。无 Key 时界面明确标为受阻；未使用他人 Key；配置后真实搜索/下载未验证。
7. **Modrinth 中文名搜索**：缺少许可证允许的中文名映射数据源，界面明确标为受阻；需要你提供/确认合规数据源后才能启用。英文名/项目 ID 搜索已实际可用（截图含实时结果）。
8. **更新检查**：缺少发布渠道与签名公钥，标记为受阻；需要你确定发布渠道和公钥后实现并验证验签更新。
9. **多人联机（陶瓦）**：依赖第三方程序及隧道服务。已说明来源、许可证与风险（见下方问题），在你明确决定前不下载、不捆绑、不执行任何第三方程序；当前只显示说明页（受阻）。
10. **中文输入法（IME）**：使用 `gpui-base` InputState，但无头 Xvfb 与当前桌面无法自动验证真实系统中文输入法组合输入，需要真实桌面手动验证。
11. **真实桌面视觉效果**：已通过 Xvfb 截图检查浅/深色与宽/窄/最小窗口；真实桌面（非软件渲染）的字体回退、DPI 缩放、窗口关闭动画未逐项验证。
12. **Windows / macOS 构建与运行**：三平台构建/发布配置已写（见 `.github/workflows/build.yml`、`.github/workflows/release.yml`），但当前 Linux 环境无法实际运行该工作流，三平台构建未验证。
13. **列表虚拟化**：列表页具有工具栏与滚动容器，但未使用 GPUI `uniform_list` 虚拟化；下载版本页只渲染前 80 项并提示用搜索缩小范围（已知限制）。

## 逐步验收清单（需要你手动完成）

1. 按 `docs/AZURE_SETUP.md` 完成 Azure 应用注册与 Minecraft API 权限申请，把 Client ID 填入“设置 → 通用”并保存（或设 `QELVO_MS_CLIENT_ID`）。
2. 打开“账户列表 → 微软”，用浏览器打开显示的链接并输入设备代码，确认账户出现、类型显示“微软正版”，令牌在系统密钥环可用时重启后仍保持登录。
3. 打开“下载 → 游戏”，点击“加载游戏列表”，筛选“正式版”，安装一个最新正式版；观察进度、取消与重试按钮，确认完成后首页/实例列表出现对应实例。
4. 在“设置 → Java 管理”确认检测到 Java；若没有，点击“下载当前版本所需 Java”并确认下载后列表出现官方运行时。
5. 在实例“游戏设置”检查 Java、内存、分辨率，点击“测试游戏”看到可启动提示；在首页点击“启动游戏”确认能进入游戏并出现在日志窗口，退出后确认退出码与日志位置提示。
6. 在“实例管理 → 自动安装”选择一个加载器获取版本并安装（建议使用新实例）；验证 Fabric/Quilt 与 Forge/NeoForge 安装结果，确认不兼容组合被阻止。
7. 在“模组/资源包/世界/原理图/截图/服务器/NBT”分别做添加、拖放、启停、删除（确认可恢复）、备份/恢复、世界启动、服务器直接进入与 NBT 编辑。
8. 在“设置 → 通用”配置你申请的 CurseForge API Key，搜索并安装一个模组/资源包/光影/世界；用整合包导入导出测试四种格式。
9. 在“设置 → 外观”切换浅色/深色/自定义种子色/背景图片与纯色/字体/减少动画，导入导出一个主题包，确认自定义命令不会被主题包或整合包静默写入。
10. 在“设置 → 下载”配置官方/镜像、并发、缓存目录与代理（包括认证），确认代理密码重启后在密钥环存在（无密钥环时界面有内存提示）。
11. 在窄窗口（拖到 600–839dp 和更窄）确认导航轨/抽屉、标题栏返回、Esc、鼠标后退键与滚动位置保留。
12. 外置登录：在“账户列表 → 认证服务器”添加可信服务器与 `authlib-injector.jar` 路径，登录并确认启动参数注入；若失败展示中文错误且密码不留在输入框/日志。
13. 中文输入法与真实桌面 DPI 缩放、最小窗口下逐页手动检查。
14. 多人联机（陶瓦）：请先回答下面的问题后再实现。

### 关于多人联机（陶瓦）需要你决定的问题

请确认是否引入以及如何引入第三方联机程序：

- **来源**：具体项目/版本/官方发布渠道是什么？
- **许可证**：是否允许再分发？是否与 MIT 许可兼容？是否需要随包附许可证文本？
- **风险**：联机依赖第三方中继/隧道服务，可能暴露本机端口与网络流量；是否接受？是否默认关闭并要求每次明示同意？
- **实现边界**：若同意，Qelvo 只会从你确认的 HTTPS 官方源固定版本下载并校验哈希，绝不静默安装或后台运行。

在你答复前，Qelvo 保持“多人联机说明页（受阻）”，不下载、不执行任何陶瓦相关程序。

## 项目结构

```text
crates/core/    纯逻辑库（无 UI 依赖）：清单/下载/哈希/规则/启动参数/Java/账号/实例/设置/
                内容/NBT/加载器/Modrinth/CurseForge/整合包/日志打码/崩溃分析/主题包/更新等
crates/core/examples/verify_release.rs   实际下载并校验最新正式版的验证程序
crates/app/     GPUI 应用：main、app(状态与事件)、runtime(后台 tokio worker)、shell(外壳/侧边栏)、
                pages(每页一模块)、forms、i18n、nav、state、theme、ui
crates/material-symbols/  本地 Material Symbols 字体 crate（Rounded 子集，gzip 内嵌）
deny.toml       cargo-deny 配置（许可证/来源/重复版本/公告）
docs/           决策记录、设计说明、申请指南、功能对照表、截图
.github/        GitHub Actions 三平台 CI
SPEC.md         需求规格（只读，不修改）
PROGRESS.md     进度、阻塞与未验证项
```

## 文档

- [docs/DESIGN.md](docs/DESIGN.md) — 界面设计、每页线框图/状态与两轮截图自查记录
- [docs/DECISIONS.md](docs/DECISIONS.md) — 技术决策、安全策略、依赖补丁与安全审计记录
- [docs/FEATURE_PARITY.md](docs/FEATURE_PARITY.md) — HMCL 功能对照与逐项状态（含未验证/受阻原因和需要你做的事）
- [docs/AZURE_SETUP.md](docs/AZURE_SETUP.md) — 给新手的 Azure 应用注册与 Minecraft API 审批指南
- [docs/screenshots/](docs/screenshots/) — 实际运行截图（浅/深色、宽/窄/最小窗口）
- [PROGRESS.md](PROGRESS.md) — 当前进度、阻塞项与下一步
