# Qelvo 进度

> 每个里程碑结束时运行 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`，提交 Git 并更新本文件。
> 未验证的内容一律标注“未验证”。

## 当前状态

- 里程碑 1–11 的代码、文档、发布构建与验证已完成：最终 release **21,173,592 bytes（20.19 MiB）**（较此前 45,684,376 bytes / 43.57 MiB 减少 53.65%；保留原生 Wayland/X11、Google Sans 400/500/700 与 Rounded Material Symbols、D-Bus/Accessibility/Portal/Notification 且不修改上游库源码，15 MiB 目标无法安全达到，Linux CI 预算为 24 MiB）；5 项应用测试 + 108 项核心单元测试通过；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；`cargo audit` 0 漏洞（zip 已升级 9.10.1）；`cargo deny` 四类通过；最新正式版 26.4.1 实际下载 5475 个文件并逐个校验通过；55 张实际截图已保存于 `docs/screenshots/`；冷启动/内存/CPU 实测记录在 README。
- `qelvo-core`：24 个模块、**108** 个单元测试通过（含新增的 authlib-injector 登录/注入参数测试）。
- 应用：`crates/app` 全部页面（首页、账户列表、实例列表、实例管理、世界管理、下载中心、项目详情、设置、多人联机说明页）已实现并可在 Linux 桌面/无头 Xvfb 运行。
- 最终验证命令输出见 `README.md`；以下仅记录进度与证据位置。

## 里程碑

1. **技术验证**：release 二进制在 Linux（Wayland 与 Xvfb 软件渲染）可构建启动并绘制中文/Material 界面；实测体积 21,173,592 bytes（20.19 MiB），当前 Linux CI 体积预算 24 MiB；15 MiB 目标在保留 Wayland/X11、字体图标、D-Bus/Accessibility/Portal/Notification 且不修改上游库源码的约束下无法安全达到（详见 README 与 `docs/DECISIONS.md`）。截图见 `docs/screenshots/`。
2. **设计文档、功能对照表、主题、应用外壳与导航**：完成 `docs/DESIGN.md`、`docs/DECISIONS.md`、`docs/FEATURE_PARITY.md`；标题栏 + 每页专属侧边栏 + 内容区、返回/Esc/鼠标后退、响应式完整侧边栏/导航轨/抽屉、浅/深色与 SeedScheme 动态配色、减少动画、页面过渡均已实现并截图。
3. **core 版本清单与下载 + 游戏下载页**：已完成；实际从 Mojang 官方清单拉取最新正式版 `26.4.1`，下载 5474 个文件（约 584 MiB）并逐个按官方 SHA-1/SHA-256 校验通过（见 README 实际输出）；游戏下载页与任务面板已实现并截图。
4. **Java 检测/下载/管理**：已完成；核心测试覆盖检测、解析、官方清单选择与路径穿越防护；设置页 Java 管理界面已截图；真实下载官方运行时未验证。
5. **账号（模拟测试）与启动、日志窗口**：已完成；模拟 HTTP 测试覆盖设备代码→Xbox→XSTS→Minecraft→所有权→档案与错误分支；日志窗口、崩溃分析、启动计划生成与打码测试通过；真实微软登录与真实进入游戏需用户按 README 验收清单手动验证。
6. **实例管理、游戏设置预设、启动器设置**：已完成；全局预设/实例覆盖、8 个设置分页、Java 管理、外观/主题包、下载/代理设置、通用设置（更新检查受阻提示、Client ID、日志打码导出）均已实现并截图；完整交互需手动验收。
7. **加载器自动安装**：已完成（真实安装未验证）；兼容性测试覆盖 Fabric/Quilt/Forge/NeoForge/OptiFine/LiteLoader/Cleanroom/Legacy Fabric 及配套项；本地安装包与真实加载器安装器需用户手动验收。
8. **内容管理**：已完成；模组/资源包/光影/世界/原理图/截图/服务器/NBT 核心与页面实现并截图；完整拖放/点击交互需手动验收。
9. **Modrinth、CurseForge 下载中心与整合包**：Modrinth 与整合包格式测试通过；CurseForge 需用户提供 API Key（受阻）；Modrinth 中文名搜索缺合规数据源（受阻）；下载中心与详情页已实现并截图。
10. **离线与外置登录、主题与背景、崩溃分析、更新检查、多人联机**：离线/外置登录、皮肤模型/本地 PNG 预览、主题与背景、崩溃分析已实现并测试；更新检查缺发布渠道与签名公钥（受阻）；多人联机（陶瓦）已先说明风险/来源/许可证问题，等待用户决定（受阻，不下载不执行）。
11. **UI 打磨、性能测量、打包、CI、文档**：截图两轮复查、冷启动/内存/CPU 实测、`cargo audit`/`cargo deny`、README、docs 与三平台 CI 配置见 README 与 `docs/screenshots/`；体积通过 release profile、feature/依赖裁剪、clang/lld release 链接参数与 gzip 内嵌字体从 45,684,376 bytes 降至 21,173,592 bytes（-53.65%；后续恢复保留 `.eh_frame`/`.eh_frame_hdr` 后 Linux release 实测 24,080,368 bytes / 22.96 MiB，仍低于 24 MiB 预算），Linux CI 预算收紧为 24 MiB，Windows/macOS 仍为 50 MiB；Windows/macOS CI 未实际运行（未验证）。

## 阻塞项（需要用户操作/决定）

- **真实微软登录**：需要用户按 `docs/AZURE_SETUP.md` 注册 Azure 应用、提交 Minecraft API 权限审批并提供 Client ID（可设 `QELVO_MS_CLIENT_ID` 或保存在设置 → 通用）。当前用模拟服务器测试，界面显示明确标注的占位状态。
- **CurseForge 下载中心**：需要用户申请 API Key 并提供（`QELVO_CURSEFORGE_API_KEY` 或设置 → 通用）；不得使用其他项目的 Key。无 Key 时界面显示受阻提示。
- **Modrinth 中文名搜索**：需要许可证允许的中文名映射数据源，否则界面标为受阻。
- **更新检查**：缺少发布渠道与签名公钥；按安全要求拒收未验签更新，界面标为受阻。
- **多人联机（陶瓦）**：依赖第三方程序。需要先向用户说明来源、许可证和风险，由用户书面决定是否引入；当前仅提供说明页，不下载不执行任何第三方程序。
- **真实游戏启动/加载器安装器/官方 Java 运行时下载/外置认证服务器**：自动化测试覆盖逻辑、参数、打码与模拟流程，但真实进入游戏、Forge/NeoForge/OptiFine 等安装器执行、第三方认证服务器联调、authlib-injector.jar 实际注入需用户手动验收。
- **Windows/macOS 构建**：CI 工作流已配置，但当前 Linux 环境无法实际运行该工作流，三平台构建标记为未验证。

## 未验证项

见 `docs/FEATURE_PARITY.md` 中标注“已完成（未验证）”或“受阻”的行，以及 README 的“未验证项与需要你手动做的事”列表。包括但不限于真实桌面视觉效果/IME/DPI 缩放、完整键盘遍历、完整界面点击流程、真实第三方服务联调、Windows/macOS 构建。
