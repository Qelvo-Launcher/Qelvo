import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/brand_icons.dart';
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
  String? _javaPath;
  List<JavaVm> _javas = const [];
  bool _loadingJava = false;

  Timer? _debounce;
  bool _saving = false;
  bool _saved = false;
  bool _pendingSave = false;

  static const _accents = <(int, String)>[
    (0xFF6750A4, 'Purple'),
    (0xFF4A5C92, 'Blue'),
    (0xFF2E6A3A, 'Green'),
    (0xFF8B5000, 'Orange'),
    (0xFFB3261E, 'Red'),
    (0xFF006A6A, 'Teal'),
    (0xFF7A4E7E, 'Magenta'),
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
    _seedColor = settings.seedColor ?? _accents.first.$1;
    _concurrency = settings.downloadConcurrency;
    _showSnapshots = settings.showSnapshots;
    _showOldVersions = settings.showOldVersions;
    _downloadMirror = settings.downloadMirror;
    _closeOnLaunch = settings.closeOnLaunch;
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
        maxConcurrentTasks: current.maxConcurrentTasks,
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
    const group = XTypeGroup(label: 'Java executable');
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

  int get _memoryValue {
    final value = int.tryParse(_memory.text.trim());
    if (value == null) return widget.controller.settings.defaultMemoryMb;
    return value.clamp(1024, 32768);
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return ScaffoldPage(
      padding: kPagePadding,
      content: SingleChildScrollView(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 820),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    const Spacer(),
                    if (_saving)
                      const SizedBox(
                        width: 13,
                        height: 13,
                        child: ProgressRing(strokeWidth: 2),
                      )
                    else
                      Icon(
                        _saved ? Symbols.check_circle : Symbols.cloud_done,
                        size: 14,
                        color: _saved
                            ? Colors.green.normal
                            : theme.resources.textFillColorTertiary,
                      ),
                    const SizedBox(width: 6),
                    Text(
                      _saving
                          ? 'Saving…'
                          : _saved
                          ? 'Saved'
                          : 'Auto-save',
                      style: theme.typography.caption?.copyWith(
                        color: theme.resources.textFillColorSecondary,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                _Section(
                  title: 'Appearance',
                  children: [
                    _Row(
                      label: 'Theme mode',
                      control: SizedBox(
                        width: 180,
                        child: ComboBox<String>(
                          value: _themeMode,
                          isExpanded: true,
                          items: const [
                            ComboBoxItem(value: 'system', child: Text('System')),
                            ComboBoxItem(value: 'light', child: Text('Light')),
                            ComboBoxItem(value: 'dark', child: Text('Dark')),
                          ],
                          onChanged: (value) {
                            if (value == null) return;
                            setState(() => _themeMode = value);
                            _persist();
                          },
                        ),
                      ),
                    ),
                    _Row(
                      label: 'Accent color',
                      control: SizedBox(
                        width: 180,
                        child: ComboBox<int>(
                          value: _seedColor,
                          isExpanded: true,
                          items: [
                            for (final accent in _accents)
                              ComboBoxItem(
                                value: accent.$1,
                                child: Row(
                                  children: [
                                    Container(
                                      width: 12,
                                      height: 12,
                                      decoration: BoxDecoration(
                                        color: Color(accent.$1),
                                        borderRadius: BorderRadius.circular(2),
                                      ),
                                    ),
                                    const SizedBox(width: 8),
                                    Text(accent.$2),
                                  ],
                                ),
                              ),
                          ],
                          onChanged: (value) {
                            if (value == null) return;
                            setState(() => _seedColor = value);
                            _persist();
                          },
                        ),
                      ),
                    ),
                  ],
                ),
                _Section(
                  title: 'Game',
                  children: [
                    _Row(
                      label: 'Game directory',
                      subtitle: 'Location of versions, assets, instances and Java',
                      control: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          SizedBox(
                            width: 360,
                            child: TextBox(
                              controller: _gameRoot,
                              focusNode: _gameRootFocus,
                              onChanged: (value) {
                                if (Directory(value.trim()).existsSync()) {
                                  _scheduleSave();
                                }
                              },
                              onSubmitted: (_) => _persist(),
                            ),
                          ),
                          const SizedBox(width: 6),
                          IconButton(
                            onPressed: _pickRoot,
                            icon: const Icon(Symbols.folder_open, size: 16),
                          ),
                        ],
                      ),
                    ),
                    _Row(
                      label: 'Default max memory',
                      subtitle: 'Used for new instances and can be overridden',
                      control: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          SizedBox(
                            width: 240,
                            child: Slider(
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
                          ),
                          SizedBox(
                            width: 60,
                            child: Text(
                              _formatMemory(_memoryValue),
                              textAlign: TextAlign.right,
                            ),
                          ),
                        ],
                      ),
                    ),
                    _Row(
                      label: 'Global JVM arguments',
                      subtitle: 'Appended to every instance, e.g. -XX:+UseG1GC',
                      control: SizedBox(
                        width: 360,
                        child: TextBox(
                          controller: _jvmArgs,
                          maxLines: 2,
                          onChanged: (_) => _scheduleSave(),
                        ),
                      ),
                    ),
                    _Row(
                      label: 'Minimize after launch',
                      subtitle: 'Minimize Qelvo once the game process starts',
                      control: ToggleSwitch(
                        checked: _closeOnLaunch,
                        onChanged: (value) {
                          setState(() => _closeOnLaunch = value);
                          _persist();
                        },
                      ),
                    ),
                  ],
                ),
                _Section(
                  title: 'Java',
                  leading: const BrandIcon('java', size: 14, radius: 2),
                  trailing: IconButton(
                    onPressed: _loadingJava ? null : _loadJava,
                    icon: const Icon(Symbols.refresh, size: 15),
                  ),
                  children: [
                    _Row(
                      label: 'Default Java',
                      subtitle: 'Empty selects a matching runtime automatically',
                      control: SizedBox(
                        width: 360,
                        child: ComboBox<String?>(
                          value: _javaPath,
                          isExpanded: true,
                          placeholder: const Text('Automatic'),
                          items: [
                            const ComboBoxItem(
                              value: null,
                              child: Text('Automatic'),
                            ),
                            for (final java in _javas)
                              ComboBoxItem(
                                value: java.path,
                                child: Text(
                                  'Java ${java.major} · ${java.path}',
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
                    _Row(
                      label: 'Manage runtimes',
                      control: Wrap(
                        spacing: 6,
                        children: [
                          Button(
                            onPressed: _pickJava,
                            child: const Text('Add manually'),
                          ),
                          for (final major in [8, 17, 21])
                            Button(
                              onPressed: () async {
                                await widget.controller.installJava(major);
                                await _loadJava();
                              },
                              child: Text('Install Java $major'),
                            ),
                        ],
                      ),
                    ),
                  ],
                ),
                _Section(
                  title: 'Downloads',
                  children: [
                    _Row(
                      label: 'Mojang source',
                      subtitle: 'BMCLAPI is recommended in mainland China',
                      control: SizedBox(
                        width: 220,
                        child: ComboBox<String>(
                          value: _downloadMirror,
                          isExpanded: true,
                          items: const [
                            ComboBoxItem(value: 'auto', child: Text('Automatic')),
                            ComboBoxItem(
                              value: 'official',
                              child: Text('Mojang Official'),
                            ),
                            ComboBoxItem(
                              value: 'bmclapi',
                              child: Text('BMCLAPI mirror'),
                            ),
                          ],
                          onChanged: (value) {
                            if (value == null) return;
                            setState(() => _downloadMirror = value);
                            _persist();
                          },
                        ),
                      ),
                    ),
                    _Row(
                      label: 'Download concurrency',
                      control: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          SizedBox(
                            width: 240,
                            child: Slider(
                              value: _concurrency.toDouble(),
                              min: 1,
                              max: 30,
                              divisions: 29,
                              onChanged: (value) => setState(
                                () => _concurrency = value.round(),
                              ),
                              onChangeEnd: (_) => _persist(),
                            ),
                          ),
                          SizedBox(
                            width: 36,
                            child: Text(
                              '$_concurrency',
                              textAlign: TextAlign.right,
                            ),
                          ),
                        ],
                      ),
                    ),
                    _Row(
                      label: 'CurseForge API Key',
                      subtitle: 'Optional; not required for Modrinth',
                      control: SizedBox(
                        width: 360,
                        child: TextBox(
                          controller: _curseforgeKey,
                          obscureText: true,
                          onChanged: (_) => _scheduleSave(),
                        ),
                      ),
                    ),
                  ],
                ),
                _Section(
                  title: 'Version visibility',
                  children: [
                    _Row(
                      label: 'Show snapshots',
                      control: ToggleSwitch(
                        checked: _showSnapshots,
                        onChanged: (value) {
                          setState(() => _showSnapshots = value);
                          _persist();
                        },
                      ),
                    ),
                    _Row(
                      label: 'Show old versions',
                      control: ToggleSwitch(
                        checked: _showOldVersions,
                        onChanged: (value) {
                          setState(() => _showOldVersions = value);
                          _persist();
                        },
                      ),
                    ),
                  ],
                ),
                _Section(
                  title: 'About',
                  children: [
                    _InfoRow('Qelvo', widget.controller.version),
                    _InfoRow(
                      'System',
                      '${widget.controller.os} · ${widget.controller.arch}',
                    ),
                    _InfoRow('Data directory', widget.controller.dataDir),
                    _InfoRow('Game directory', widget.controller.gameRoot),
                    Padding(
                      padding: const EdgeInsets.fromLTRB(14, 6, 14, 12),
                      child: Wrap(
                        spacing: 6,
                        children: [
                          Button(
                            onPressed: () => widget.controller.openPath(
                              widget.controller.dataDir,
                            ),
                            child: const Text('Open data directory'),
                          ),
                          Button(
                            onPressed: () => widget.controller.openPath(
                              widget.controller.gameRoot,
                            ),
                            child: const Text('Open game directory'),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 30),
              ],
            ),
          ),
        ),
      ),
    );
  }

  String _formatMemory(int mb) {
    final gb = mb / 1024;
    return gb == gb.roundToDouble()
        ? '${gb.round()} GB'
        : '${gb.toStringAsFixed(1)} GB';
  }
}

class _Section extends StatelessWidget {
  const _Section({
    required this.title,
    required this.children,
    this.trailing,
    this.leading,
  });

  final String title;
  final List<Widget> children;
  final Widget? trailing;
  final Widget? leading;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 2, bottom: 6),
            child: Row(
              children: [
                if (leading != null) ...[
                  leading!,
                  const SizedBox(width: 6),
                ],
                Text(
                  title,
                  style: theme.typography.bodyStrong?.copyWith(
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const Spacer(),
                if (trailing != null) trailing!,
              ],
            ),
          ),
          Card(
            padding: EdgeInsets.zero,
            child: Column(
              children: [
                for (var index = 0; index < children.length; index++) ...[
                  if (index > 0)
                    Container(
                      height: 1,
                      color: theme.resources.dividerStrokeColorDefault,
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

class _Row extends StatelessWidget {
  const _Row({
    required this.label,
    this.subtitle,
    required this.control,
  });

  final String label;
  final String? subtitle;
  final Widget control;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(label, style: theme.typography.body),
                if (subtitle != null)
                  Text(
                    subtitle!,
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorTertiary,
                    ),
                  ),
              ],
            ),
          ),
          const SizedBox(width: 16),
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
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 7),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 100,
            child: Text(
              label,
              style: theme.typography.caption?.copyWith(
                color: theme.resources.textFillColorSecondary,
              ),
            ),
          ),
          Expanded(
            child: SelectableText(
              value,
              style: theme.typography.caption,
            ),
          ),
        ],
      ),
    );
  }
}
