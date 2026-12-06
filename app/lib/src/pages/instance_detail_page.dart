import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import '../rust/api/types.dart' as rt;
import '../ui/brand_icons.dart';
import '../ui/dependency_dialog.dart';
import '../ui/widgets.dart';

enum _Section {
  settings,
  mods,
  resourcePacks,
  shaders,
  worlds,
  screenshots,
  logs,
  network,
}

class InstanceDetailPage extends StatefulWidget {
  const InstanceDetailPage({
    super.key,
    required this.controller,
    required this.instanceId,
    required this.initialName,
    this.onOpenTasks,
  });

  final AppController controller;
  final String instanceId;
  final String initialName;
  final VoidCallback? onOpenTasks;

  @override
  State<InstanceDetailPage> createState() => _InstanceDetailPageState();
}

class _InstanceDetailPageState extends State<InstanceDetailPage> {
  InstanceDetailVm? _detail;
  InstanceFilesVm? _files;
  bool _loading = true;
  bool _saving = false;
  bool _saved = false;
  bool _pendingSave = false;
  bool _logsLoaded = false;
  Timer? _saveTimer;
  String? _error;
  String? _filesError;
  _Section _section = _Section.settings;
  int _sectionDirection = 1;

  final _name = TextEditingController();
  final _server = TextEditingController();
  final _notes = TextEditingController();
  final _jvmArgs = TextEditingController();
  final _gameArgs = TextEditingController();
  final _width = TextEditingController();
  final _height = TextEditingController();
  bool _fullscreen = false;
  int _memory = 4096;
  String? _javaPath;
  List<JavaVm> _javas = const [];
  final Set<String> _busyKeys = {};

  bool _busy(String key) => _busyKeys.contains(key);

  Future<void> _runBusy(
    String key,
    Future<void> Function() action, {
    bool reloadFiles = false,
  }) async {
    if (_busyKeys.contains(key)) return;
    setState(() => _busyKeys.add(key));
    try {
      await action();
      if (reloadFiles) await _reloadFiles();
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _busyKeys.remove(key));
    }
  }

  @override
  void initState() {
    super.initState();
    _load();
    _loadJava();
  }

  @override
  void dispose() {
    _saveTimer?.cancel();
    _name.dispose();
    _server.dispose();
    _notes.dispose();
    _jvmArgs.dispose();
    _gameArgs.dispose();
    _width.dispose();
    _height.dispose();
    super.dispose();
  }

  Future<void> _load({bool files = true}) async {
    // Load the settings and the file lists in parallel: the page only waits
    // for the detail so the settings tab is interactive as soon as possible.
    if (files) {
      await Future.wait([_loadDetail(), _reloadFiles()]);
    } else {
      await _loadDetail();
    }
  }

  Future<void> _loadDetail() async {
    try {
      final detail = await widget.controller.detail(widget.instanceId);
      if (!mounted) return;
      setState(() {
        _detail = detail;
        _name.text = detail.instance.name;
        _server.text = detail.server ?? '';
        _notes.text = detail.notes;
        _jvmArgs.text = detail.jvmArgs.join(' ');
        _gameArgs.text = detail.gameArgs.join(' ');
        _width.text = detail.width?.toString() ?? '';
        _height.text = detail.height?.toString() ?? '';
        _fullscreen = detail.fullscreen;
        _memory = detail.memoryMaxMb;
        _javaPath = detail.javaPath;
        _loading = false;
        _error = null;
      });
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
  }

  /// Reloads the instance file lists without re-fetching the instance detail
  /// or the game log. File operations only change mods/packs/worlds, so the
  /// rest of the page keeps its current state.
  Future<void> _reloadFiles() async {
    if (!mounted) return;
    setState(() => _filesError = null);
    try {
      final instanceFiles = await widget.controller.instanceFiles(
        widget.instanceId,
      );
      if (!mounted) return;
      setState(() => _files = instanceFiles);
    } catch (exception) {
      if (!mounted) return;
      setState(() => _filesError = exception.toString());
      return;
    }
    if (_logsLoaded) return;
    try {
      await widget.controller.loadLogs(widget.instanceId);
      _logsLoaded = true;
    } catch (_) {
      // Logs are loaded best-effort; the files themselves are still usable.
    }
  }

  /// Returns a placeholder while the file lists have not arrived yet (or a
  /// retry view if they failed). Keeps detail settings usable even when the
  /// file scan is slow or errors out.
  Widget? _filesGuard() {
    if (_files != null) return null;
    final error = _filesError;
    if (error != null) {
      return Center(
        child: EmptyState(
          icon: Symbols.error,
          title: tr('Failed to load files'),
          message: error,
          action: FilledButton(
            onPressed: _reloadFiles,
            child: Text(tr('Retry')),
          ),
        ),
      );
    }
    return const Center(child: ProgressRing());
  }

  Future<void> _loadJava() async {
    try {
      final javas = await widget.controller.detectJava();
      if (mounted) setState(() => _javas = javas);
    } catch (_) {}
  }

  List<String> _splitArgs(String input) => input
      .split(RegExp(r'\s+'))
      .map((value) => value.trim())
      .where((value) => value.isNotEmpty)
      .toList(growable: false);

  void _scheduleSave() {
    _saved = false;
    _saveTimer?.cancel();
    _saveTimer = Timer(const Duration(milliseconds: 500), _save);
  }

  Future<void> _save() async {
    _saveTimer?.cancel();
    if (_saving) {
      _pendingSave = true;
      return;
    }
    setState(() {
      _saving = true;
      _saved = false;
    });
    try {
      await widget.controller.updateInstance(
        rt.UpdateInstanceRequest(
          id: widget.instanceId,
          name: _name.text.trim(),
          memoryMaxMb: _memory,
          jvmArgs: _splitArgs(_jvmArgs.text),
          gameArgs: _splitArgs(_gameArgs.text),
          notes: _notes.text,
          server: _server.text,
          clearServer: _server.text.trim().isEmpty,
          width: int.tryParse(_width.text),
          height: int.tryParse(_height.text),
          fullscreen: _fullscreen,
          javaPath: _javaPath,
          clearJavaPath: _javaPath == null,
        ),
      );
      if (!mounted) return;
      setState(() => _saved = true);
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _saving = false);
      if (_pendingSave) {
        _pendingSave = false;
        unawaited(_save());
      }
    }
  }

  Future<void> _pickIcon() async {
    final group = XTypeGroup(
      label: tr('Instance icon'),
      extensions: const ['png', 'jpg', 'jpeg', 'webp'],
    );
    final file = await openFile(acceptedTypeGroups: [group]);
    if (file == null || !mounted) return;
    try {
      await widget.controller.setInstanceIcon(widget.instanceId, file.path);
      if (!mounted) return;
      showToast(context, tr('Instance icon updated'));
      await _load(files: false);
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  Future<void> _changeVersion() async {
    final detail = _detail;
    if (detail == null) return;
    final choice = await showDialog<_VersionChoice>(
      context: context,
      builder: (context) => _VersionDialog(
        controller: widget.controller,
        currentVersion: detail.instance.version,
        currentLoader: detail.instance.loaderKind,
        currentBuild: detail.instance.loaderBuild,
      ),
    );
    if (choice == null || !mounted) return;
    await _runBusy('version', () async {
      await widget.controller.updateInstance(
        rt.UpdateInstanceRequest(
          id: widget.instanceId,
          version: choice.version,
          loaderKind: choice.loaderKind,
          loaderBuild: choice.loaderBuild,
          clearJavaPath: false,
          clearServer: false,
        ),
      );
      await widget.controller.repairInstance(widget.instanceId);
      if (!mounted) return;
      showToast(context, tr('Installing the new game version and loader'));
      await _load(files: false);
    });
  }

  Future<void> _export() async {
    final location = await getSaveLocation(
      suggestedName: '${_detail?.instance.name ?? widget.initialName}.mrpack',
      acceptedTypeGroups: [
        XTypeGroup(label: tr('Modrinth modpack'), extensions: const ['mrpack']),
      ],
    );
    if (location == null || !mounted) return;
    await _runBusy('export', () async {
      await widget.controller.exportModpack(widget.instanceId, location.path);
      if (mounted) showToast(context, tr('Exporting modpack…'));
    });
  }

  Future<void> _repair() => _runBusy(
    'repair',
    () => widget.controller.repairInstance(widget.instanceId),
  );

  Future<void> _toggleLaunch() async {
    final current = widget.controller.instances
        .where((item) => item.id == widget.instanceId)
        .firstOrNull;
    final running = current?.running ?? _detail?.instance.running ?? false;
    if (running) {
      await widget.controller.stop(widget.instanceId);
    } else {
      await widget.controller.launch(widget.instanceId);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    if (_loading) {
      return const Center(child: ProgressRing());
    }
    if (_error != null) {
      return Center(
        child: EmptyState(
          icon: Symbols.error,
          title: tr('Failed to load'),
          message: _error!,
          action: FilledButton(onPressed: _load, child: Text(tr('Retry'))),
        ),
      );
    }
    final detail = _detail!;
    final instance =
        widget.controller.instances
            .where((item) => item.id == widget.instanceId)
            .firstOrNull ??
        detail.instance;
    return ScaffoldPage(
      padding: EdgeInsets.zero,
      content: Column(
        children: [
          Container(
            padding: const EdgeInsets.fromLTRB(20, 14, 20, 12),
            decoration: BoxDecoration(
              color: theme.micaBackgroundColor,
              border: Border(
                bottom: BorderSide(
                  color: theme.resources.dividerStrokeColorDefault,
                ),
              ),
            ),
            child: Row(
              children: [
                GestureDetector(
                  onTap: _pickIcon,
                  child: Tooltip(
                    message: tr('Change icon'),
                    child: _InstanceAvatar(instance: instance, size: 52),
                  ),
                ),
                const SizedBox(width: 14),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        instance.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: theme.typography.title?.copyWith(
                          fontWeight: FontWeight.w600,
                          fontSize: 19,
                        ),
                      ),
                      const SizedBox(height: 4),
                      Wrap(
                        spacing: 8,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(
                            tr('Minecraft {version}', {
                              'version': instance.version,
                            }),
                            style: theme.typography.caption?.copyWith(
                              color: theme.resources.textFillColorSecondary,
                            ),
                          ),
                          if (instance.loaderKind.isNotEmpty)
                            LoaderBadge(
                              kind: instance.loaderKind,
                              buildNumber: instance.loaderBuild,
                            ),
                          if (instance.running)
                            _Tag(tr('Running'), color: Colors.green.normal),
                        ],
                      ),
                    ],
                  ),
                ),
                ListenableBuilder(
                  listenable: widget.controller.tasksListenable,
                  builder: (context, _) {
                    final busy =
                        instance.running ||
                        widget.controller.operationFor(widget.instanceId) !=
                            null;
                    return DropDownButton(
                      buttonBuilder: (context, open) => IconButton(
                        onPressed: open,
                        icon: const Icon(Symbols.more_horiz, size: 17),
                      ),
                      items: [
                        MenuFlyoutItem(
                          text: Text(tr('Change game version')),
                          onPressed: busy ? null : _changeVersion,
                        ),
                        MenuFlyoutItem(
                          text: Text(tr('Export modpack')),
                          onPressed: busy || _busyKeys.isNotEmpty
                              ? null
                              : _export,
                        ),
                        MenuFlyoutItem(
                          text: Text(tr('Open game directory')),
                          onPressed: () => widget.controller.openInstanceDir(
                            widget.instanceId,
                          ),
                        ),
                        MenuFlyoutItem(
                          text: Text(tr('Verify game files')),
                          onPressed: busy ? null : _repair,
                        ),
                      ],
                    );
                  },
                ),
                const SizedBox(width: 8),
                InstanceLaunchButton(
                  controller: widget.controller,
                  instance: instance,
                  onLaunch: _toggleLaunch,
                ),
              ],
            ),
          ),
          InstanceOperationBanner(
            controller: widget.controller,
            instanceId: widget.instanceId,
            onOpenTasks: widget.onOpenTasks,
          ),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
            decoration: BoxDecoration(
              color: theme.micaBackgroundColor,
              border: Border(
                bottom: BorderSide(
                  color: theme.resources.dividerStrokeColorDefault,
                ),
              ),
            ),
            child: Wrap(
              spacing: 4,
              runSpacing: 4,
              children: [
                for (final entry in const [
                  (_Section.settings, 'Settings', Symbols.tune),
                  (_Section.mods, 'Mods', Symbols.extension),
                  (
                    _Section.resourcePacks,
                    'Resource Packs',
                    Symbols.photo_library,
                  ),
                  (_Section.shaders, 'Shaders', Symbols.wb_sunny),
                  (_Section.worlds, 'Worlds', Symbols.public),
                  (_Section.screenshots, 'Screenshots', Symbols.photo_camera),
                  (_Section.logs, 'Logs', Symbols.terminal),
                  (_Section.network, 'Server', Symbols.dns),
                ])
                  ToggleButton(
                    checked: _section == entry.$1,
                    onChanged: (_) => setState(() {
                      _sectionDirection = entry.$1.index >= _section.index
                          ? 1
                          : -1;
                      _section = entry.$1;
                    }),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(entry.$3, size: 13),
                        const SizedBox(width: 5),
                        Text(tr(entry.$2)),
                      ],
                    ),
                  ),
              ],
            ),
          ),
          Expanded(
            child: QTransitionSwitcher(
              direction: _sectionDirection,
              duration: const Duration(milliseconds: 190),
              distance: 0.012,
              child: KeyedSubtree(
                key: ValueKey(_section),
                child: _buildSection(context, detail),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildSection(BuildContext context, InstanceDetailVm detail) {
    switch (_section) {
      case _Section.settings:
        return _buildSettings(context, detail);
      case _Section.mods:
        return _buildMods(context);
      case _Section.resourcePacks:
        return _buildPacks(context, kind: 'resourcepack', shader: false);
      case _Section.shaders:
        return _buildPacks(context, kind: 'shader', shader: true);
      case _Section.worlds:
        return _buildWorlds(context);
      case _Section.screenshots:
        return _buildScreenshots(context, detail);
      case _Section.logs:
        return _buildLogs(context, detail);
      case _Section.network:
        return _buildNetwork(context);
    }
  }

  Widget _buildSettings(BuildContext context, InstanceDetailVm detail) {
    final theme = FluentTheme.of(context);
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(22, 16, 22, 30),
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 760),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Text(
                    tr('Instance Settings'),
                    style: theme.typography.bodyStrong?.copyWith(
                      fontWeight: FontWeight.w600,
                      fontSize: 15,
                    ),
                  ),
                  const Spacer(),
                  if (_saving)
                    const SizedBox(
                      width: 12,
                      height: 12,
                      child: ProgressRing(strokeWidth: 2),
                    )
                  else
                    Icon(
                      _saved ? Symbols.check_circle : Symbols.cloud_done,
                      size: 13,
                      color: _saved
                          ? Colors.green.normal
                          : theme.resources.textFillColorTertiary,
                    ),
                  const SizedBox(width: 5),
                  Text(
                    _saving
                        ? tr('Saving…')
                        : _saved
                        ? tr('Saved')
                        : tr('Changes are saved automatically'),
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorSecondary,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              _FieldRow(
                label: tr('Instance name'),
                child: TextBox(
                  controller: _name,
                  onChanged: (_) => _scheduleSave(),
                ),
              ),
              _FieldRow(
                label: tr('Join server automatically'),
                child: TextBox(
                  controller: _server,
                  onChanged: (_) => _scheduleSave(),
                  placeholder: tr('Optional, e.g. mc.example.com'),
                ),
              ),
              _FieldRow(
                label: tr('Max memory'),
                child: Row(
                  children: [
                    Expanded(
                      child: Slider(
                        value: _memory.toDouble(),
                        min: 1024,
                        max: 32768,
                        divisions: 62,
                        onChanged: (value) => setState(
                          () => _memory = (value / 512).round() * 512,
                        ),
                        onChangeEnd: (_) => _save(),
                      ),
                    ),
                    SizedBox(
                      width: 56,
                      child: Text(
                        '${(_memory / 1024).toStringAsFixed(_memory % 1024 == 0 ? 0 : 1)} GB',
                        textAlign: TextAlign.right,
                      ),
                    ),
                  ],
                ),
              ),
              _FieldRow(
                label: tr('Java runtime'),
                child: ComboBox<String?>(
                  value: _javaPath,
                  isExpanded: true,
                  placeholder: Text(tr('Automatic')),
                  items: [
                    ComboBoxItem(value: null, child: Text(tr('Automatic'))),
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
                    _scheduleSave();
                  },
                ),
              ),
              _FieldRow(
                label: tr('Window size'),
                child: Row(
                  children: [
                    SizedBox(
                      width: 120,
                      child: TextBox(
                        controller: _width,
                        onChanged: (_) => _scheduleSave(),
                        placeholder: tr('Width'),
                      ),
                    ),
                    const SizedBox(width: 8),
                    SizedBox(
                      width: 120,
                      child: TextBox(
                        controller: _height,
                        onChanged: (_) => _scheduleSave(),
                        placeholder: tr('Height'),
                      ),
                    ),
                    const SizedBox(width: 16),
                    ToggleSwitch(
                      checked: _fullscreen,
                      onChanged: (value) {
                        setState(() => _fullscreen = value);
                        _scheduleSave();
                      },
                      content: Text(tr('Fullscreen')),
                    ),
                  ],
                ),
              ),
              _FieldRow(
                label: tr('JVM arguments'),
                child: TextBox(
                  controller: _jvmArgs,
                  onChanged: (_) => _scheduleSave(),
                  maxLines: 3,
                  placeholder: '-XX:+UseG1GC',
                ),
              ),
              _FieldRow(
                label: tr('Game arguments'),
                child: TextBox(
                  controller: _gameArgs,
                  onChanged: (_) => _scheduleSave(),
                  maxLines: 2,
                  placeholder: tr('Additional game arguments'),
                ),
              ),
              _FieldRow(
                label: tr('Notes'),
                child: TextBox(
                  controller: _notes,
                  maxLines: 3,
                  onChanged: (_) => _scheduleSave(),
                ),
              ),
              const SizedBox(height: 8),
              Text(
                tr('Game directory: {path}', {'path': detail.gameDir}),
                style: theme.typography.caption?.copyWith(
                  color: theme.resources.textFillColorTertiary,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildMods(BuildContext context) {
    final guard = _filesGuard();
    if (guard != null) return guard;
    final mods = _files?.mods ?? const <ModVm>[];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: tr('{count} mods', {'count': mods.length}),
          actions: [
            Button(
              onPressed: _busy('importMods') ? null : _importMods,
              child: _busy('importMods')
                  ? Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const SizedBox(
                          width: 12,
                          height: 12,
                          child: ProgressRing(strokeWidth: 2),
                        ),
                        const SizedBox(width: 6),
                        Text(tr('Importing…')),
                      ],
                    )
                  : Text(tr('Import mods')),
            ),
            Button(
              onPressed: _busy('updates') ? null : _checkUpdates,
              child: Text(
                _busy('updates') ? tr('Checking…') : tr('Check updates'),
              ),
            ),
          ],
        ),
        Expanded(
          child: mods.isEmpty
              ? EmptyState(
                  icon: Symbols.extension_off,
                  title: tr('No mods installed'),
                  message: tr('Import .jar files or install from Downloads.'),
                )
              : ListView.separated(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 20),
                  itemCount: mods.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 4),
                  itemBuilder: (context, index) {
                    final mod = mods[index];
                    return _FileRow(
                      icon: Symbols.extension,
                      imagePath: mod.iconPath,
                      title: mod.name,
                      subtitle:
                          '${mod.version.isEmpty ? tr('Unknown version') : mod.version} · ${formatBytes(mod.size)}',
                      trailing: [
                        ToggleSwitch(
                          checked: mod.enabled,
                          onChanged: (value) async {
                            await widget.controller.setModEnabled(
                              widget.instanceId,
                              mod.fileName,
                              value,
                            );
                            await _reloadFiles();
                          },
                        ),
                        IconButton(
                          onPressed: () async {
                            await widget.controller.deleteMod(
                              widget.instanceId,
                              mod.fileName,
                            );
                            await _reloadFiles();
                          },
                          icon: const Icon(Symbols.delete_outline, size: 15),
                        ),
                      ],
                    );
                  },
                ),
        ),
      ],
    );
  }

  Future<void> _importMods() async {
    final group = XTypeGroup(label: tr('Mod'), extensions: const ['jar']);
    final selections = await openFiles(acceptedTypeGroups: [group]);
    if (selections.isEmpty) return;
    await _runBusy('importMods', () async {
      final result = await widget.controller.importMods(
        widget.instanceId,
        selections.map((file) => file.path).toList(),
      );
      if (!mounted) return;
      showToast(context, tr('Imported {count} mods', {'count': result.count}));
      await _reloadFiles();
      if (!mounted || result.fileNames.isEmpty) return;
      List<DependencyGroupVm> groups = const [];
      try {
        groups = await widget.controller.checkLocalModDependencies(
          widget.instanceId,
          result.fileNames,
        );
      } catch (exception) {
        if (mounted) {
          showToast(
            context,
            tr('Could not check prerequisites: {error}', {'error': exception}),
            error: true,
          );
        }
        return;
      }
      if (!mounted) return;
      if (groups.any((group) => group.dependency.needsAttention)) {
        await showDependencyDialog(
          context,
          controller: widget.controller,
          instanceId: widget.instanceId,
          title: tr('Imported mods need prerequisites'),
          groups: groups,
          message: tr(
            'These prerequisites are required by the mods you just '
            'imported. Choose a version for each one and install the '
            'missing ones directly here.',
          ),
        );
        if (mounted) await _reloadFiles();
      }
    });
  }

  Future<void> _checkUpdates() async {
    await _runBusy('updates', () async {
      final updates = await widget.controller.checkModUpdates(
        widget.instanceId,
      );
      if (!mounted) return;
      if (updates.isEmpty) {
        showToast(context, tr('All mods are up to date'));
        return;
      }
      await showDialog<void>(
        context: context,
        builder: (context) => _UpdatesDialog(
          controller: widget.controller,
          instanceId: widget.instanceId,
          updates: updates,
          onApplied: () => _reloadFiles(),
        ),
      );
    });
  }

  Widget _buildPacks(
    BuildContext context, {
    required String kind,
    required bool shader,
  }) {
    final guard = _filesGuard();
    if (guard != null) return guard;
    final packs = shader
        ? (_files?.shaderPacks ?? const <PackVm>[])
        : (_files?.resourcePacks ?? const <PackVm>[]);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: tr(shader ? '{count} Shaders' : '{count} Resource Packs', {
            'count': packs.length,
          }),
          actions: [
            Button(
              onPressed: _busy('importPacks:$kind')
                  ? null
                  : () => _importPacks(kind),
              child: Text(
                _busy('importPacks:$kind')
                    ? tr('Importing…')
                    : shader
                    ? tr('Import shaders')
                    : tr('Import resource packs'),
              ),
            ),
            Button(
              onPressed: () =>
                  widget.controller.openInstanceDir(widget.instanceId),
              child: Text(tr('Open folder')),
            ),
          ],
        ),
        Expanded(
          child: packs.isEmpty
              ? EmptyState(
                  icon: shader ? Symbols.wb_sunny : Symbols.photo_library,
                  title: tr(shader ? 'No Shaders' : 'No Resource Packs'),
                  message: tr('Import zip files to use them.'),
                )
              : ListView.separated(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 20),
                  itemCount: packs.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 4),
                  itemBuilder: (context, index) {
                    final pack = packs[index];
                    return _FileRow(
                      icon: shader ? Symbols.wb_sunny : Symbols.photo_library,
                      imagePath: pack.iconPath,
                      title: pack.name,
                      subtitle:
                          '${formatBytes(pack.size)}${pack.description.isEmpty ? '' : ' · ${pack.description}'}',
                      trailing: [
                        IconButton(
                          onPressed: () async {
                            await widget.controller.deletePack(
                              widget.instanceId,
                              kind,
                              pack.fileName,
                            );
                            await _reloadFiles();
                          },
                          icon: const Icon(Symbols.delete_outline, size: 15),
                        ),
                      ],
                    );
                  },
                ),
        ),
      ],
    );
  }

  Future<void> _importPacks(String kind) async {
    final group = XTypeGroup(
      label: tr('Content pack'),
      extensions: const ['zip', 'jar', 'mcpack'],
    );
    final selections = await openFiles(acceptedTypeGroups: [group]);
    if (selections.isEmpty) return;
    await _runBusy('importPacks:$kind', () async {
      final count = await widget.controller.importPacks(
        widget.instanceId,
        kind,
        selections.map((file) => file.path).toList(),
      );
      if (!mounted) return;
      showToast(context, tr('Imported {count} files', {'count': count}));
      await _reloadFiles();
    });
  }

  Widget _buildWorlds(BuildContext context) {
    final guard = _filesGuard();
    if (guard != null) return guard;
    final worlds = _files?.worlds ?? const <WorldVm>[];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: tr('{count} worlds', {'count': worlds.length}),
          actions: [
            Button(
              onPressed: _busy('importWorlds') ? null : _importWorlds,
              child: Text(
                _busy('importWorlds') ? tr('Importing…') : tr('Import world'),
              ),
            ),
            Button(
              onPressed: () =>
                  widget.controller.openInstanceDir(widget.instanceId),
              child: Text(tr('Open saves folder')),
            ),
          ],
        ),
        Expanded(
          child: worlds.isEmpty
              ? EmptyState(
                  icon: Symbols.public_off,
                  title: tr('No worlds yet'),
                  message: tr('Worlds created in game appear here.'),
                )
              : ListView.separated(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 20),
                  itemCount: worlds.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 4),
                  itemBuilder: (context, index) {
                    final world = worlds[index];
                    return _FileRow(
                      icon: Symbols.public,
                      imagePath: world.iconPath,
                      title: world.name,
                      subtitle:
                          '${formatBytes(world.size)} · ${formatRelativeTime(world.lastModified)}',
                      trailing: [
                        IconButton(
                          onPressed: () async {
                            final path = await widget.controller.backupWorld(
                              widget.instanceId,
                              world.folder,
                            );
                            if (context.mounted) {
                              showToast(
                                context,
                                tr('Backed up to {path}', {'path': path}),
                              );
                            }
                          },
                          icon: const Icon(Symbols.archive, size: 15),
                        ),
                        IconButton(
                          onPressed: () async {
                            final confirmed = await confirmDialog(
                              context,
                              title: tr('Delete world'),
                              message: tr(
                                'World files will be permanently deleted.',
                              ),
                              confirmLabel: tr('Delete'),
                              destructive: true,
                            );
                            if (confirmed) {
                              await widget.controller.deleteWorld(
                                widget.instanceId,
                                world.folder,
                              );
                              await _reloadFiles();
                            }
                          },
                          icon: const Icon(Symbols.delete_outline, size: 15),
                        ),
                      ],
                    );
                  },
                ),
        ),
      ],
    );
  }

  Future<void> _importWorlds() async {
    final group = XTypeGroup(
      label: tr('World archive'),
      extensions: const ['zip'],
    );
    final selections = await openFiles(acceptedTypeGroups: [group]);
    if (selections.isEmpty) return;
    await _runBusy('importWorlds', () async {
      final count = await widget.controller.importWorlds(
        widget.instanceId,
        selections.map((file) => file.path).toList(),
      );
      if (!mounted) return;
      showToast(context, tr('Imported {count} worlds', {'count': count}));
      await _reloadFiles();
    });
  }

  Widget _buildScreenshots(BuildContext context, InstanceDetailVm detail) {
    final guard = _filesGuard();
    if (guard != null) return guard;
    final shots = _files?.screenshots ?? const <ScreenshotVm>[];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: tr('{count} screenshots', {'count': shots.length}),
          actions: [
            Button(
              onPressed: () =>
                  widget.controller.openPath('${detail.gameDir}/screenshots'),
              child: Text(tr('Open screenshots folder')),
            ),
          ],
        ),
        Expanded(
          child: shots.isEmpty
              ? EmptyState(
                  icon: Symbols.photo_camera,
                  title: tr('No screenshots yet'),
                  message: tr('Screenshots taken with F2 appear here.'),
                )
              : GridView.builder(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 20),
                  gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                    maxCrossAxisExtent: 260,
                    mainAxisExtent: 170,
                    crossAxisSpacing: 8,
                    mainAxisSpacing: 8,
                  ),
                  itemCount: shots.length,
                  itemBuilder: (context, index) {
                    final shot = shots[index];
                    return GestureDetector(
                      onTap: () => widget.controller.openPath(shot.path),
                      child: ClipRRect(
                        borderRadius: BorderRadius.circular(4),
                        child: Stack(
                          fit: StackFit.expand,
                          children: [
                            Image.file(
                              File(shot.path),
                              fit: BoxFit.cover,
                              cacheWidth: 560,
                              errorBuilder: (_, __, ___) => const ColoredBox(
                                color: Color(0xFF3A3A3A),
                                child: Icon(Symbols.broken_image),
                              ),
                            ),
                            Positioned(
                              right: 2,
                              top: 2,
                              child: IconButton(
                                onPressed: () async {
                                  await widget.controller.deleteScreenshot(
                                    widget.instanceId,
                                    shot.fileName,
                                  );
                                  await _reloadFiles();
                                },
                                icon: const Icon(
                                  Symbols.delete_outline,
                                  size: 14,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }

  Widget _buildLogs(BuildContext context, InstanceDetailVm detail) {
    return AnimatedBuilder(
      animation: widget.controller.logsListenable,
      builder: (context, _) {
        final lines =
            widget.controller.logs[widget.instanceId] ?? const <String>[];
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _SectionToolbar(
              title: tr('{count} log lines', {'count': lines.length}),
              actions: [
                Button(
                  onPressed: () =>
                      widget.controller.loadLogs(widget.instanceId),
                  child: Text(tr('Refresh')),
                ),
                Button(
                  onPressed: detail.logPath.isEmpty
                      ? null
                      : () => widget.controller.openPath(detail.logPath),
                  child: Text(tr('Open file')),
                ),
                Button(
                  onPressed: _busy('uploadLog')
                      ? null
                      : () => _runBusy('uploadLog', () async {
                          final url = await widget.controller.uploadLog(
                            widget.instanceId,
                          );
                          if (context.mounted) {
                            showToast(
                              context,
                              tr('Log uploaded: {url}', {'url': url}),
                            );
                          }
                        }),
                  child: Text(
                    _busy('uploadLog') ? tr('Uploading…') : tr('Upload log'),
                  ),
                ),
                IconButton(
                  onPressed: () =>
                      widget.controller.clearLogs(widget.instanceId),
                  icon: const Icon(Symbols.delete_sweep, size: 15),
                ),
              ],
            ),
            Expanded(
              child: Container(
                margin: const EdgeInsets.fromLTRB(16, 0, 16, 16),
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: const Color(0xFF1E1E1E),
                  borderRadius: BorderRadius.circular(4),
                ),
                child: lines.isEmpty
                    ? Center(
                        child: Text(
                          tr('No logs'),
                          style: const TextStyle(color: Color(0xFFAAAAAA)),
                        ),
                      )
                    : ListView.builder(
                        itemCount: lines.length,
                        itemBuilder: (context, index) {
                          final line = lines[index];
                          final lower = line.toLowerCase();
                          final color =
                              lower.contains('error') ||
                                  lower.contains('exception')
                              ? const Color(0xFFFF7B72)
                              : lower.contains('warn')
                              ? const Color(0xFFE3B341)
                              : const Color(0xFFD4D4D4);
                          return SelectableText(
                            line,
                            style: TextStyle(
                              fontFamily: 'monospace',
                              fontSize: 11.5,
                              height: 1.45,
                              color: color,
                            ),
                          );
                        },
                      ),
              ),
            ),
          ],
        );
      },
    );
  }

  Widget _buildNetwork(BuildContext context) {
    return _ServerPingPanel(
      controller: widget.controller,
      initialHost: _server,
    );
  }
}

class _SectionToolbar extends StatelessWidget {
  const _SectionToolbar({required this.title, required this.actions});

  final String title;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 10, 16, 8),
      child: Row(
        children: [
          Flexible(
            child: Text(
              title,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: theme.typography.caption?.copyWith(
                fontWeight: FontWeight.w600,
                color: theme.resources.textFillColorSecondary,
              ),
            ),
          ),
          const SizedBox(width: 10),
          Flexible(
            child: Wrap(
              alignment: WrapAlignment.end,
              crossAxisAlignment: WrapCrossAlignment.center,
              spacing: 6,
              runSpacing: 6,
              children: actions,
            ),
          ),
        ],
      ),
    );
  }
}

class _FileRow extends StatelessWidget {
  const _FileRow({
    required this.icon,
    required this.title,
    required this.subtitle,
    required this.trailing,
    this.imagePath,
  });

  final IconData icon;
  final String title;
  final String subtitle;
  final List<Widget> trailing;
  final String? imagePath;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final cacheSize = (34 * MediaQuery.devicePixelRatioOf(context)).round();
    return Card(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      child: Row(
        children: [
          ClipRRect(
            borderRadius: BorderRadius.circular(4),
            child: SizedBox(
              width: 34,
              height: 34,
              child: imagePath == null
                  ? ColoredBox(
                      color: theme.resources.subtleFillColorSecondary,
                      child: Icon(
                        icon,
                        size: 18,
                        color: theme.resources.textFillColorSecondary,
                      ),
                    )
                  : Image.file(
                      File(imagePath!),
                      fit: BoxFit.cover,
                      cacheWidth: cacheSize,
                      cacheHeight: cacheSize,
                      errorBuilder: (_, __, ___) => ColoredBox(
                        color: theme.resources.subtleFillColorSecondary,
                        child: Icon(
                          icon,
                          size: 18,
                          color: theme.resources.textFillColorSecondary,
                        ),
                      ),
                    ),
            ),
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: theme.typography.body?.copyWith(fontSize: 12.5),
                ),
                Text(
                  subtitle,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: theme.typography.caption?.copyWith(
                    fontSize: 10.5,
                    color: theme.resources.textFillColorTertiary,
                  ),
                ),
              ],
            ),
          ),
          ...trailing,
        ],
      ),
    );
  }
}

class _FieldRow extends StatelessWidget {
  const _FieldRow({required this.label, required this.child});

  final String label;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 150,
            child: Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Text(
                label,
                style: theme.typography.caption?.copyWith(
                  color: theme.resources.textFillColorSecondary,
                ),
              ),
            ),
          ),
          Expanded(child: child),
        ],
      ),
    );
  }
}

class _InstanceAvatar extends StatelessWidget {
  const _InstanceAvatar({required this.instance, this.size = 44});

  final InstanceVm instance;
  final double size;

  @override
  Widget build(BuildContext context) {
    final icon = instance.icon;
    final cacheSize = (size * MediaQuery.devicePixelRatioOf(context)).round();
    return ClipRRect(
      borderRadius: BorderRadius.circular(6),
      child: SizedBox(
        width: size,
        height: size,
        child: icon == null
            ? BrandIcon('minecraft', size: size)
            : Image.file(
                File(icon),
                fit: BoxFit.cover,
                cacheWidth: cacheSize,
                cacheHeight: cacheSize,
                errorBuilder: (_, __, ___) =>
                    BrandIcon('minecraft', size: size),
              ),
      ),
    );
  }
}

class _Tag extends StatelessWidget {
  const _Tag(this.label, {this.color});

  final String label;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final tint = color ?? theme.resources.textFillColorSecondary;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(3),
      ),
      child: Text(label, style: TextStyle(fontSize: 9.5, color: tint)),
    );
  }
}

class _ServerPingPanel extends StatefulWidget {
  const _ServerPingPanel({required this.controller, required this.initialHost});

  final AppController controller;
  final TextEditingController initialHost;

  @override
  State<_ServerPingPanel> createState() => _ServerPingPanelState();
}

class _ServerPingPanelState extends State<_ServerPingPanel> {
  late final TextEditingController _host = TextEditingController(
    text: widget.initialHost.text,
  );
  bool _loading = false;
  ServerStatusVm? _status;
  String? _error;

  @override
  void dispose() {
    _host.dispose();
    super.dispose();
  }

  Future<void> _ping() async {
    final raw = _host.text.trim();
    if (raw.isEmpty) {
      setState(() => _error = tr('Enter a server address'));
      return;
    }
    final parts = raw.split(':');
    final host = parts.first;
    final port = parts.length > 1 ? (int.tryParse(parts[1]) ?? 25565) : 25565;
    setState(() {
      _loading = true;
      _error = null;
      _status = null;
    });
    try {
      final status = await widget.controller.pingServer(host, port);
      if (mounted) setState(() => _status = status);
    } catch (exception) {
      if (mounted) setState(() => _error = exception.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return SingleChildScrollView(
      padding: const EdgeInsets.all(22),
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 620),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                tr('Server status'),
                style: theme.typography.bodyStrong?.copyWith(
                  fontWeight: FontWeight.w600,
                ),
              ),
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: TextBox(
                      controller: _host,
                      placeholder: 'mc.example.com:25565',
                      onSubmitted: (_) => _ping(),
                    ),
                  ),
                  const SizedBox(width: 8),
                  SizedBox(
                    width: 150,
                    height: 32,
                    child: FilledButton(
                      onPressed: _loading ? null : _ping,
                      child: _loading
                          ? const SizedBox(
                              width: 12,
                              height: 12,
                              child: ProgressRing(strokeWidth: 2),
                            )
                          : Text(tr('Test connection')),
                    ),
                  ),
                ],
              ),
              if (_error != null) ...[
                const SizedBox(height: 12),
                ErrorBanner(message: _error!),
              ],
              if (_status != null) ...[
                const SizedBox(height: 14),
                Card(
                  padding: const EdgeInsets.all(14),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          _Tag(
                            _status!.online ? tr('Online') : tr('Offline'),
                            color: _status!.online
                                ? Colors.green.normal
                                : Colors.red.normal,
                          ),
                          const SizedBox(width: 8),
                          _Tag(
                            tr('{players}/{maxPlayers} players', {
                              'players': _status!.players,
                              'maxPlayers': _status!.maxPlayers,
                            }),
                          ),
                          const SizedBox(width: 8),
                          if (_status!.version.isNotEmpty)
                            _Tag(_status!.version),
                          const SizedBox(width: 8),
                          _Tag('${_status!.latencyMs} ms'),
                        ],
                      ),
                      if (_status!.motd.isNotEmpty) ...[
                        const SizedBox(height: 8),
                        Text(
                          _status!.motd,
                          style: theme.typography.caption?.copyWith(
                            color: theme.resources.textFillColorSecondary,
                            height: 1.5,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _UpdatesDialog extends StatefulWidget {
  const _UpdatesDialog({
    required this.controller,
    required this.instanceId,
    required this.updates,
    required this.onApplied,
  });

  final AppController controller;
  final String instanceId;
  final List<ModUpdateVm> updates;
  final Future<void> Function() onApplied;

  @override
  State<_UpdatesDialog> createState() => _UpdatesDialogState();
}

class _UpdatesDialogState extends State<_UpdatesDialog> {
  late final List<ModUpdateVm> _updates = [...widget.updates];
  final Set<String> _applying = {};

  int _step = 1;
  ModUpdateVm? _pendingUpdate;
  List<DependencyGroupVm> _dependencyGroups = const [];
  bool _loadingDependencies = false;
  String? _dependencyError;
  bool _hasMissingPrereqs = false;
  bool _prereqInstalling = false;

  Future<void> _apply(ModUpdateVm update) async {
    if (update.requiredDependencyCount == 0) {
      await _applyNow(update);
      return;
    }
    setState(() => _applying.add(update.fileName));
    try {
      final groups = await widget.controller.checkDependencies(
        widget.instanceId,
        update.dependencies,
        source: 'modrinth',
      );
      if (!mounted) return;
      if (groups.any((group) => group.dependency.needsAttention)) {
        setState(() {
          _step = 2;
          _pendingUpdate = update;
          _loadingDependencies = false;
          _dependencyError = null;
          _dependencyGroups = groups;
          _hasMissingPrereqs = true;
          _prereqInstalling = false;
        });
      } else {
        await _applyNow(update);
      }
    } catch (exception) {
      if (mounted) {
        showToast(
          context,
          tr('Could not check prerequisites: {error}', {'error': exception}),
          error: true,
        );
        await _applyNow(update);
      }
    } finally {
      if (mounted) setState(() => _applying.remove(update.fileName));
    }
  }

  Future<void> _applyNow(ModUpdateVm update) async {
    setState(() => _applying.add(update.fileName));
    try {
      await widget.controller.applyModUpdate(widget.instanceId, update);
      if (!mounted) return;
      setState(() {
        _updates.removeWhere((item) => item.fileName == update.fileName);
        _step = 1;
        _pendingUpdate = null;
        _dependencyGroups = const [];
        _hasMissingPrereqs = false;
      });
      await widget.onApplied();
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _applying.remove(update.fileName));
    }
  }

  void _backToUpdates() {
    setState(() {
      _step = 1;
      _pendingUpdate = null;
      _dependencyGroups = const [];
      _dependencyError = null;
      _loadingDependencies = false;
      _hasMissingPrereqs = false;
      _prereqInstalling = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final stepTwo = _step == 2;
    return ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 700, maxHeight: 620),
      title: Text(
        stepTwo
            ? tr('Prerequisites')
            : tr('{count} mods can be updated', {'count': _updates.length}),
      ),
      content: SizedBox(
        width: double.infinity,
        height: 380,
        child: stepTwo
            ? _buildPrerequisiteStep(context)
            : _buildUpdates(context),
      ),
      actions: stepTwo
          ? _buildPrerequisiteActions()
          : [
              Button(
                onPressed: () => Navigator.pop(context),
                child: Text(tr('Close')),
              ),
            ],
    );
  }

  Widget _buildUpdates(BuildContext context) {
    if (_updates.isEmpty) {
      return Center(child: Text(tr('All mods are up to date')));
    }
    return ListView.separated(
      itemCount: _updates.length,
      separatorBuilder: (_, _) => const SizedBox(height: 4),
      itemBuilder: (context, index) {
        final update = _updates[index];
        final applying = _applying.contains(update.fileName);
        return Card(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(update.name),
                    Text(
                      tr('{current} → {latest}', {
                        'current': update.currentVersion,
                        'latest': update.latestVersion,
                      }),
                      style: FluentTheme.of(context).typography.caption
                          ?.copyWith(
                            color: FluentTheme.of(context)
                                .resources
                                .textFillColorSecondary,
                          ),
                    ),
                    if (update.requiredDependencyCount > 0)
                      Text(
                        tr(
                          update.requiredDependencyCount == 1
                              ? '{count} prerequisite'
                              : '{count} prerequisites',
                          {'count': update.requiredDependencyCount},
                        ),
                        style: FluentTheme.of(context).typography.caption
                            ?.copyWith(
                              color: Colors.orange.normal,
                              fontSize: 11,
                            ),
                      ),
                  ],
                ),
              ),
              SizedBox(
                width: 76,
                height: 30,
                child: FilledButton(
                  onPressed: applying ? null : () => _apply(update),
                  child: applying
                      ? const SizedBox(
                          width: 12,
                          height: 12,
                          child: ProgressRing(strokeWidth: 2),
                        )
                      : Text(tr('Update')),
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildPrerequisiteStep(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          tr('Step 2 of 2 · Prerequisites for {name} {version}', {
            'name': _pendingUpdate?.name ?? '',
            'version': _pendingUpdate?.latestVersion ?? '',
          }),
          style: theme.typography.caption?.copyWith(
            color: theme.resources.textFillColorSecondary,
          ),
        ),
        const SizedBox(height: 6),
        Text(
          tr(
            'This update adds or changes prerequisites. Choose a version for '
            'each one and install the missing ones below.',
          ),
          style: theme.typography.caption?.copyWith(
            color: theme.resources.textFillColorTertiary,
            height: 1.4,
          ),
        ),
        const SizedBox(height: 10),
        Expanded(
          child: _loadingDependencies
              ? const Center(child: ProgressRing())
              : _dependencyError != null
              ? Center(child: ErrorBanner(message: _dependencyError!))
              : DependencyEditor(
                  controller: widget.controller,
                  instanceId: widget.instanceId,
                  groups: _dependencyGroups,
                  onMissingChanged: (value) {
                    if (value != _hasMissingPrereqs) {
                      setState(() => _hasMissingPrereqs = value);
                    }
                  },
                  onBusyChanged: (value) {
                    if (value != _prereqInstalling) {
                      setState(() => _prereqInstalling = value);
                    }
                  },
                ),
        ),
      ],
    );
  }

  List<Widget> _buildPrerequisiteActions() {
    final update = _pendingUpdate;
    final busy =
        _loadingDependencies ||
        _prereqInstalling ||
        (update != null && _applying.contains(update.fileName));
    return [
      Button(onPressed: () => Navigator.pop(context), child: Text(tr('Close'))),
      Button(onPressed: busy ? null : _backToUpdates, child: Text(tr('Back'))),
      FilledButton(
        onPressed: busy || update == null ? null : () => _applyNow(update),
        child: update != null && _applying.contains(update.fileName)
            ? const SizedBox(
                width: 12,
                height: 12,
                child: ProgressRing(strokeWidth: 2),
              )
            : Text(_hasMissingPrereqs ? tr('Update anyway') : tr('Update')),
      ),
    ];
  }
}

class _VersionChoice {
  const _VersionChoice({
    required this.version,
    required this.loaderKind,
    required this.loaderBuild,
  });

  final String version;
  final String loaderKind;
  final String loaderBuild;
}

class _VersionDialog extends StatefulWidget {
  const _VersionDialog({
    required this.controller,
    required this.currentVersion,
    required this.currentLoader,
    required this.currentBuild,
  });

  final AppController controller;
  final String currentVersion;
  final String currentLoader;
  final String currentBuild;

  @override
  State<_VersionDialog> createState() => _VersionDialogState();
}

class _VersionDialogState extends State<_VersionDialog> {
  static const _loaders = <(String, String)>[
    ('', 'Vanilla'),
    ('fabric', 'Fabric'),
    ('quilt', 'Quilt'),
    ('forge', 'Forge'),
    ('neoforge', 'NeoForge'),
    ('legacyfabric', 'Legacy Fabric'),
  ];

  List<VersionVm> _versions = const [];
  List<LoaderBuildVm> _builds = const [];
  String? _version;
  late String _loader = widget.currentLoader;
  String _build = '';
  bool _loading = true;
  bool _loadingBuilds = false;
  int _buildRequest = 0;

  @override
  void initState() {
    super.initState();
    _version = widget.currentVersion;
    _load();
  }

  Future<void> _load() async {
    try {
      final versions = await widget.controller.versions(
        snapshots: widget.controller.settings.showSnapshots,
        old: widget.controller.settings.showOldVersions,
      );
      if (!mounted) return;
      setState(() {
        _versions = versions;
        if (!versions.any((item) => item.id == _version)) {
          _version = versions.firstOrNull?.id;
        }
        _loading = false;
      });
      await _loadBuilds(initial: widget.currentBuild);
    } catch (exception) {
      if (mounted) {
        setState(() => _loading = false);
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  Future<void> _loadBuilds({String? initial}) async {
    final request = ++_buildRequest;
    final version = _version;
    if (version == null || _loader.isEmpty) {
      setState(() {
        _builds = const [];
        _build = '';
        _loadingBuilds = false;
      });
      return;
    }
    setState(() {
      _loadingBuilds = true;
      _builds = const [];
      _build = '';
    });
    try {
      final builds = await widget.controller.loaderBuilds(_loader, version);
      if (!mounted || request != _buildRequest) return;
      setState(() {
        _builds = builds;
        _loadingBuilds = false;
        _build = builds.any((item) => item.version == initial)
            ? initial!
            : (builds.firstOrNull?.version ?? '');
      });
    } catch (_) {
      if (!mounted || request != _buildRequest) return;
      setState(() {
        _loadingBuilds = false;
        _builds = const [];
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final ready =
        !_loading &&
        !_loadingBuilds &&
        _version != null &&
        (_loader.isEmpty || _build.isNotEmpty);
    return ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 520),
      title: Text(tr('Change game version')),
      content: SizedBox(
        width: double.infinity,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Row(
              children: [
                SizedBox(width: 80, child: Text(tr('Game version'))),
                Expanded(
                  child: ComboBox<String>(
                    value: _version,
                    isExpanded: true,
                    items: [
                      for (final version in _versions)
                        ComboBoxItem(
                          value: version.id,
                          child: Text(version.id),
                        ),
                    ],
                    onChanged: _loading
                        ? null
                        : (value) {
                            setState(() => _version = value);
                            _loadBuilds();
                          },
                  ),
                ),
              ],
            ),
            const SizedBox(height: 10),
            Row(
              children: [
                SizedBox(width: 80, child: Text(tr('Loader'))),
                Expanded(
                  child: ComboBox<String>(
                    value: _loader,
                    isExpanded: true,
                    items: [
                      for (final loader in _loaders)
                        ComboBoxItem(
                          value: loader.$1,
                          child: Text(tr(loader.$2)),
                        ),
                    ],
                    onChanged: (value) {
                      setState(() => _loader = value ?? '');
                      _loadBuilds();
                    },
                  ),
                ),
              ],
            ),
            if (_loader.isNotEmpty) ...[
              const SizedBox(height: 10),
              Row(
                children: [
                  SizedBox(width: 80, child: Text(tr('Loader version'))),
                  Expanded(
                    child: _loadingBuilds
                        ? const SizedBox(height: 28, child: ProgressBar())
                        : ComboBox<String>(
                            value: _build.isEmpty ? null : _build,
                            isExpanded: true,
                            items: [
                              for (final build in _builds)
                                ComboBoxItem(
                                  value: build.version,
                                  child: Text(build.version),
                                ),
                            ],
                            onChanged: (value) =>
                                setState(() => _build = value ?? ''),
                          ),
                  ),
                ],
              ),
              if (!_loadingBuilds && _builds.isEmpty)
                Padding(
                  padding: const EdgeInsets.only(top: 6, left: 80),
                  child: Text(
                    tr('No builds found for this loader and game version.'),
                    style: FluentTheme.of(context).typography.caption
                        ?.copyWith(color: Colors.red.normal),
                  ),
                ),
            ],
          ],
        ),
      ),
      actions: [
        Button(
          onPressed: () => Navigator.pop(context),
          child: Text(tr('Cancel')),
        ),
        FilledButton(
          onPressed: ready
              ? () {
                  Navigator.pop(
                    context,
                    _VersionChoice(
                      version: _version!,
                      loaderKind: _loader,
                      loaderBuild: _build,
                    ),
                  );
                }
              : null,
          child: Text(
            _loadingBuilds ? tr('Loading versions…') : tr('Apply and install'),
          ),
        ),
      ],
    );
  }
}
