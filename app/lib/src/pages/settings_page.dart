import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/widgets.dart';

class SettingsPage extends StatefulWidget {
  const SettingsPage({super.key, required this.controller});

  final AppController controller;

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends State<SettingsPage> {
  late final TextEditingController _gameRoot;
  late final TextEditingController _curseforgeKey;
  late final TextEditingController _memory;
  late final TextEditingController _jvmArgs;
  String _themeMode = 'system';
  int? _seedColor;
  int _concurrency = 16;
  bool _showSnapshots = true;
  bool _showOldVersions = false;
  String _downloadMirror = 'auto';
  bool _closeOnLaunch = false;
  int _maxConcurrentTasks = 4;
  String? _javaPath;
  List<JavaVm> _javas = const [];
  bool _loadingJava = false;
  bool _saving = false;

  static const _seeds = <int>[
    0xFF6750A4,
    0xFF006A6A,
    0xFF8B5000,
    0xFFB3261E,
    0xFF2E6A3A,
    0xFF4A5C92,
    0xFF7A4E7E,
    0xFF5D5F5F,
  ];

  @override
  void initState() {
    super.initState();
    final settings = widget.controller.settings;
    _gameRoot = TextEditingController(text: settings.gameRoot);
    _curseforgeKey = TextEditingController(
      text: settings.curseforgeApiKey ?? '',
    );
    _memory = TextEditingController(text: settings.defaultMemoryMb.toString());
    _jvmArgs = TextEditingController(
      text: settings.defaultJvmArgs.join(' '),
    );
    _themeMode = settings.themeMode;
    _seedColor = settings.seedColor;
    _concurrency = settings.downloadConcurrency;
    _showSnapshots = settings.showSnapshots;
    _showOldVersions = settings.showOldVersions;
    _downloadMirror = settings.downloadMirror;
    _closeOnLaunch = settings.closeOnLaunch;
    _maxConcurrentTasks = settings.maxConcurrentTasks;
    _javaPath = settings.defaultJava;
    _loadJava();
  }

  @override
  void dispose() {
    _gameRoot.dispose();
    _curseforgeKey.dispose();
    _memory.dispose();
    _jvmArgs.dispose();
    super.dispose();
  }

  Future<void> _loadJava() async {
    setState(() => _loadingJava = true);
    try {
      final javas = await widget.controller.detectJava();
      if (!mounted) return;
      setState(() {
        _javas = javas;
        _loadingJava = false;
      });
    } catch (_) {
      if (mounted) setState(() => _loadingJava = false);
    }
  }

  Future<void> _pickRoot() async {
    final path = await getDirectoryPath();
    if (path != null && mounted) {
      setState(() => _gameRoot.text = path);
    }
  }

  Future<void> _pickJava() async {
    const group = XTypeGroup(label: 'Java 可执行文件');
    final file = await openFile(acceptedTypeGroups: const [group]);
    if (file == null || !mounted) return;
    try {
      final java = await widget.controller.inspectJava(file.path);
      setState(() {
        _javas = [..._javas, java];
        _javaPath = java.path;
      });
    } catch (exception) {
      if (mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  List<String> _splitArgs(String input) {
    return input
        .split(RegExp(r'\s+'))
        .map((value) => value.trim())
        .where((value) => value.isNotEmpty)
        .toList(growable: false);
  }

  Future<void> _save() async {    if (_saving) return;
    setState(() => _saving = true);
    try {
      final memory = int.tryParse(_memory.text) ?? 4096;
      await widget.controller.saveSettings(
        gameRoot: _gameRoot.text.trim(),
        themeMode: _themeMode,
        seedColor: _seedColor,
        downloadConcurrency: _concurrency.clamp(1, 30),
        defaultMemoryMb: memory.clamp(512, 65536),
        defaultJava: _javaPath,
        defaultJvmArgs: _splitArgs(_jvmArgs.text),
        showSnapshots: _showSnapshots,
        showOldVersions: _showOldVersions,
        downloadMirror: _downloadMirror,
        closeOnLaunch: _closeOnLaunch,
        maxConcurrentTasks: _maxConcurrentTasks,
        curseforgeApiKey:
            _curseforgeKey.text.trim().isEmpty ? null : _curseforgeKey.text.trim(),
      );
      if (mounted) showToast(context, '设置已保存');
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return CustomScrollView(
      slivers: [
        SliverPadding(
          padding: kPagePadding,
          sliver: SliverToBoxAdapter(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 980),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    PageHeader(
                      title: '设置',
                      subtitle: '外观、游戏目录、Java 与下载源',
                      trailing: [
                        FilledButton.icon(
                          onPressed: _saving ? null : _save,
                          icon: _saving
                              ? const SizedBox(
                                  width: 16,
                                  height: 16,
                                  child: CircularProgressIndicator(
                                    strokeWidth: 2,
                                  ),
                                )
                              : const Icon(Symbols.save),
                          label: const Text('保存设置'),
                        ),
                      ],
                    ),
                    _Section(
                      title: '外观',
                      icon: Symbols.palette,
                      children: [
                        const _FieldLabel('主题模式'),
                        const SizedBox(height: 8),
                        Wrap(
                          spacing: 8,
                          children: [
                            for (final entry in const [
                              ('system', '跟随系统', Symbols.brightness_auto),
                              ('light', '浅色', Symbols.light_mode),
                              ('dark', '深色', Symbols.dark_mode),
                            ])
                              ChoiceChip(
                                selected: _themeMode == entry.$1,
                                avatar: Icon(entry.$3, size: 18),
                                label: Text(entry.$2),
                                onSelected: (_) =>
                                    setState(() => _themeMode = entry.$1),
                              ),
                          ],
                        ),
                        const SizedBox(height: 20),
                        const _FieldLabel('主题色'),
                        const SizedBox(height: 10),
                        Wrap(
                          spacing: 10,
                          runSpacing: 10,
                          children: [
                            for (final seed in _seeds)
                              _ColorBubble(
                                color: Color(seed),
                                selected: _seedColor == seed,
                                onTap: () => setState(() => _seedColor = seed),
                              ),
                          ],
                        ),
                      ],
                    ),
                    _Section(
                      title: '游戏与性能',
                      icon: Symbols.tune,
                      children: [
                        TextField(
                          controller: _gameRoot,
                          decoration: InputDecoration(
                            labelText: '游戏根目录',
                            helperText: '版本、资源、实例与 Java 运行时会存放在此目录',
                            border: const OutlineInputBorder(),
                            suffixIcon: IconButton(
                              tooltip: '选择目录',
                              onPressed: _pickRoot,
                              icon: const Icon(Symbols.folder_open),
                            ),
                          ),
                        ),
                        const SizedBox(height: 18),
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Expanded(
                              child: TextField(
                                controller: _memory,
                                keyboardType: TextInputType.number,
                                decoration: const InputDecoration(
                                  labelText: '默认最大内存（MB）',
                                  helperText: '新建实例时使用，可单独覆盖',
                                  border: OutlineInputBorder(),
                                ),
                              ),
                            ),
                            const SizedBox(width: 16),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  const _FieldLabel('下载并发数'),
                                  Slider(
                                    value: _concurrency.toDouble(),
                                    min: 1,
                                    max: 30,
                                    divisions: 29,
                                    label: '$_concurrency',
                                    onChanged: (value) => setState(
                                      () => _concurrency = value.round(),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 18),
                        TextField(
                          controller: _jvmArgs,
                          minLines: 1,
                          maxLines: 3,
                          decoration: const InputDecoration(
                            labelText: '全局 JVM 参数',
                            helperText:
                                '追加到所有实例的 JVM 参数，例如 -XX:+UseG1GC；留空使用默认值',
                            border: OutlineInputBorder(),
                            prefixIcon: Icon(Symbols.terminal),
                          ),
                        ),
                        const SizedBox(height: 6),
                        DropdownButtonFormField<String>(
                          initialValue: _downloadMirror,
                          isExpanded: true,
                          decoration: const InputDecoration(
                            labelText: '下载源',
                            helperText:
                                '中国大陆用户建议选择 BMCLAPI 镜像；自动模式会根据系统语言判断',
                            border: OutlineInputBorder(),
                            prefixIcon: Icon(Symbols.cloud_download),
                          ),
                          items: const [
                            DropdownMenuItem(
                              value: 'auto',
                              child: Text('自动'),
                            ),
                            DropdownMenuItem(
                              value: 'official',
                              child: Text('Mojang 官方源'),
                            ),
                            DropdownMenuItem(
                              value: 'bmclapi',
                              child: Text('BMCLAPI 镜像（中国大陆推荐）'),
                            ),
                          ],
                          onChanged: (value) => setState(
                            () => _downloadMirror = value ?? 'auto',
                          ),
                        ),
                        SwitchListTile(
                          contentPadding: EdgeInsets.zero,
                          title: const Text('显示快照版本'),
                          subtitle: const Text('创建实例时列出 Minecraft 快照'),
                          value: _showSnapshots,
                          onChanged: (value) =>
                              setState(() => _showSnapshots = value),
                        ),
                        SwitchListTile(
                          contentPadding: EdgeInsets.zero,
                          title: const Text('显示远古版本'),
                          subtitle: const Text('同时显示 Alpha、Beta 等历史版本'),
                          value: _showOldVersions,
                          onChanged: (value) =>
                              setState(() => _showOldVersions = value),
                        ),
                        SwitchListTile(
                          contentPadding: EdgeInsets.zero,
                          title: const Text('启动游戏后最小化启动器'),
                          subtitle: const Text('游戏进程开始运行后自动收起 Qelvo 窗口'),
                          value: _closeOnLaunch,
                          onChanged: (value) =>
                              setState(() => _closeOnLaunch = value),
                        ),
                      ],
                    ),
                    _Section(
                      title: 'Java 运行时',
                      icon: Symbols.coffee,
                      trailing: IconButton(
                        tooltip: '重新检测',
                        onPressed: _loadingJava ? null : _loadJava,
                        icon: _loadingJava
                            ? const SizedBox(
                                width: 18,
                                height: 18,
                                child: CircularProgressIndicator(
                                  strokeWidth: 2,
                                ),
                              )
                            : const Icon(Symbols.refresh),
                      ),
                      children: [
                        DropdownButtonFormField<String?>(
                          initialValue: _javaPath,
                          isExpanded: true,
                          decoration: const InputDecoration(
                            labelText: '默认 Java',
                            helperText: '留空则自动选择匹配的运行时',
                            border: OutlineInputBorder(),
                          ),
                          items: [
                            const DropdownMenuItem<String?>(
                              value: null,
                              child: Text('自动选择'),
                            ),
                            for (final java in _javas)
                              DropdownMenuItem<String?>(
                                value: java.path,
                                child: Text(
                                  'Java ${java.major} · ${java.vendor} · ${java.path}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                          ],
                          onChanged: (value) =>
                              setState(() => _javaPath = value),
                        ),
                        const SizedBox(height: 14),
                        Row(
                          children: [
                            OutlinedButton.icon(
                              onPressed: _pickJava,
                              icon: const Icon(Symbols.add),
                              label: const Text('手动添加 Java'),
                            ),
                            const Spacer(),
                            for (final major in [8, 17, 21])
                              Padding(
                                padding: const EdgeInsets.only(left: 8),
                                child: OutlinedButton(
                                  onPressed: () async {
                                    await widget.controller.installJava(major);
                                    await _loadJava();
                                  },
                                  child: Text('安装 Java $major'),
                                ),
                              ),
                          ],
                        ),
                        if (_javas.isEmpty && !_loadingJava) ...[
                          const SizedBox(height: 12),
                          Text(
                            '未检测到 Java。可以由 Qelvo 自动下载，或在系统中安装后重新检测。',
                            style: TextStyle(color: colors.onSurfaceVariant),
                          ),
                        ],
                      ],
                    ),
                    _Section(
                      title: '内容源',
                      icon: Symbols.cloud_download,
                      children: [
                        TextField(
                          controller: _curseforgeKey,
                          obscureText: true,
                          decoration: const InputDecoration(
                            labelText: 'CurseForge API Key',
                            helperText:
                                '可选。用于 CurseForge 搜索与整合包文件下载；Modrinth 无需配置。',
                            border: OutlineInputBorder(),
                            prefixIcon: Icon(Symbols.key),
                          ),
                        ),
                      ],
                    ),
                    _Section(
                      title: '关于',
                      icon: Symbols.info,
                      children: [
                        _aboutRow('Qelvo', widget.controller.version),
                        _aboutRow(
                          '系统',
                          '${widget.controller.os} · ${widget.controller.arch}',
                        ),
                        _aboutRow('数据目录', widget.controller.dataDir),
                        _aboutRow('游戏目录', widget.controller.gameRoot),
                        const SizedBox(height: 8),
                        Wrap(
                          spacing: 8,
                          runSpacing: 8,
                          children: [
                            OutlinedButton.icon(
                              onPressed: () =>
                                  widget.controller.openPath(widget.controller.dataDir),
                              icon: const Icon(Symbols.folder_open),
                              label: const Text('打开数据目录'),
                            ),
                            OutlinedButton.icon(
                              onPressed: () =>
                                  widget.controller.openPath(widget.controller.gameRoot),
                              icon: const Icon(Symbols.sports_esports),
                              label: const Text('打开游戏目录'),
                            ),
                          ],
                        ),
                        const SizedBox(height: 8),
                        Text(
                          'Qelvo 使用 Flutter + Rust 构建。Minecraft 相关下载来自 Mojang、Fabric、Forge、NeoForge、Quilt 与 Azul 官方服务。',
                          style: TextStyle(
                            color: colors.onSurfaceVariant,
                            height: 1.5,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 40),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _aboutRow(String label, String value) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 100,
            child: Text(label, style: TextStyle(color: Colors.grey.shade600)),
          ),
          Expanded(child: SelectableText(value)),
        ],
      ),
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({
    required this.title,
    required this.icon,
    required this.children,
    this.trailing,
  });

  final String title;
  final IconData icon;
  final List<Widget> children;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.only(bottom: 20),
      child: Material(
        color: colors.surfaceContainerLow,
        borderRadius: BorderRadius.circular(22),
        clipBehavior: Clip.antiAlias,
        child: Padding(
          padding: const EdgeInsets.all(22),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Container(
                    width: 38,
                    height: 38,
                    decoration: BoxDecoration(
                      color: colors.primaryContainer,
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: Icon(
                      icon,
                      size: 20,
                      color: colors.onPrimaryContainer,
                    ),
                  ),
                  const SizedBox(width: 12),
                  Text(
                    title,
                    style: Theme.of(context).textTheme.titleLarge?.copyWith(
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                  const Spacer(),
                  if (trailing != null) trailing!,
                ],
              ),
              const SizedBox(height: 18),
              ...children,
            ],
          ),
        ),
      ),
    );
  }
}

class _FieldLabel extends StatelessWidget {
  const _FieldLabel(this.label);

  final String label;

  @override
  Widget build(BuildContext context) {
    return Text(
      label,
      style: Theme.of(context).textTheme.labelLarge?.copyWith(
        fontWeight: FontWeight.w600,
      ),
    );
  }
}

class _ColorBubble extends StatelessWidget {
  const _ColorBubble({
    required this.color,
    required this.selected,
    required this.onTap,
  });

  final Color color;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      borderRadius: BorderRadius.circular(999),
      onTap: onTap,
      child: Container(
        width: 40,
        height: 40,
        decoration: BoxDecoration(
          color: color,
          shape: BoxShape.circle,
          border: selected
              ? Border.all(
                  color: Theme.of(context).colorScheme.onSurface,
                  width: 3,
                )
              : null,
        ),
        child: selected
            ? const Icon(Icons.check, color: Colors.white, size: 20)
            : null,
      ),
    );
  }
}
