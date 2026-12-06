import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

/// Lightweight localization layer for the Flutter UI.
///
/// English strings are used as translation keys so a missing entry always
/// falls back to readable text. Placeholders use `{name}` and are filled from
/// the optional argument map, for example:
///
/// ```dart
/// tr('{count} mods', {'count': 3});
/// ```
class QelvoLocalizations {
  const QelvoLocalizations(this.locale);

  final Locale locale;

  static const supportedLocales = <Locale>[Locale('en'), Locale('zh')];

  /// The locale currently rendered by the app. Widgets should prefer
  /// [of] during `build`; this is mainly for code that has no build context
  /// (controller labels, model helpers and so on).
  static QelvoLocalizations current = const QelvoLocalizations(Locale('zh'));

  static QelvoLocalizations of(BuildContext context) {
    return Localizations.of<QelvoLocalizations>(context, QelvoLocalizations) ??
        current;
  }

  /// Maps a persisted language tag (for example `zh-CN` or `en-US`) to a
  /// Flutter locale.
  static Locale localeFor(String language) {
    final tag = language.trim().toLowerCase();
    if (tag.startsWith('zh')) return const Locale('zh');
    return const Locale('en');
  }

  /// The persisted language tag for a locale.
  static String tagFor(Locale locale) =>
      locale.languageCode == 'zh' ? 'zh-CN' : 'en-US';

  bool get _zh => locale.languageCode == 'zh';

  String t(String message, [Map<String, Object?>? args]) {
    var text = _zh ? (_zhTranslations[message] ?? message) : message;
    if (args != null && args.isNotEmpty) {
      for (final entry in args.entries) {
        text = text.replaceAll('{${entry.key}}', '${entry.value}');
      }
    }
    return text;
  }

  String get home => t('Home');
  String get versions => t('Versions');
  String get downloads => t('Downloads');
  String get multiplayer => t('Multiplayer');
  String get tasks => t('Tasks');
  String get settings => t('Settings');
  String get accounts => t('Accounts');
  String get instanceSettings => t('Instance settings');
  String get about => t('About');
  String get installGame => t('Install game');
  String get cancel => t('Cancel');
  String get close => t('Close');
  String get retry => t('Retry');
}

/// Translates [message] using the locale currently rendered by the app.
String tr(String message, [Map<String, Object?>? args]) =>
    QelvoLocalizations.current.t(message, args);

/// Translates task titles produced by the Rust core, which contain runtime
/// values such as instance, mod or file names.
String trTaskTitle(String title) {
  const patterns = <(String, String, String)>[
    ('Launching ', 'Launching {name}', 'name'),
    ('Installing Java ', 'Installing Java {major}', 'major'),
    ('Installing ', 'Installing {name}', 'name'),
    ('Importing modpack ', 'Importing modpack {name}', 'name'),
    ('Downloading ', 'Downloading {name}', 'name'),
    ('Updating ', 'Updating {name}', 'name'),
    ('Repairing ', 'Repairing {name}', 'name'),
  ];
  for (final (prefix, key, argument) in patterns) {
    if (title.startsWith(prefix)) {
      return tr(key, {argument: title.substring(prefix.length)});
    }
  }
  if (title == 'Exporting modpack') return tr('Exporting modpack');
  return title;
}

/// Simplified Chinese translations keyed by their English source string.
const _zhTranslations = <String, String>{
  // Navigation and shell.
  'Home': '首页',
  'Versions': '版本管理',
  'Downloads': '下载',
  'Multiplayer': '联机',
  'Tasks': '任务',
  'Settings': '设置',
  'Accounts': '账户',
  'Instance settings': '实例设置',
  'About': '关于',
  'Install game': '安装游戏',
  'Cancel': '取消',
  'Close': '关闭',
  'Retry': '重试',
  'OK': '确定',
  'Back': '返回',
  'Save': '保存',
  'Delete': '删除',
  'Remove': '移除',
  'Add': '添加',
  'Install': '安装',
  'Update': '更新',
  'Search': '搜索',
  'Refresh': '刷新',
  'Open file': '打开文件',
  'Open folder': '打开文件夹',
  'Open game directory': '打开游戏目录',
  'Initializing…': '正在初始化…',
  'Initialization failed: {error}': '初始化失败：{error}',
  'Minimize': '最小化',
  'Maximize': '最大化',
  'Restore': '还原',
  'Importing {name}': '正在导入「{name}」',
  'Installing {name}': '正在安装「{name}」',
  'Launching {name}': '正在启动「{name}」',
  'Importing modpack {name}': '正在导入整合包「{name}」',
  'Downloading {name}': '正在下载「{name}」',
  'Updating {name}': '正在更新「{name}」',
  'Repairing {name}': '正在校验「{name}」',
  'Installing Java {major}': '正在安装 Java {major}',
  'Exporting modpack': '正在导出整合包',
  'Reading modpack…': '正在读取整合包…',
  'Instance not found': '实例不存在',
  '{count} task': '{count} 个任务',
  '{count} tasks': '{count} 个任务',
  'Minecraft {version}': 'Minecraft {version}',
  'Minecraft: Java Edition': 'Minecraft: Java 版',
  'Install a version to begin': '安装一个版本即可开始',
  'Ready when you are': '准备开始游戏',
  'No games yet': '还没有游戏',
  'Install a Minecraft version or import a modpack to start.':
      '安装一个 Minecraft 版本或导入整合包即可开始。',
  'Running': '运行中',
  'Add account': '添加账户',
  'Offline / Microsoft / External': '离线 / 微软 / 外置登录',
  'My versions': '我的版本',
  'No versions': '暂无版本',
  'Manage all versions': '管理所有版本',
  'Game directory': '游戏目录',

  // About.
  'Version {version}': '版本 {version}',
  'A fast, cross-platform Minecraft: Java Edition launcher built with Flutter and Rust.':
      '一个基于 Flutter 与 Rust 构建的快速、跨平台 Minecraft: Java 版启动器。',
  'Environment': '环境',
  'Operating system': '操作系统',
  'Data directory': '数据目录',
  'Open data directory': '打开数据目录',
  'Components': '组件',
  'Qelvo uses Flutter and Rust. Minecraft files come from Mojang, Fabric, Forge, NeoForge, Quilt and Azul. Brand marks belong to their respective owners and are used only to identify the corresponding platforms.':
      'Qelvo 使用 Flutter 与 Rust 构建。Minecraft 文件来自 Mojang、Fabric、Forge、NeoForge、Quilt 与 Azul。'
      '各品牌标识归其各自所有者所有，仅用于识别对应平台。',

  // Instances.
  '{count} instances': '{count} 个实例',
  'Import modpack': '导入整合包',
  'Install new game': '安装新游戏',
  'No game instances': '还没有游戏实例',
  'Install a Minecraft version or import an existing modpack.':
      '安装一个 Minecraft 版本，或导入现成的整合包。',
  'Exporting modpack…': '正在导出整合包…',
  'Exporting…': '正在导出…',
  'Delete instance': '删除实例',
  "This removes the instance's mods, worlds and configuration. This cannot be undone.":
      '该实例的 Mod、世界与配置将一并删除，此操作无法撤销。',
  'Duplicate': '复制实例',
  'Export modpack': '导出整合包',
  'Verify files': '校验文件',
  'Verify game files': '校验游戏文件',
  '{count} Mods': '{count} 个 Mod',
  'Never': '从未',
  'Just now': '刚刚',
  '{count} min ago': '{count} 分钟前',
  '{count} h ago': '{count} 小时前',
  '{count} d ago': '{count} 天前',

  // Tasks.
  'No tasks': '没有任务',
  'Tasks appear here while installing games or downloading content.':
      '安装游戏或下载内容时，任务会显示在这里。',
  'Cancelling…': '正在取消…',
  'Cancel all': '取消全部',
  'Task': '任务',
  'This task is no longer available.': '该任务已不可用。',
  'Working…': '正在进行…',
  '{done} / {total} files': '{done} / {total} 个文件',
  'Files': '文件',
  'Preparing the file list…': '正在准备文件列表…',
  'No file details were recorded.': '没有记录文件详情。',
  'Completed': '已完成',
  'Failed': '失败',
  'Cancelled': '已取消',
  'Cancel task': '取消任务',
  'Task failed': '任务失败',

  // Create instance.
  'Missing Minecraft version': '缺少 Minecraft 版本',
  'Enter an instance name': '请输入实例名称',
  'Wait for the loader versions to finish loading': '等待加载器版本加载完成',
  'Select a loader version': '请选择加载器版本',
  'Failed to load loader versions: {error}': '加载加载器版本失败：{error}',
  'Instance name': '实例名称',
  'Choose what to install': '选择要安装的内容',
  'Fetching versions…': '正在获取版本…',
  'Latest': '最新版本',
  'Loader version': '加载器版本',
  'No builds found': '没有找到可用版本',
  '{count} versions': '{count} 个可用版本',
  'This loader has no build for Minecraft {version}. Choose another loader or game version.':
      '该加载器没有适用于 Minecraft {version} 的版本。请选择其他加载器或游戏版本。',
  'Max memory': '最大内存',
  'Game files, Java and loaders are downloaded on demand into isolated directories.':
      '游戏文件、Java 运行时与加载器会按需下载，并隔离存放在独立目录中。',
  'Creating…': '正在创建…',
  'Loading versions…': '正在加载版本…',
  'Vanilla': '原版',

  // Accounts.
  'Add offline account': '添加离线账户',
  'Username, e.g. Steve': '用户名，例如 Steve',
  'Offline accounts need no password and work on offline servers and singleplayer.':
      '离线账户无需密码，仅适用于离线服务器与单人游戏。',
  '{count} accounts': '{count} 个账户',
  'Offline account': '离线账户',
  'External login': '外置登录',
  'Sign in with Microsoft': '使用 Microsoft 登录',
  'No accounts yet': '还没有账户',
  'Add a Microsoft account for skins and online servers, or create an offline account.':
      '添加 Microsoft 账户以使用正版皮肤与服务器，或创建离线账户。',
  'External login downloads and injects authlib-injector at launch.':
      '外置登录会在启动时下载并注入 authlib-injector。',
  'External Login': '外置登录',
  'External authentication server': '外部认证服务器',
  'Enter a server address': '请输入服务器地址',
  'Could not read server metadata: {error}': '无法读取服务器元数据：{error}',
  'unknown error': '未知错误',
  'Enter your username and password': '请输入用户名和密码',
  'Step 1 of 2 · Server address': '第 1 步 / 共 2 步 · 服务器地址',
  'Step 2 of 2 · Account': '第 2 步 / 共 2 步 · 账户',
  'Authentication endpoint': '认证服务器地址',
  'Qelvo will read the endpoint metadata to detect the server name.':
      'Qelvo 将读取端点元数据以识别服务器名称。',
  'Change': '更改',
  'Username or email': '用户名 / 邮箱',
  'Password': '密码',
  'Skip probe': '跳过探测',
  'Probe': '探测',
  'Sign in': '登录',
  'Current': '当前',
  'Use this account': '设为当前',
  'Remove account': '移除账户',
  'The locally stored login token will be deleted.': '本地保存的登录令牌会被删除。',
  'Remove {name}?': '移除「{name}」？',
  'Reopen page': '重新打开页面',
  'Open sign-in page': '打开登录页面',
  'Device code copied': '设备代码已复制',
  'Copy code': '复制代码',
  'Waiting for authorization · {time}': '等待授权 · {time}',
  'expired': '已过期',
  '1. Open the link below\n2. Enter the device code and sign in\n3. Return to Qelvo; the account is added automatically':
      '1. 打开下面的链接\n2. 输入设备代码并完成登录\n3. 返回 Qelvo，账户会自动添加',
  'Microsoft': 'Microsoft',
  'Offline': '离线',
  'Java': 'Java',

  // Browse and content.
  'Game': '游戏',
  'Mod': 'Mod',
  'Modpack': '整合包',
  'Resource Packs': '资源包',
  'Shaders': '光影',
  'Search Minecraft versions': '搜索 Minecraft 版本',
  'Search projects': '搜索项目',
  'Game version': '游戏版本',
  'All versions': '全部版本',
  'Loader': '加载器',
  'All': '全部',
  'Legacy': '旧版',
  'No matching versions': '没有匹配的版本',
  'Try a different search term.': '尝试更换搜索关键词。',
  'Search for content': '搜索内容',
  'Search mods, modpacks, resource packs and shaders on Modrinth or CurseForge.':
      '在 Modrinth 或 CurseForge 搜索 Mod、整合包、资源包与光影。',
  'No results': '没有结果',
  'Try a different query or loosen the version and loader filters.':
      '尝试更换关键词或调整版本与加载器筛选条件。',
  'Create an instance before installing content': '请先创建实例，再安装内容',
  'Create an instance first': '请先创建实例',
  'Snapshot': '快照',
  'Old': '远古',
  'Release': '正式',
  'Unknown author': '未知作者',
  'Install to': '安装到',
  'No compatible versions': '没有兼容的版本',
  'Review prerequisites': '查看前置',
  '{count} prereq': '{count} 个前置',
  '{count} prereqs': '{count} 个前置',
  'Step 2 of 2 · Prerequisites for {name}': '第 2 步 / 共 2 步 · {name} 的前置',
  'Choose a version for each prerequisite. Install the missing ones directly below, then install the mod.':
      '为每个前置选择版本，并在下方直接安装缺失的前置，然后安装 Mod。',
  'Install anyway': '仍然安装',

  // Dependency editor.
  'No prerequisites': '没有前置',
  'Show all versions': '显示所有版本',
  'Includes versions for other game versions and loaders.':
      '包含适用于其他游戏版本与加载器的版本。',
  'Some prerequisites could not be matched to Modrinth or CurseForge and must be installed manually.':
      '部分前置无法在 Modrinth 或 CurseForge 中匹配，需要手动安装。',
  'recommended': '推荐',
  'installed': '已安装',
  'Choose a compatible version': '选择兼容版本',
  'Recommended {version}': '推荐 {version}',
  'Version unavailable': '版本不可用',
  'Not available on Modrinth or CurseForge': '在 Modrinth 或 CurseForge 上不可用',
  'Unavailable': '不可用',
  'Installed {version}': '已安装 {version}',
  'Installed': '已安装',
  'Missing': '缺失',
  'Could not install {name}': '无法安装 {name}',
  'Could not load all versions: {error}': '无法加载所有版本：{error}',
  'These prerequisites are required. Choose a version for each one and install the missing ones directly here.':
      '这些前置是必需的。请为每个前置选择版本，并在此处直接安装缺失的前置。',

  // Shared launch widgets.
  'Stop game': '停止游戏',
  'Add account to play': '添加账户以开始游戏',
  'Add a Minecraft account before launching': '启动前请先添加 Minecraft 账户',
  'No account': '无账户',
  'Launch game': '启动游戏',
  'View tasks': '查看任务',
  'You can keep browsing while this runs. Progress stays visible here and in Tasks.':
      '你可以继续浏览，进度会在此处与“任务”页面中保持可见。',
  'Stop the game before deleting it': '请先停止游戏再删除',
  'Add a Minecraft account before launching the game': '启动游戏前请先添加 Minecraft 账户',
  '{label} Wait for the current operation to finish.': '{label} 请等待当前操作完成。',

  // Controller operation labels.
  'Stopping…': '正在停止…',
  'Launching…': '正在启动…',
  'Launching {percent}%': '正在启动 {percent}%',
  'Verifying': '正在校验',
  'Installing': '正在安装',
  'Installing…': '正在安装…',
  'Installing {percent}%': '正在安装 {percent}%',
  'Duplicating…': '正在复制…',

  // Instance detail.
  'Failed to load': '加载失败',
  'Change icon': '更换图标',
  'Instance icon': '实例图标',
  'Instance icon updated': '实例图标已更新',
  'Installing the new game version and loader': '正在安装新的游戏版本与加载器',
  'Content pack': '内容包',
  'World archive': '世界压缩包',
  'Modrinth modpack': 'Modrinth 整合包',
  'Change game version': '更改游戏版本',
  'Mods': 'Mod',
  'Worlds': '世界',
  'Screenshots': '截图',
  'Logs': '日志',
  'Server': '服务器',
  'Instance Settings': '实例设置',
  'Saving…': '保存中…',
  'Saved': '已保存',
  'Changes are saved automatically': '更改会自动保存',
  'Join server automatically': '自动加入服务器',
  'Optional, e.g. mc.example.com': '可选，例如 mc.example.com',
  'Java runtime': 'Java 运行时',
  'Automatic': '自动选择',
  'Window size': '窗口大小',
  'Width': '宽度',
  'Height': '高度',
  'Fullscreen': '全屏',
  'JVM arguments': 'JVM 参数',
  'Game arguments': '游戏参数',
  'Additional game arguments': '附加游戏参数',
  'Notes': '备注',
  'Game directory: {path}': '游戏目录：{path}',
  '{count} mods': '{count} 个 Mod',
  'Importing…': '正在导入…',
  'Import mods': '导入 Mod',
  'Checking…': '正在检查…',
  'Check updates': '检查更新',
  'No mods installed': '尚未安装 Mod',
  'Import .jar files or install from Downloads.':
      '导入 .jar 文件，或前往“下载”页面从 Modrinth 安装。',
  'Unknown version': '未知版本',
  'Imported {count} mods': '已导入 {count} 个 Mod',
  'Could not check prerequisites: {error}': '无法检查前置：{error}',
  'Imported mods need prerequisites': '导入的 Mod 需要前置',
  'These prerequisites are required by the mods you just imported. Choose a version for each one and install the missing ones directly here.':
      '这些前置是你刚刚导入的 Mod 所必需的。请为每个前置选择版本，并在此处直接安装缺失的前置。',
  'All mods are up to date': '所有 Mod 已是最新版本',
  '{count} Shaders': '{count} 个光影',
  '{count} Resource Packs': '{count} 个资源包',
  'Import shaders': '导入光影',
  'Import resource packs': '导入资源包',
  'No Shaders': '暂无光影',
  'No Resource Packs': '暂无资源包',
  'Import zip files to use them.': '导入 .zip 文件即可使用。',
  'Imported {count} files': '已导入 {count} 个文件',
  '{count} worlds': '{count} 个世界',
  'Import world': '导入世界',
  'Open saves folder': '打开存档目录',
  'No worlds yet': '还没有世界',
  'Worlds created in game appear here.': '启动游戏创建新世界后，会在这里显示。',
  'Backed up to {path}': '已备份到 {path}',
  'Delete world': '删除世界',
  'World files will be permanently deleted.': '世界文件将被永久删除。',
  'Imported {count} worlds': '已导入 {count} 个世界',
  '{count} screenshots': '{count} 张截图',
  'Open screenshots folder': '打开截图目录',
  'No screenshots yet': '还没有截图',
  'Screenshots taken with F2 appear here.': '在游戏内按 F2 截图后，会在这里显示。',
  '{count} log lines': '{count} 行日志',
  'Uploading…': '上传中…',
  'Upload log': '上传日志',
  'Log uploaded: {url}': '日志已上传：{url}',
  'No logs': '暂无日志',
  'Server status': '服务器状态',
  'Test connection': '测试连接',
  'Online': '在线',
  '{players}/{maxPlayers} players': '{players}/{maxPlayers} 名玩家',
  '{latency} ms': '{latency} ms',
  '{count} mods can be updated': '{count} 个 Mod 可更新',
  'Prerequisites': '前置',
  '{current} → {latest}': '{current} → {latest}',
  '{count} prerequisite': '{count} 个前置',
  '{count} prerequisites': '{count} 个前置',
  'Step 2 of 2 · Prerequisites for {name} {version}':
      '第 2 步 / 共 2 步 · {name} {version} 的前置',
  'This update adds or changes prerequisites. Choose a version for each one and install the missing ones below.':
      '此更新添加或更改了前置。请为每个前置选择版本，并在下方安装缺失的前置。',
  'Update anyway': '仍然更新',
  'No builds found for this loader and game version.': '该加载器与游戏版本没有可用构建。',
  'Apply and install': '应用并安装',

  // Terracotta multiplayer.
  'Multiplayer components are ready': '联机组件已就绪',
  'Downloads use mainland-China-friendly mirrors and are verified by SHA-256 before running.':
      '下载优先使用中国大陆可访问的镜像，并在运行前校验 SHA-256。',
  'EasyTier core': 'EasyTier 核心',
  'EasyTier core updated': 'EasyTier 核心已更新',
  'Exit multiplayer': '退出联机',
  'Qelvo is starting the native multiplayer engine.': 'Qelvo 正在启动原生联机引擎。',
  'Hang on while the room code is created.': '正在创建房间码，请稍候。',
  'Creating room…': '正在创建房间…',
  'Install multiplayer components': '安装联机组件',
  'Qelvo implements the Terracotta/Scaffolding protocol directly and downloads the official EasyTier engine as the network layer. No separate Terracotta client is needed.':
      'Qelvo 直接实现陶瓦联机使用的 Scaffolding 协议，并下载官方 EasyTier 作为网络层，无需单独的陶瓦客户端。',
  'Downloading EasyTier…': '正在下载 EasyTier…',
  'Downloading EasyTier… {percent}%': '正在下载 EasyTier… {percent}%',
  'Multiplayer components are not ready': '联机组件未就绪',
  'EasyTier starts automatically when you create or join a room.':
      '创建或加入房间时会自动启动 EasyTier。',
  'Check components': '检查组件',
  'Launch Minecraft first, open a world and choose “Open to LAN”. Qelvo will find it automatically.':
      '请先启动 Minecraft，打开一个世界并选择“对局域网开放”，Qelvo 会自动发现它。',
  'The multiplayer engine reported an unknown error.': '联机引擎报告了未知错误。',
  'Scaffolding protocol · EasyTier {version} · PCL-CE (Apache-2.0)':
      'Scaffolding 协议 · EasyTier {version} · 参考 PCL-CE (Apache-2.0)',
  'Could not install Terracotta.': '无法安装联机组件。',
  'Could not install Terracotta: {error}': '无法安装联机组件：{error}',
  'Terracotta multiplayer': '陶瓦联机',
  'Play together with a room code.': '使用房间码与好友联机。',
  'EasyTier network components are required.': '需要下载 EasyTier 网络组件。',
  'Open a world to LAN first.': '请先在游戏中将世界开放到局域网。',
  'Switch account': '切换账户',
  'End room': '关闭房间',
  'NAT difficulty: {difficulty}': 'NAT 难度：{difficulty}',
  'Friends can join from the multiplayer list using “Terracotta LAN”.':
      '好友可在多人游戏列表中通过“陶瓦联机大厅”加入。',
  'Add a Minecraft account before playing with friends': '请先添加 Minecraft 账户再联机',
  'Play with friends without port forwarding. Share a room code and join like a LAN world.':
      '无需端口映射即可与好友联机。分享房间码，像局域网世界一样加入。',
  'Connected': '已连接',
  'Starting…': '正在启动…',
  'Error': '错误',
  'Ready': '就绪',
  'Not running': '未运行',
  'Install Terracotta': '安装陶瓦联机',
  'Qelvo can download Terracotta automatically. It creates a virtual LAN so friends can join without port forwarding.':
      'Qelvo 可以自动下载陶瓦联机。它会创建虚拟局域网，好友无需端口映射即可加入。',
  'Downloading Terracotta…': '正在下载陶瓦联机…',
  'Downloading Terracotta… {percent}%': '正在下载陶瓦联机… {percent}%',
  'Download and install': '下载并安装',
  'Choose executable': '选择可执行文件',
  'Terracotta executable': '陶瓦联机可执行文件',
  'Terracotta executable updated': '陶瓦联机可执行文件已更新',
  'Terracotta is ready': '陶瓦联机已就绪',
  'Terracotta is not running': '陶瓦联机未运行',
  'Start the local service to create or join a room.': '启动本地服务后即可创建或加入房间。',
  'Start Terracotta': '启动陶瓦联机',
  'Starting Terracotta…': '正在启动陶瓦联机…',
  'Qelvo is preparing the local Terracotta service.': 'Qelvo 正在准备本地陶瓦联机服务。',
  'Player name': '玩家名称',
  'Shown to other players in the room.': '显示在房间内的其他玩家面前。',
  'Player': '玩家',
  'Create room': '创建房间',
  'Launch Minecraft first, open a world and choose “Open to LAN”. Terracotta will find it automatically.':
      '请先启动 Minecraft，打开一个世界并选择“对局域网开放”，陶瓦联机会自动发现它。',
  'Join room': '加入房间',
  'Enter the room code shared by the host.': '输入房主分享的房间码。',
  'Scanning for a LAN world…': '正在扫描局域网世界…',
  'Open a world in Minecraft and choose “Open to LAN”. The room will be created as soon as the world is found.':
      '在 Minecraft 中打开一个世界并选择“对局域网开放”，发现世界后会自动创建房间。',
  'Room ready': '房间已就绪',
  'Return to home': '返回主页',
  'Share this room code with your friends.': '把房间码分享给好友。',
  'Friends join from the Minecraft multiplayer list by double-clicking “Terracotta LAN”.':
      '好友可以在 Minecraft 的多人游戏列表中双击“陶瓦联机大厅”加入。',
  'Joining room…': '正在加入房间…',
  'Connecting to the host. This can take a few seconds.': '正在连接房主，可能需要几秒钟。',
  'Connecting to the host · NAT difficulty: {difficulty}':
      '正在连接房主 · NAT 难度：{difficulty}',
  'Leave room': '离开房间',
  'Open the Minecraft multiplayer list and double-click “Terracotta LAN” to join. If it does not appear, use the direct address below.':
      '打开 Minecraft 的多人游戏列表并双击“陶瓦联机大厅”加入。若未出现，请使用下方的直连地址。',
  'Direct address': '直连地址',
  'Connection problem': '连接问题',
  'Could not connect to the host. The room may be closed.': '无法连接房主，房间可能已关闭。',
  'The connection to the host was lost.': '与房主的连接已中断。',
  'EasyTier crashed on the guest side.': '加入方的 EasyTier 崩溃了。',
  'EasyTier crashed on the host side.': '房主的 EasyTier 崩溃了。',
  'The host Minecraft server is offline. The room was closed.':
      '房主的 Minecraft 服务器已离线，房间已关闭。',
  'Scaffolding protocol error. Please report this to the developers.':
      '脚手架协议错误，请向开发者反馈。',
  'Terracotta reported an unknown error.': '陶瓦联机报告了未知错误。',
  'Room members': '房间成员',
  'Unknown player': '未知玩家',
  'Host': '房主',
  'You': '你',
  'Guest': '玩家',
  'Advanced': '高级',
  'Public relay nodes': '公共节点',
  'Optional. One EasyTier public node per line; built-in nodes are always used.':
      '可选，每行一个 EasyTier 公共节点；内置节点始终会使用。',
  'Executable': '可执行文件',
  'Not configured': '未配置',
  'Terracotta © BurningTNT | LAN multiplayer': '陶瓦联机 © BurningTNT | 局域网联机',
  'Terracotta {version} © BurningTNT | LAN multiplayer':
      '陶瓦联机 {version} © BurningTNT | 局域网联机',
  'Exit Terracotta': '退出陶瓦联机',
  'The room will be closed and everyone connected through it will be disconnected.':
      '房间将被关闭，所有通过该房间连接的玩家都会断开。',
  'Exit': '退出',
  'Enter a room code.': '请输入房间码。',
  'Copied': '已复制',
  'The room code is invalid or Terracotta is not ready.': '房间码无效，或陶瓦联机尚未就绪。',
  'Could not create the room: {error}': '无法创建房间：{error}',
  'Could not join the room: {error}': '无法加入房间：{error}',
  'Could not start Terracotta: {error}': '无法启动陶瓦联机：{error}',
  'Could not create the room.': '无法创建房间。',
  'Could not join the room.': '无法加入房间。',
  'Could not start Terracotta.': '无法启动陶瓦联机。',
  'Terracotta did not start in time.': '陶瓦联机未能及时启动。',
  'Terracotta is not installed.': '尚未安装陶瓦联机。',
  'Terracotta did not start in time.{details}': '陶瓦联机未能及时启动。{details}',
  'The data directory is not ready yet.': '数据目录尚未就绪。',
  'Terracotta stopped responding.': '陶瓦联机已停止响应。',
  'Not installed': '未安装',
  'Downloading…': '正在下载…',
  'Scanning…': '扫描中…',
  'Connecting…': '连接中…',
  'Create a room, or join one with a code.': '创建房间，或使用房间码加入。',
  'A Minecraft account is required to host or join.':
      '需要 Minecraft 账户才能创建或加入房间。',
  'Scan for a LAN world and generate a room code.': '扫描局域网世界并生成房间码。',
  'Room code': '房间码',
  'Copy': '复制',
  'Copy room code': '复制房间码',
  'Close room': '关闭房间',
  'Copy direct address': '复制直连地址',
  'Share this address if “Terracotta LAN” does not appear.':
      '若“陶瓦联机大厅”没有出现，请分享此地址。',
  'Return to the room chooser.': '返回房间选择。',
  'Stop scanning and return to the room chooser.': '停止扫描并返回房间选择。',
  'Stop creating the room and return to the room chooser.': '停止创建房间并返回房间选择。',
  'Stop connecting and return to the room chooser.': '停止连接并返回房间选择。',
  'Disconnect from the room and return to the room chooser.': '断开房间并返回房间选择。',
  'Minecraft is not running': 'Minecraft 未运行',
  'Minecraft is running: {name}': 'Minecraft 正在运行：{name}',
  'Start Minecraft first, open a world and choose “Open to LAN”, then create the room. You can also keep scanning and open the world later.':
      '请先启动 Minecraft，打开世界并选择“对局域网开放”，然后创建房间。也可以先开始扫描，稍后再开放世界。',
  'Continue anyway': '仍然继续',
  'Estimated from both sides’ NAT type. A higher difficulty may take longer to connect.':
      '根据双方的 NAT 类型估算。难度越高，连接可能需要越久。',
  'Easiest': '最简单',
  'Simple': '简单',
  'Medium': '中等',
  'Tough': '困难',
  'The connection failed. You can return and try again.': '连接失败，你可以返回后重试。',
  'Use a local EasyTier core if the download fails.':
      '如果下载失败，可使用本地的 EasyTier 核心。',

  // Settings.
  'Auto-save': '自动保存',
  'Appearance': '外观',
  'Theme mode': '主题模式',
  'System': '跟随系统',
  'Light': '浅色',
  'Dark': '深色',
  'Accent color': '强调色',
  'Language': '语言',
  'Simplified Chinese': '简体中文',
  'English': 'English',
  'Purple': '紫色',
  'Blue': '蓝色',
  'Green': '绿色',
  'Orange': '橙色',
  'Red': '红色',
  'Teal': '青色',
  'Magenta': '洋红色',
  'Location of versions, assets, instances and Java': '版本、资源、实例与 Java 的存放位置',
  'Default max memory': '默认最大内存',
  'Used for new instances and can be overridden': '新建实例时使用，可单独修改',
  'Global JVM arguments': '全局 JVM 参数',
  'Appended to every instance, e.g. -XX:+UseG1GC': '追加到所有实例，例如 -XX:+UseG1GC',
  'Minimize after launch': '启动后最小化',
  'Minimize Qelvo once the game process starts': '游戏进程开始后最小化 Qelvo',
  'Default Java': '默认 Java',
  'Empty selects a matching runtime automatically': '留空时自动选择匹配的运行时',
  'Manage runtimes': '管理运行时',
  'Add manually': '手动添加',
  'Installing Java {major}…': '正在安装 Java {major}…',
  'Install Java {major}': '安装 Java {major}',
  'Java {major} is ready': 'Java {major} 已就绪',
  'Java executable': 'Java 可执行文件',
  'Download source': '下载源',
  'Auto measures the fastest source and can combine both':
      '自动测速并选择最快的源，条件允许时同时使用两个源下载',
  'Automatic (fastest)': '自动选择',
  'Force Mojang': '强制 Mojang',
  'Force BMCLAPI': '强制 BMCLAPI',
  'Download concurrency': '下载并发数',
  'Optional; not required for Modrinth': '可选；Modrinth 不需要配置',
  'Version visibility': '版本显示',
  'Show snapshots': '显示快照版本',
  'Show old versions': '显示远古版本',
  'Java {major} · {path}': 'Java {major} · {path}',
};

class _QelvoLocalizationsDelegate
    extends LocalizationsDelegate<QelvoLocalizations> {
  const _QelvoLocalizationsDelegate();

  @override
  bool isSupported(Locale locale) =>
      locale.languageCode == 'en' || locale.languageCode == 'zh';

  @override
  Future<QelvoLocalizations> load(Locale locale) =>
      SynchronousFuture<QelvoLocalizations>(QelvoLocalizations(locale));

  @override
  bool shouldReload(_QelvoLocalizationsDelegate old) => false;
}

const qelvoLocalizationsDelegate = _QelvoLocalizationsDelegate();
