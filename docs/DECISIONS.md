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
- **feature 最小化**：`gpui-kit-material` 只启用 `full` 和 `serde`，不启用会编入四套
  Material Symbols 字体（约 50MB）的 `embedded-symbols`。界面所有图标统一使用 Rounded
  样式，因此只直接依赖 `gpui-material-symbols-rounded = "=0.1.0"`，启动时用
  `Asset::Font(Style::Rounded).provide(...)` 注册该字体；这使 release 体积从约 79MB 降到
  50MB 以内（实测数字见 README/PROGRESS）。`dynamic-color` 包含在 `full` 中。
- **构建配置**：dev 依赖 `opt-level = 3`（GPUI 在未优化依赖下很慢）；release 开启
  `lto = "fat"`、`codegen-units = 1`、`strip = true`、`panic = "abort"`，控制体积。
  构建时 Cargo 会提示 `[patch.crates-io]` 中的 `gpui-fast` 未使用：这是库 README 固定
  补丁清单的一部分，未启用 `gpui-kit/gpui-fast` feature，因此保留提示而不启用额外后端。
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

（将在安装/运行工具后补充；若环境无法获取工具或数据库，会写明“未运行”及原因。）
