import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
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
  String _language = 'zh-CN';
  int? _seedColor;
  int _concurrency = 16;
  bool _showSnapshots = true;
  bool _showOldVersions = false;
  String _downloadMirror = 'auto';
  bool _closeOnLaunch = false;
  String? _javaPath;
  List<JavaVm> _javas = const [];
  bool _loadingJava = false;
  final Set<int> _installingJava = {};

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
    _language = settings.language.toLowerCase().startsWith('zh')
        ? 'zh-CN'
        : 'en-US';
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
        language: _language,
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

  Future<void> _installJava(int major) async {
    if (_installingJava.contains(major)) return;
    setState(() => _installingJava.add(major));
    try {
      await widget.controller.installJava(major);
      await _loadJava();
      if (mounted) {
        showToast(context, tr('Java {major} is ready', {'major': major}));
      }
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _installingJava.remove(major));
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
    final group = XTypeGroup(label: tr('Java executable'));
    final file = await openFile(acceptedTypeGroups: [group]);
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
                          ? tr('Saving…')
                          : _saved
                          ? tr('Saved')
                          : tr('Auto-save'),
                      style: theme.typography.caption?.copyWith(
                        color: theme.resources.textFillColorSecondary,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                _Section(
                  title: tr('Appearance'),
                  children: [
                    _Row(
                      label: tr('Theme mode'),
                      control: SizedBox(
                        width: 180,
                        child: ComboBox<String>(
                          value: _themeMode,
                          isExpanded: true,
                          items: [
                            ComboBoxItem(
                              value: 'system',
                              child: Text(tr('System')),
                            ),
                            ComboBoxItem(
                              value: 'light',
                              child: Text(tr('Light')),
                            ),
                            ComboBoxItem(
                              value: 'dark',
                              child: Text(tr('Dark')),
                            ),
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
                      label: tr('Language'),
                      control: SizedBox(
                        width: 180,
                        child: ComboBox<String>(
                          value: _language,
                          isExpanded: true,
                          items: [
                            ComboBoxItem(
                              value: 'zh-CN',
                              child: Text(tr('Simplified Chinese')),
                            ),
                            ComboBoxItem(
                              value: 'en-US',
                              child: Text(tr('English')),
                            ),
                          ],
                          onChanged: (value) {
                            if (value == null) return;
                            setState(() => _language = value);
                            _persist();
                          },
                        ),
                      ),
                    ),
                    _Row(
                      label: tr('Accent color'),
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
                                    Text(tr(accent.$2)),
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
                  title: tr('Game'),
                  children: [
                    _Row(
                      label: tr('Game directory'),
                      subtitle: tr(
                        'Location of versions, assets, instances and Java',
                      ),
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
                      label: tr('Default max memory'),
                      subtitle: tr(
                        'Used for new instances and can be overridden',
                      ),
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
                      label: tr('Global JVM arguments'),
                      subtitle: tr(
                        'Appended to every instance, e.g. -XX:+UseG1GC',
                      ),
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
                      label: tr('Minimize after launch'),
                      subtitle: tr(
                        'Minimize Qelvo once the game process starts',
                      ),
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
                  title: tr('Java'),
                  leading: const BrandIcon('java', size: 14, radius: 2),
                  trailing: IconButton(
                    onPressed: _loadingJava ? null : _loadJava,
                    icon: const Icon(Symbols.refresh, size: 15),
                  ),
                  children: [
                    _Row(
                      label: tr('Default Java'),
                      subtitle: tr(
                        'Empty selects a matching runtime automatically',
                      ),
                      control: SizedBox(
                        width: 360,
                        child: ComboBox<String?>(
                          value: _javaPath,
                          isExpanded: true,
                          placeholder: Text(tr('Automatic')),
                          items: [
                            ComboBoxItem(
                              value: null,
                              child: Text(tr('Automatic')),
                            ),
                            for (final java in _javas)
                              ComboBoxItem(
                                value: java.path,
                                child: Text(
                                  tr('Java {major} · {path}', {
                                    'major': java.major,
                                    'path': java.path,
                                  }),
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
                      label: tr('Manage runtimes'),
                      control: Wrap(
                        spacing: 6,
                        children: [
                          Button(
                            onPressed: _pickJava,
                            child: Text(tr('Add manually')),
                          ),
                          for (final major in [8, 17, 21])
                            Button(
                              onPressed: _installingJava.contains(major)
                                  ? null
                                  : () => _installJava(major),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  if (_installingJava.contains(major)) ...[
                                    const SizedBox(
                                      width: 12,
                                      height: 12,
                                      child: ProgressRing(strokeWidth: 2),
                                    ),
                                    const SizedBox(width: 6),
                                  ],
                                  Text(
                                    _installingJava.contains(major)
                                        ? tr('Installing Java {major}…', {
                                            'major': major,
                                          })
                                        : tr('Install Java {major}', {
                                            'major': major,
                                          }),
                                  ),
                                ],
                              ),
                            ),
                        ],
                      ),
                    ),
                  ],
                ),
                _Section(
                  title: tr('Downloads'),
                  children: [
                    _Row(
                      label: tr('Download source'),
                      subtitle: tr(
                        'Auto measures the fastest source and can combine both',
                      ),
                      control: SizedBox(
                        width: 240,
                        child: ComboBox<String>(
                          value: _downloadMirror,
                          isExpanded: true,
                          items: [
                            ComboBoxItem(
                              value: 'auto',
                              child: Text(tr('Automatic (fastest)')),
                            ),
                            ComboBoxItem(
                              value: 'official',
                              child: Text(tr('Force Mojang')),
                            ),
                            ComboBoxItem(
                              value: 'bmclapi',
                              child: Text(tr('Force BMCLAPI')),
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
                      label: tr('Download concurrency'),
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
                              onChanged: (value) =>
                                  setState(() => _concurrency = value.round()),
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
                      subtitle: tr('Optional; not required for Modrinth'),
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
                  title: tr('Version visibility'),
                  children: [
                    _Row(
                      label: tr('Show snapshots'),
                      control: ToggleSwitch(
                        checked: _showSnapshots,
                        onChanged: (value) {
                          setState(() => _showSnapshots = value);
                          _persist();
                        },
                      ),
                    ),
                    _Row(
                      label: tr('Show old versions'),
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
                if (leading != null) ...[leading!, const SizedBox(width: 6)],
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
  const _Row({required this.label, this.subtitle, required this.control});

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
