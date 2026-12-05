import 'dart:async';

import 'package:file_selector/file_selector.dart';
import 'package:m3e_core/m3e_core.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:material_ui/material_ui.dart';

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
  final _gameRootFocus = FocusNode();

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

  Timer? _debounce;
  bool _saving = false;
  bool _saved = false;
  bool _pendingSave = false;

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
    _jvmArgs = TextEditingController(text: settings.defaultJvmArgs.join(' '));
    _themeMode = settings.themeMode;
    _seedColor = settings.seedColor;
    _concurrency = settings.downloadConcurrency;
    _showSnapshots = settings.showSnapshots;
    _showOldVersions = settings.showOldVersions;
    _downloadMirror = settings.downloadMirror;
    _closeOnLaunch = settings.closeOnLaunch;
    _maxConcurrentTasks = settings.maxConcurrentTasks;
    _javaPath = settings.defaultJava;
    _gameRootFocus.addListener(() {
      if (!_gameRootFocus.hasFocus) _persist();
    });
    _loadJava();
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _gameRoot.dispose();
    _curseforgeKey.dispose();
    _memory.dispose();
    _jvmArgs.dispose();
    _gameRootFocus.dispose();
    super.dispose();
  }

  void _scheduleSave() {
    _saved = false;
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 500), _persist);
  }

  Future<void> _persist() async {
    _debounce?.cancel();
    if (_saving) {
      _pendingSave = true;
      return;
    }
    setState(() {
      _saving = true;
      _saved = false;
    });
    try {
      final current = widget.controller.settings;
      final memory =
          int.tryParse(_memory.text.trim()) ?? current.defaultMemoryMb;
      final root = _gameRoot.text.trim();
      await widget.controller.saveSettings(
        gameRoot: root.isEmpty ? current.gameRoot : root,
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
        curseforgeApiKey: _curseforgeKey.text.trim().isEmpty
            ? null
            : _curseforgeKey.text.trim(),
      );
      if (mounted) {
        setState(() {
          _saving = false;
          _saved = true;
        });
      }
    } catch (exception) {
      if (mounted) {
        setState(() => _saving = false);
        showToast(context, exception.toString(), error: true);
      }
    } finally {
      if (_pendingSave) {
        _pendingSave = false;
        unawaited(_persist());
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
      await _persist();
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
      await _persist();
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  _SettingsCategory _category = _SettingsCategory.global;

  String _categoryTitle() {
    return switch (_category) {
      _SettingsCategory.global => '全局游戏设置',
      _SettingsCategory.java => 'Java 管理',
      _SettingsCategory.general => '通用',
      _SettingsCategory.appearance => '外观',
      _SettingsCategory.download => '下载',
      _SettingsCategory.about => '关于',
    };
  }

  String _categorySubtitle() {
    return switch (_category) {
      _SettingsCategory.global => '所有游戏实例的默认启动参数与内存',
      _SettingsCategory.java => '检测、选择或安装 Minecraft 使用的 Java',
      _SettingsCategory.general => '启动器行为与版本显示',
      _SettingsCategory.appearance => '主题模式与强调色',
      _SettingsCategory.download => '下载源、并发与内容源凭据',
      _SettingsCategory.about => '版本信息与数据目录',
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SizedBox(
          width: 236,
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(14, 18, 14, 24),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                _NavGroup(
                  label: null,
                  items: [
                    _NavEntry(
                      icon: Symbols.sports_esports,
                      label: '全局游戏设置',
                      selected: _category == _SettingsCategory.global,
                      onTap: () => setState(
                        () => _category = _SettingsCategory.global,
                      ),
                    ),
                    _NavEntry(
                      icon: Symbols.coffee,
                      label: 'Java 管理',
                      selected: _category == _SettingsCategory.java,
                      onTap: () => setState(
                        () => _category = _SettingsCategory.java,
                      ),
                    ),
                  ],
                ),
                _NavGroup(
                  label: '启动器',
                  items: [
                    _NavEntry(
                      icon: Symbols.tune,
                      label: '通用',
                      selected: _category == _SettingsCategory.general,
                      onTap: () => setState(
                        () => _category = _SettingsCategory.general,
                      ),
                    ),
                    _NavEntry(
                      icon: Symbols.palette,
                      label: '外观',
                      selected: _category == _SettingsCategory.appearance,
                      onTap: () => setState(
                        () => _category = _SettingsCategory.appearance,
                      ),
                    ),
                    _NavEntry(
                      icon: Symbols.download,
                      label: '下载',
                      selected: _category == _SettingsCategory.download,
                      onTap: () => setState(
                        () => _category = _SettingsCategory.download,
                      ),
                    ),
                  ],
                ),
                _NavGroup(
                  label: '帮助',
                  items: [
                    _NavEntry(
                      icon: Symbols.info,
                      label: '关于',
                      selected: _category == _SettingsCategory.about,
                      onTap: () => setState(
                        () => _category = _SettingsCategory.about,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
        VerticalDivider(
          width: 1,
          color: colors.outlineVariant.withValues(alpha: 0.35),
        ),
        Expanded(
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(28, 20, 28, 40),
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 780),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                _categoryTitle(),
                                style: Theme.of(context).textTheme.titleLarge
                                    ?.copyWith(fontWeight: FontWeight.w800),
                              ),
                              const SizedBox(height: 2),
                              Text(
                                _categorySubtitle(),
                                style: TextStyle(
                                  color: colors.onSurfaceVariant,
                                  fontSize: 12.5,
                                ),
                              ),
                            ],
                          ),
                        ),
                        AnimatedSwitcher(
                          duration: const Duration(milliseconds: 200),
                          child: Row(
                            key: ValueKey('${_saving}_$_saved'),
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              if (_saving)
                                const SizedBox(
                                  width: 14,
                                  height: 14,
                                  child: M3ECircularWavyProgressIndicator(
                                    strokeWidth: 2,
                                  ),
                                )
                              else
                                Icon(
                                  _saved
                                      ? Symbols.check_circle
                                      : Symbols.cloud_done,
                                  size: 16,
                                  color: _saved
                                      ? colors.tertiary
                                      : colors.onSurfaceVariant,
                                ),
                              const SizedBox(width: 6),
                              Text(
                                _saving
                                    ? '保存中…'
                                    : (_saved ? '已保存' : '自动保存'),
                                style: TextStyle(
                                  color: colors.onSurfaceVariant,
                                  fontSize: 11.5,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 18),
                    AnimatedSwitcher(
                      duration: const Duration(milliseconds: 240),
                      switchInCurve: Curves.easeOutCubic,
                      switchOutCurve: Curves.easeInCubic,
                      transitionBuilder: (child, animation) => FadeTransition(
                        opacity: animation,
                        child: SlideTransition(
                          position: Tween<Offset>(
                            begin: const Offset(0.02, 0),
                            end: Offset.zero,
                          ).animate(animation),
                          child: child,
                        ),
                      ),
                      child: Column(
                        key: ValueKey(_category),
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: _categorySections(context),
                      ),
                    ),
                    const SizedBox(height: 20),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  List<Widget> _categorySections(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    switch (_category) {
      case _SettingsCategory.global:
        return [
          _SettingsSection(
            icon: Symbols.folder,
            title: '游戏目录与内存',
            children: [
              _SettingsRow(
                title: '游戏根目录',
                subtitle: '版本、资源、实例与 Java 运行时会存放在此',
                control: SizedBox(
                  width: 400,
                  child: TextField(
                    controller: _gameRoot,
                    focusNode: _gameRootFocus,
                    onSubmitted: (_) => _persist(),
                    decoration: InputDecoration(
                      isDense: true,
                      hintText: '选择或输入目录',
                      suffixIcon: IconButton(
                        tooltip: '选择目录',
                        onPressed: _pickRoot,
                        icon: const Icon(Symbols.folder_open),
                      ),
                    ),
                  ),
                ),
              ),
              _SettingsRow(
                title: '默认最大内存',
                subtitle: '新建实例时使用，之后可以单独修改',
                control: SizedBox(
                  width: 400,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: [
                      Text(
                        _formatMemory(_memoryValue),
                        style: TextStyle(
                          color: colors.primary,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      M3ESlider(
                        value: _memoryValue.toDouble(),
                        min: 1024,
                        max: 32768,
                        divisions: 62,
                        onChanged: (value) => setState(
                          () => _memory.text =
                              ((value / 512).round() * 512).toString(),
                        ),
                        onChangeEnd: (_) => _persist(),
                      ),
                    ],
                  ),
                ),
              ),
              _SettingsRow(
                title: '全局 JVM 参数',
                subtitle: '追加到所有实例，例如 -XX:+UseG1GC',
                control: SizedBox(
                  width: 400,
                  child: TextField(
                    controller: _jvmArgs,
                    minLines: 1,
                    maxLines: 3,
                    onChanged: (_) => _scheduleSave(),
                    decoration: const InputDecoration(
                      isDense: true,
                      hintText: '-XX:+UseG1GC',
                    ),
                  ),
                ),
              ),
            ],
          ),
          _SettingsSection(
            icon: Symbols.visibility,
            title: '启动行为',
            children: [
              _SettingsRow(
                title: '启动游戏后最小化',
                subtitle: '游戏进程开始运行后自动收起 Qelvo',
                control: Switch.adaptive(
                  value: _closeOnLaunch,
                  onChanged: (value) {
                    setState(() => _closeOnLaunch = value);
                    _persist();
                  },
                ),
              ),
            ],
          ),
        ];
      case _SettingsCategory.java:
        return [
          _SettingsSection(
            icon: Symbols.coffee,
            title: 'Java 运行时',
            trailing: IconButton(
              tooltip: '重新检测',
              onPressed: _loadingJava ? null : _loadJava,
              icon: _loadingJava
                  ? const SizedBox(
                      width: 18,
                      height: 18,
                      child: M3ECircularWavyProgressIndicator(strokeWidth: 2),
                    )
                  : const Icon(Symbols.refresh),
            ),
            children: [
              _SettingsRow(
                title: '默认 Java',
                subtitle: '留空时根据游戏版本自动选择匹配的运行时',
                control: SizedBox(
                  width: 400,
                  child: DropdownButtonFormField<String?>(
                    initialValue: _javaPath,
                    isExpanded: true,
                    decoration: const InputDecoration(isDense: true),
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
                    onChanged: (value) {
                      setState(() => _javaPath = value);
                      _persist();
                    },
                  ),
                ),
              ),
              _SettingsRow(
                title: '管理运行时',
                subtitle: '手动添加，或让 Qelvo 下载 Azul 运行时',
                control: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  alignment: WrapAlignment.end,
                  children: [
                    OutlinedButton.icon(
                      onPressed: _pickJava,
                      icon: const Icon(Symbols.add, size: 18),
                      label: const Text('手动添加'),
                    ),
                    for (final major in [8, 17, 21])
                      M3EButton(
                        onPressed: () async {
                          await widget.controller.installJava(major);
                          await _loadJava();
                        },
                        style: M3EButtonStyle.tonal,
                        size: M3EButtonSize.xs,
                        child: Text('Java $major'),
                      ),
                  ],
                ),
              ),
              if (_javas.isEmpty && !_loadingJava)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    '未检测到 Java。可以由 Qelvo 自动下载，或在系统中安装后重新检测。',
                    style: TextStyle(color: colors.onSurfaceVariant),
                  ),
                ),
            ],
          ),
        ];
      case _SettingsCategory.general:
        return [
          _SettingsSection(
            icon: Symbols.tune,
            title: '版本显示',
            children: [
              _SettingsRow(
                title: '显示快照版本',
                subtitle: '安装游戏时列出 Minecraft 快照',
                control: Switch.adaptive(
                  value: _showSnapshots,
                  onChanged: (value) {
                    setState(() => _showSnapshots = value);
                    _persist();
                  },
                ),
              ),
              _SettingsRow(
                title: '显示远古版本',
                subtitle: '同时显示 Alpha、Beta 等历史版本',
                control: Switch.adaptive(
                  value: _showOldVersions,
                  onChanged: (value) {
                    setState(() => _showOldVersions = value);
                    _persist();
                  },
                ),
              ),
            ],
          ),
          _SettingsSection(
            icon: Symbols.download,
            title: '下载行为',
            children: [
              _SettingsRow(
                title: '下载并发数',
                subtitle: '同时下载的文件数量，网络较差时建议降低',
                control: SizedBox(
                  width: 400,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: [
                      Text(
                        '$_concurrency',
                        style: TextStyle(
                          color: colors.primary,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      M3ESlider(
                        value: _concurrency.toDouble(),
                        min: 1,
                        max: 30,
                        divisions: 29,
                        onChanged: (value) => setState(
                          () => _concurrency = value.round(),
                        ),
                        onChangeEnd: (_) => _persist(),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ];
      case _SettingsCategory.appearance:
        final themeIndex = switch (_themeMode) {
          'light' => 1,
          'dark' => 2,
          _ => 0,
        };
        return [
          _SettingsSection(
            icon: Symbols.palette,
            title: '外观',
            children: [
              _SettingsRow(
                title: '主题模式',
                subtitle: '跟随系统或固定为浅色 / 深色',
                control: M3ESegmentedRow(
                  equalWidth: false,
                  selectionMode: M3ESelectionMode.single,
                  selectedIndices: {themeIndex},
                  onSelectionChanged: (indices) {
                    final index = indices.firstOrNull;
                    if (index == null) return;
                    setState(() {
                      _themeMode = switch (index) {
                        1 => 'light',
                        2 => 'dark',
                        _ => 'system',
                      };
                    });
                    _persist();
                  },
                  children: const [
                    Text('跟随系统'),
                    Text('浅色'),
                    Text('深色'),
                  ],
                ),
              ),
              _SettingsRow(
                title: '主题色',
                subtitle: '用于生成界面配色与按钮颜色',
                control: Wrap(
                  spacing: 10,
                  runSpacing: 10,
                  children: [
                    for (final seed in _seeds)
                      _ColorBubble(
                        color: Color(seed),
                        selected: _seedColor == seed,
                        onTap: () {
                          setState(() => _seedColor = seed);
                          _persist();
                        },
                      ),
                  ],
                ),
              ),
            ],
          ),
        ];
      case _SettingsCategory.download:
        final mirrorIndex = switch (_downloadMirror) {
          'official' => 1,
          'bmclapi' => 2,
          _ => 0,
        };
        return [
          _SettingsSection(
            icon: Symbols.cloud_download,
            title: '下载源',
            children: [
              _SettingsRow(
                title: 'Mojang 文件来源',
                subtitle: '中国大陆用户建议使用 BMCLAPI 镜像',
                control: M3ESegmentedRow(
                  equalWidth: false,
                  selectionMode: M3ESelectionMode.single,
                  selectedIndices: {mirrorIndex},
                  onSelectionChanged: (indices) {
                    final index = indices.firstOrNull;
                    if (index == null) return;
                    setState(() {
                      _downloadMirror = switch (index) {
                        1 => 'official',
                        2 => 'bmclapi',
                        _ => 'auto',
                      };
                    });
                    _persist();
                  },
                  children: const [
                    Text('自动'),
                    Text('官方'),
                    Text('BMCLAPI'),
                  ],
                ),
              ),
              _SettingsRow(
                title: 'CurseForge API Key',
                subtitle: '可选；Modrinth 不需要配置',
                control: SizedBox(
                  width: 400,
                  child: TextField(
                    controller: _curseforgeKey,
                    obscureText: true,
                    onChanged: (_) => _scheduleSave(),
                    decoration: const InputDecoration(
                      isDense: true,
                      hintText: '粘贴 API Key',
                    ),
                  ),
                ),
              ),
            ],
          ),
        ];
      case _SettingsCategory.about:
        return [
          _SettingsSection(
            icon: Symbols.info,
            title: '关于 Qelvo',
            children: [
              _InfoRow('Qelvo', widget.controller.version),
              _InfoRow(
                '系统',
                '${widget.controller.os} · ${widget.controller.arch}',
              ),
              _InfoRow('数据目录', widget.controller.dataDir),
              _InfoRow('游戏目录', widget.controller.gameRoot),
              Padding(
                padding: const EdgeInsets.only(top: 10),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    OutlinedButton.icon(
                      onPressed: () => widget.controller.openPath(
                        widget.controller.dataDir,
                      ),
                      icon: const Icon(Symbols.folder_open),
                      label: const Text('打开数据目录'),
                    ),
                    OutlinedButton.icon(
                      onPressed: () => widget.controller.openPath(
                        widget.controller.gameRoot,
                      ),
                      icon: const Icon(Symbols.sports_esports),
                      label: const Text('打开游戏目录'),
                    ),
                  ],
                ),
              ),
              Padding(
                padding: const EdgeInsets.only(top: 10),
                child: Text(
                  'Qelvo 使用 Flutter + Rust 构建。Minecraft 相关下载来自 Mojang、Fabric、Forge、NeoForge、Quilt 与 Azul 官方服务。',
                  style: TextStyle(
                    color: colors.onSurfaceVariant,
                    height: 1.5,
                  ),
                ),
              ),
            ],
          ),
        ];
    }
  }

  int get _memoryValue {
    final value = int.tryParse(_memory.text.trim());
    if (value == null) return widget.controller.settings.defaultMemoryMb;
    return value.clamp(1024, 32768);
  }

  String _formatMemory(int mb) {
    if (mb >= 1024) {
      final gb = mb / 1024;
      return gb == gb.roundToDouble()
          ? '${gb.round()} GB'
          : '${gb.toStringAsFixed(1)} GB';
    }
    return '$mb MB';
  }
}

enum _SettingsCategory { global, java, general, appearance, download, about }

class _NavGroup extends StatelessWidget {
  const _NavGroup({required this.label, required this.items});

  final String? label;
  final List<Widget> items;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (label != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 8, 10, 4),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    label!,
                    style: TextStyle(
                      fontSize: 11,
                      fontWeight: FontWeight.w600,
                      color: colors.onSurfaceVariant,
                    ),
                  ),
                  const SizedBox(height: 4),
                  Divider(
                    height: 1,
                    color: colors.outlineVariant.withValues(alpha: 0.4),
                  ),
                ],
              ),
            ),
          ...items,
        ],
      ),
    );
  }
}

class _NavEntry extends StatelessWidget {
  const _NavEntry({
    required this.icon,
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2, horizontal: 4),
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          hoverColor: colors.surfaceContainerHighest.withValues(alpha: 0.6),
          onTap: onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 200),
            curve: Curves.easeOutCubic,
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 11),
            decoration: BoxDecoration(
              color: selected ? colors.secondaryContainer : Colors.transparent,
              borderRadius: BorderRadius.circular(12),
            ),
            child: Row(
              children: [
                Icon(
                  icon,
                  size: 20,
                  color: selected
                      ? colors.onSecondaryContainer
                      : colors.onSurfaceVariant,
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    label,
                    style: TextStyle(
                      fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                      color: selected
                          ? colors.onSecondaryContainer
                          : colors.onSurface,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _SettingsSection extends StatelessWidget {
  const _SettingsSection({
    required this.icon,
    required this.title,
    required this.children,
    this.trailing,
  });

  final IconData icon;
  final String title;
  final List<Widget> children;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.only(bottom: 26),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(4, 0, 4, 10),
            child: Row(
              children: [
                Icon(icon, size: 20, color: colors.primary),
                const SizedBox(width: 9),
                Text(
                  title,
                  style: Theme.of(context).textTheme.titleMedium
                      ?.copyWith(fontWeight: FontWeight.w700),
                ),
                const Spacer(),
                if (trailing != null) trailing!,
              ],
            ),
          ),
          Material(
            color: colors.surfaceContainerLow,
            borderRadius: BorderRadius.circular(22),
            clipBehavior: Clip.antiAlias,
            child: Column(
              children: [
                for (var index = 0; index < children.length; index++) ...[
                  if (index > 0)
                    Divider(
                      height: 1,
                      indent: 20,
                      endIndent: 20,
                      color: colors.outlineVariant.withValues(alpha: 0.35),
                    ),
                  children[index],
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _SettingsRow extends StatelessWidget {
  const _SettingsRow({
    required this.title,
    this.subtitle,
    required this.control,
  });

  final String title;
  final String? subtitle;
  final Widget control;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 15),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: const TextStyle(fontWeight: FontWeight.w600),
                ),
                if (subtitle != null) ...[
                  const SizedBox(height: 2),
                  Text(
                    subtitle!,
                    style: TextStyle(
                      fontSize: 12,
                      color: colors.onSurfaceVariant,
                      height: 1.35,
                    ),
                  ),
                ],
              ],
            ),
          ),
          const SizedBox(width: 24),
          control,
        ],
      ),
    );
  }
}

class _InfoRow extends StatelessWidget {
  const _InfoRow(this.label, this.value);

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 7),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 110,
            child: Text(
              label,
              style: TextStyle(color: colors.onSurfaceVariant),
            ),
          ),
          Expanded(child: SelectableText(value)),
        ],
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
    final colors = Theme.of(context).colorScheme;
    return InkWell(
      borderRadius: BorderRadius.circular(999),
      onTap: onTap,
      child: Container(
        width: 38,
        height: 38,
        decoration: BoxDecoration(
          color: color,
          shape: BoxShape.circle,
          border: Border.all(
            color: selected ? colors.onSurface : Colors.transparent,
            width: 2.5,
          ),
        ),
        child: selected
            ? const Icon(Symbols.check, size: 20, color: Colors.white)
            : null,
      ),
    );
  }
}
