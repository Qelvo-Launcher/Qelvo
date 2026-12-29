# 微软登录应用注册指南（给新手）

Qelvo 使用微软的 **设备代码流程** 登录：启动器显示一个短代码，你在浏览器里输入代码并登录，
不需要内嵌浏览器，也不接触你的密码。为了使用微软账号，Qelvo 需要一个由**你本人**创建的
Azure 应用 Client ID。请不要使用其他启动器的 Client ID。

> 官方文档会更新，页面名称可能略有变化；以微软官方页面为准。
> 参考入口：
> - Azure 门户：https://portal.azure.com/
> - Microsoft Entra 应用注册文档：https://learn.microsoft.com/entra/identity-platform/quickstart-register-app
> - Minecraft 认证服务（Minecraft Services API）申请说明：https://help.minecraft.net/hc/en-us/articles/27870484040333

## 第一步：注册应用

1. 用你的微软账号登录 https://portal.azure.com/ 。
2. 顶部搜索 “Microsoft Entra ID”（旧名 Azure Active Directory）并打开。
3. 在左侧菜单找到 “应用注册”（App registrations）→ 点击 “新注册”（New registration）。
4. 名称填 `Qelvo`（随意，只要自己认得）。
5. “受支持的帐户类型”选择 **个人 Microsoft 帐户以及组织目录中的帐户**
   （Accounts in any organizational directory and personal Microsoft accounts）。
6. “重定向 URI”留空（设备代码流程不需要重定向 URI）。
7. 点击 “注册”。注册完成后，在概览页复制 **应用程序(客户端) ID**（Application (client) ID），
   它看起来像一串 `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`。这就是 Client ID。

## 第二步：允许公共客户端设备代码流程

1. 在应用左侧打开 “身份验证”（Authentication）。
2. 找到 “高级设置”（Advanced settings）里的 **允许公共客户端流**
   （Allow public client flows），设为 **是**（Yes），然后点击保存。
   （设备代码流程属于公共客户端，必须打开此项。）

## 第三步：申请 Minecraft API 权限

Minecraft 的登录接口（Xbox Live → XSTS → Minecraft Services）现在要求应用获得批准：

1. 按 Minecraft 官方帮助页面的说明提交申请（填写你的 Azure Client ID、应用名称、
   用途说明等；个人启动器用途按官方表单要求填写）。
2. 等待微软/Minecraft 审核通过。新应用通常**需要审批**，未获批时登录会在
   “Xbox/XSTS”步骤返回“应用未获批”错误，Qelvo 会给出中文解释。
3. 审批通过后，不需要在这里配置额外的 API 权限；Minecraft 认证服务使用 Xbox Live
   与 Minecraft Services 自己的设备代码/令牌接口（`login.live.com`、`user.auth.xboxlive.com`、
   `xsts.auth.xboxlive.com`、`api.minecraftservices.com`）。
   如果官方页面要求你在 Azure 中添加权限，请完全按官方说明操作，不要添加无关权限。

## 第四步：把 Client ID 交给 Qelvo

任选其一：

- 启动 Qelvo → “设置 → 通用”，在 “Microsoft Client ID” 输入框粘贴上面的 Client ID 并保存
  （保存到配置目录的 `microsoft.json`；具体配置目录以“设置 → 关于”页显示为准）；
- 或者设置环境变量 `QELVO_MS_CLIENT_ID=<Client ID>` 后启动 Qelvo（环境变量优先于文件）。

Client ID 不是密钥，可以公开；但 Qelvo 仍不会把它写进日志（日志中只显示是否已配置）。
不要在这里填入客户端密码（Client Secret）——设备代码流程不需要，也不应把密钥放进桌面应用。

## 第五步：在 Qelvo 里登录

1. 打开“账户列表” → 点击“微软”添加账户。
2. 启动器会显示一个大号短代码（例如 `ABCD-EFGH`）和倒计时。
3. 点击 “打开浏览器” 或手动访问 https://microsoft.com/devicelogin ，输入短代码。
4. 用拥有 Minecraft Java 版的微软账号登录并同意。
5. 回到 Qelvo，等待状态变为“已登录”，然后检查是否显示你的 Minecraft 档案。

### 常见错误

| 提示 | 含义与解决办法 |
|---|---|
| 未购买游戏 | 该微软账号没有 Minecraft Java 版所有权。请用已购买的账号，或先在官网购买/迁移。 |
| 没有 Xbox 档案 | 账号尚未创建 Xbox 玩家代号。到 xbox.com 或 Xbox 应用创建档案后重试。 |
| 儿童账号/家庭限制 | 账号受家庭安全或年龄限制。请让家长/组织管理员允许该应用，或使用成人账号。 |
| 应用未获批 | Azure 应用未获 Minecraft 认证审批，或 Client ID 填错。按第三步申请/等待审批，并核对 Client ID。 |
| 设备代码过期 | 代码 15 分钟后失效，重新点击“微软”获取新代码。 |
| 没有可用密钥环 | Linux 上未运行 Secret Service（如 GNOME Keyring / KWallet）。Qelvo 会把登录状态仅保存在内存里，并在界面提示；安装并登录系统的密钥环服务后重启 Qelvo 可持久保存。**不会**把令牌写到明文文件。 |

## 安全提醒

- 不要把授权码、访问令牌或刷新令牌发给任何人。
- Qelvo 不会要求你输入微软密码。
- 如果怀疑令牌泄漏，到微软账户安全页面撤销该应用的访问权限。
