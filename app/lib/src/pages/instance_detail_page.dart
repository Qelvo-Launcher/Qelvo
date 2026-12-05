import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
import '../rust/api/types.dart' as rt;
import '../ui/brand_icons.dart';
import '../ui/widgets.dart';

enum _Section { settings, mods, resourcePacks, shaders, worlds, screenshots, logs, network }

class InstanceDetailPage extends StatefulWidget {
  const InstanceDetailPage({
    super.key,
    required this.controller,
    required this.instanceId,
    required this.initialName,
  });

  final AppController controller;
  final String instanceId;
  final String initialName;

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
  Timer? _saveTimer;
  String? _error;
  _Section _section = _Section.settings;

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
      if (files) {
        final instanceFiles = await widget.controller.instanceFiles(
          widget.instanceId,
        );
        if (!mounted) return;
        setState(() => _files = instanceFiles);
        await widget.controller.loadLogs(widget.instanceId);
      }
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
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
    const group = XTypeGroup(
      label: 'Instance icon',
      extensions: ['png', 'jpg', 'jpeg', 'webp'],
    );
    final file = await openFile(acceptedTypeGroups: const [group]);
    if (file == null || !mounted) return;
    try {
      await widget.controller.setInstanceIcon(widget.instanceId, file.path);
      if (!mounted) return;
      showToast(context, 'Instance icon updated');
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
    try {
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
      showToast(context, 'Installing the new game version and loader');
      await _load(files: false);
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  Future<void> _export() async {
    final location = await getSaveLocation(
      suggestedName:
          '${_detail?.instance.name ?? widget.initialName}.mrpack',
      acceptedTypeGroups: const [
        XTypeGroup(label: 'Modrinth modpack', extensions: ['mrpack']),
      ],
    );
    if (location == null || !mounted) return;
    try {
      await widget.controller.exportModpack(widget.instanceId, location.path);
      if (mounted) showToast(context, 'Exporting modpack…');
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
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
          title: 'Failed to load',
          message: _error!,
          action: FilledButton(
            onPressed: _load,
            child: const Text('Retry'),
          ),
        ),
      );
    }
    final detail = _detail!;
    final instance = detail.instance;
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
                    message: 'Change icon',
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
                            'Minecraft ${instance.version}',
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
                            _Tag('Running', color: Colors.green.normal),
                        ],
                      ),
                    ],
                  ),
                ),
                DropDownButton(
                  buttonBuilder: (context, open) => IconButton(
                    onPressed: open,
                    icon: const Icon(Symbols.more_horiz, size: 17),
                  ),
                  items: [
                    MenuFlyoutItem(
                      text: const Text('Change game version'),
                      onPressed: _changeVersion,
                    ),
                    MenuFlyoutItem(
                      text: const Text('Export modpack'),
                      onPressed: _export,
                    ),
                    MenuFlyoutItem(
                      text: const Text('Open game directory'),
                      onPressed: () => widget.controller.openInstanceDir(
                        widget.instanceId,
                      ),
                    ),
                    MenuFlyoutItem(
                      text: const Text('Verify game files'),
                      onPressed: () =>
                          widget.controller.repairInstance(widget.instanceId),
                    ),
                  ],
                ),
                const SizedBox(width: 8),
                SizedBox(
                  height: 34,
                  child: FilledButton(
                    onPressed: () => instance.running
                        ? widget.controller.stop(instance.id)
                        : widget.controller.launch(instance.id),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          instance.running
                              ? Symbols.stop_circle
                              : Symbols.play_arrow,
                          size: 15,
                        ),
                        const SizedBox(width: 6),
                        Text(instance.running ? 'Stop game' : 'Launch game'),
                      ],
                    ),
                  ),
                ),
              ],
            ),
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
            child: Row(
              children: [
                for (final entry in const [
                  (_Section.settings, 'Settings', Symbols.tune),
                  (_Section.mods, 'Mods', Symbols.extension),
                  (_Section.resourcePacks, 'Resource Packs', Symbols.photo_library),
                  (_Section.shaders, 'Shaders', Symbols.wb_sunny),
                  (_Section.worlds, 'Worlds', Symbols.public),
                  (_Section.screenshots, 'Screenshots', Symbols.photo_camera),
                  (_Section.logs, 'Logs', Symbols.terminal),
                  (_Section.network, 'Server', Symbols.dns),
                ])
                  Padding(
                    padding: const EdgeInsets.only(right: 4),
                    child: ToggleButton(
                      checked: _section == entry.$1,
                      onChanged: (_) => setState(() => _section = entry.$1),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(entry.$3, size: 13),
                          const SizedBox(width: 5),
                          Text(entry.$2),
                        ],
                      ),
                    ),
                  ),
              ],
            ),
          ),
          Expanded(child: _buildSection(context, detail)),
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
                    'Instance Settings',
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
                        ? 'Saving…'
                        : _saved
                        ? 'Saved'
                        : 'Changes are saved automatically',
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorSecondary,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              _FieldRow(
                label: 'Instance name',
                child: TextBox(controller: _name, onChanged: (_) => _scheduleSave()),
              ),
              _FieldRow(
                label: 'Join server automatically',
                child: TextBox(
                  controller: _server,
                  onChanged: (_) => _scheduleSave(),
                  placeholder: 'Optional, e.g. mc.example.com',
                ),
              ),
              _FieldRow(
                label: 'Max memory',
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
                label: 'Java runtime',
                child: ComboBox<String?>(
                  value: _javaPath,
                  isExpanded: true,
                  placeholder: const Text('Automatic'),
                  items: [
                    const ComboBoxItem(value: null, child: Text('Automatic')),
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
                    _scheduleSave();
                  },
                ),
              ),
              _FieldRow(
                label: 'Window size',
                child: Row(
                  children: [
                    SizedBox(
                      width: 120,
                      child: TextBox(
                        controller: _width,
                        onChanged: (_) => _scheduleSave(),
                        placeholder: 'Width',
                      ),
                    ),
                    const SizedBox(width: 8),
                    SizedBox(
                      width: 120,
                      child: TextBox(
                        controller: _height,
                        onChanged: (_) => _scheduleSave(),
                        placeholder: 'Height',
                      ),
                    ),
                    const SizedBox(width: 16),
                    ToggleSwitch(
                      checked: _fullscreen,
                      onChanged: (value) {
                        setState(() => _fullscreen = value);
                        _scheduleSave();
                      },
                      content: const Text('Fullscreen'),
                    ),
                  ],
                ),
              ),
              _FieldRow(
                label: 'JVM arguments',
                child: TextBox(
                  controller: _jvmArgs,
                  onChanged: (_) => _scheduleSave(),
                  maxLines: 3,
                  placeholder: '-XX:+UseG1GC',
                ),
              ),
              _FieldRow(
                label: 'Game arguments',
                child: TextBox(
                  controller: _gameArgs,
                  onChanged: (_) => _scheduleSave(),
                  maxLines: 2,
                  placeholder: 'Additional game arguments',
                ),
              ),
              _FieldRow(
                label: 'Notes',
                child: TextBox(controller: _notes, maxLines: 3),
              ),
              const SizedBox(height: 8),
              Text(
                'Game directory: ${detail.gameDir}',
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
    final mods = _files?.mods ?? const <ModVm>[];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: '${mods.length} mods',
          actions: [
            Button(
              onPressed: () => _importMods(),
              child: const Text('Import mods'),
            ),
            Button(
              onPressed: () => _checkUpdates(),
              child: const Text('Check updates'),
            ),
          ],
        ),
        Expanded(
          child: mods.isEmpty
              ? const EmptyState(
                  icon: Symbols.extension_off,
                  title: 'No mods installed',
                  message: 'Import .jar files or install from Downloads.',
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
                          '${mod.version.isEmpty ? 'Unknown version' : mod.version} · ${formatBytes(mod.size)}',
                      trailing: [
                        ToggleSwitch(
                          checked: mod.enabled,
                          onChanged: (value) async {
                            await widget.controller.setModEnabled(
                              widget.instanceId,
                              mod.fileName,
                              value,
                            );
                            await _load(files: true);
                          },
                        ),
                        IconButton(
                          onPressed: () async {
                            await widget.controller.deleteMod(
                              widget.instanceId,
                              mod.fileName,
                            );
                            await _load(files: true);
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
    const group = XTypeGroup(label: 'Mod', extensions: ['jar']);
    final selections = await openFiles(acceptedTypeGroups: const [group]);
    if (selections.isEmpty) return;
    try {
      final count = await widget.controller.importMods(
        widget.instanceId,
        selections.map((file) => file.path).toList(),
      );
      if (!mounted) return;
      showToast(context, 'Imported $count mods');
      await _load(files: true);
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  Future<void> _checkUpdates() async {
    try {
      final updates = await widget.controller.checkModUpdates(widget.instanceId);
      if (!mounted) return;
      if (updates.isEmpty) {
        showToast(context, 'All mods are up to date');
        return;
      }
      await showDialog<void>(
        context: context,
        builder: (context) => _UpdatesDialog(
          controller: widget.controller,
          instanceId: widget.instanceId,
          updates: updates,
          onApplied: () => _load(files: true),
        ),
      );
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  Widget _buildPacks(
    BuildContext context, {
    required String kind,
    required bool shader,
  }) {
    final packs = shader
        ? (_files?.shaderPacks ?? const <PackVm>[])
        : (_files?.resourcePacks ?? const <PackVm>[]);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: '${packs.length} ${shader ? 'Shaders' : 'Resource Packs'}',
          actions: [
            Button(
              onPressed: () => _importPacks(kind),
              child: Text(shader ? 'Import shaders' : 'Import resource packs'),
            ),
            Button(
              onPressed: () => widget.controller.openInstanceDir(
                widget.instanceId,
              ),
              child: const Text('Open folder'),
            ),
          ],
        ),
        Expanded(
          child: packs.isEmpty
              ? EmptyState(
                  icon: shader ? Symbols.wb_sunny : Symbols.photo_library,
                  title: 'No ${shader ? 'Shaders' : 'Resource Packs'}',
                  message: 'Import zip files to use them.',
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
                            await _load(files: true);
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
    const group = XTypeGroup(
      label: 'Content pack',
      extensions: ['zip', 'jar', 'mcpack'],
    );
    final selections = await openFiles(acceptedTypeGroups: const [group]);
    if (selections.isEmpty) return;
    try {
      final count = await widget.controller.importPacks(
        widget.instanceId,
        kind,
        selections.map((file) => file.path).toList(),
      );
      if (!mounted) return;
      showToast(context, 'Imported $count files');
      await _load(files: true);
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  Widget _buildWorlds(BuildContext context) {
    final worlds = _files?.worlds ?? const <WorldVm>[];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: '${worlds.length} worlds',
          actions: [
            Button(
              onPressed: _importWorlds,
              child: const Text('Import world'),
            ),
            Button(
              onPressed: () => widget.controller.openInstanceDir(
                widget.instanceId,
              ),
              child: const Text('Open saves folder'),
            ),
          ],
        ),
        Expanded(
          child: worlds.isEmpty
              ? const EmptyState(
                  icon: Symbols.public_off,
                  title: 'No worlds yet',
                  message: 'Worlds created in game appear here.',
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
                              showToast(context, 'Backed up to $path');
                            }
                          },
                          icon: const Icon(Symbols.archive, size: 15),
                        ),
                        IconButton(
                          onPressed: () async {
                            final confirmed = await confirmDialog(
                              context,
                              title: 'Delete world',
                              message: 'World files will be permanently deleted.',
                              confirmLabel: 'Delete',
                              destructive: true,
                            );
                            if (confirmed) {
                              await widget.controller.deleteWorld(
                                widget.instanceId,
                                world.folder,
                              );
                              await _load(files: true);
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
    const group = XTypeGroup(label: 'World archive', extensions: ['zip']);
    final selections = await openFiles(acceptedTypeGroups: const [group]);
    if (selections.isEmpty) return;
    try {
      final count = await widget.controller.importWorlds(
        widget.instanceId,
        selections.map((file) => file.path).toList(),
      );
      if (!mounted) return;
      showToast(context, 'Imported $count worlds');
      await _load(files: true);
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  Widget _buildScreenshots(BuildContext context, InstanceDetailVm detail) {
    final shots = _files?.screenshots ?? const <ScreenshotVm>[];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _SectionToolbar(
          title: '${shots.length} screenshots',
          actions: [
            Button(
              onPressed: () => widget.controller.openPath(
                '${detail.gameDir}/screenshots',
              ),
              child: const Text('Open screenshots folder'),
            ),
          ],
        ),
        Expanded(
          child: shots.isEmpty
              ? const EmptyState(
                  icon: Symbols.photo_camera,
                  title: 'No screenshots yet',
                  message: 'Screenshots taken with F2 appear here.',
                )
              : GridView.builder(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 20),
                  gridDelegate:
                      const SliverGridDelegateWithMaxCrossAxisExtent(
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
                                  await _load(files: true);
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
      animation: widget.controller,
      builder: (context, _) {
        final lines =
            widget.controller.logs[widget.instanceId] ?? const <String>[];
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _SectionToolbar(
              title: '${lines.length} log lines',
              actions: [
                Button(
                  onPressed: () =>
                      widget.controller.loadLogs(widget.instanceId),
                  child: const Text('Refresh'),
                ),
                Button(
                  onPressed: detail.logPath.isEmpty
                      ? null
                      : () => widget.controller.openPath(detail.logPath),
                  child: const Text('Open file'),
                ),
                Button(
                  onPressed: () async {
                    try {
                      final url = await widget.controller.uploadLog(
                        widget.instanceId,
                      );
                      if (context.mounted) showToast(context, 'Log uploaded: $url');
                    } catch (exception) {
                      if (context.mounted) {
                        showToast(context, exception.toString(), error: true);
                      }
                    }
                  },
                  child: const Text('Upload log'),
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
                    ? const Center(
                        child: Text(
                          'No logs',
                          style: TextStyle(color: Color(0xFFAAAAAA)),
                        ),
                      )
                    : ListView.builder(
                        itemCount: lines.length,
                        itemBuilder: (context, index) {
                          final line = lines[index];
                          final lower = line.toLowerCase();
                          final color = lower.contains('error') ||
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
    return _ServerPingPanel(controller: widget.controller, initialHost: _server);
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
          Text(
            title,
            style: theme.typography.caption?.copyWith(
              fontWeight: FontWeight.w600,
              color: theme.resources.textFillColorSecondary,
            ),
          ),
          const Spacer(),
          for (final action in actions)
            Padding(
              padding: const EdgeInsets.only(left: 6),
              child: action,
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
      child: Text(
        label,
        style: TextStyle(fontSize: 9.5, color: tint),
      ),
    );
  }
}

class _ServerPingPanel extends StatefulWidget {
  const _ServerPingPanel({
    required this.controller,
    required this.initialHost,
  });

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
      setState(() => _error = 'Enter a server address');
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
                'Server status',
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
                          : const Text('Test connection'),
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
                            _status!.online ? 'Online' : 'Offline',
                            color: _status!.online
                                ? Colors.green.normal
                                : Colors.red.normal,
                          ),
                          const SizedBox(width: 8),
                          _Tag(
                            '${_status!.players}/${_status!.maxPlayers} players',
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

  Future<void> _apply(ModUpdateVm update) async {
    setState(() => _applying.add(update.fileName));
    try {
      await widget.controller.applyModUpdate(widget.instanceId, update);
      if (!mounted) return;
      setState(
        () => _updates.removeWhere((item) => item.fileName == update.fileName),
      );
      await widget.onApplied();
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _applying.remove(update.fileName));
    }
  }

  @override
  Widget build(BuildContext context) {
    return ContentDialog(
      title: Text('${_updates.length} mods can be updated'),
      content: SizedBox(
        width: 560,
        height: 380,
        child: _updates.isEmpty
            ? const Center(child: Text('All mods are up to date'))
            : ListView.separated(
                itemCount: _updates.length,
                separatorBuilder: (_, __) => const SizedBox(height: 4),
                itemBuilder: (context, index) {
                  final update = _updates[index];
                  final applying = _applying.contains(update.fileName);
                  return Card(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 12,
                      vertical: 8,
                    ),
                    child: Row(
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(update.name),
                              Text(
                                '${update.currentVersion} → ${update.latestVersion}',
                                style: FluentTheme.of(context)
                                    .typography
                                    .caption
                                    ?.copyWith(
                                      color: FluentTheme.of(
                                        context,
                                      ).resources.textFillColorSecondary,
                                    ),
                              ),
                            ],
                          ),
                        ),
                        SizedBox(
                          width: 76,
                          height: 30,
                          child: FilledButton(
                            onPressed: applying
                                ? null
                                : () => _apply(update),
                            child: applying
                                ? const SizedBox(
                                    width: 12,
                                    height: 12,
                                    child: ProgressRing(strokeWidth: 2),
                                  )
                                : const Text('Update'),
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
      ),
      actions: [
        Button(
          onPressed: () => Navigator.pop(context),
          child: const Text('Close'),
        ),
      ],
    );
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
    final version = _version;
    if (version == null || _loader.isEmpty) {
      setState(() {
        _builds = const [];
        _build = '';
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
      if (!mounted) return;
      setState(() {
        _builds = builds;
        _loadingBuilds = false;
        _build = builds.any((item) => item.version == initial)
            ? initial!
            : (builds.firstOrNull?.version ?? '');
      });
    } catch (_) {
      if (mounted) {
        setState(() {
          _loadingBuilds = false;
          _builds = const [];
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    return ContentDialog(
      title: const Text('Change game version'),
      content: SizedBox(
        width: 460,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Row(
              children: [
                const SizedBox(width: 80, child: Text('Game version')),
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
                const SizedBox(width: 80, child: Text('Loader')),
                Expanded(
                  child: ComboBox<String>(
                    value: _loader,
                    isExpanded: true,
                    items: [
                      for (final loader in _loaders)
                        ComboBoxItem(
                          value: loader.$1,
                          child: Text(loader.$2),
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
                  const SizedBox(width: 80, child: Text('Loader version')),
                  Expanded(
                    child: _loadingBuilds
                        ? const SizedBox(
                            height: 28,
                            child: ProgressBar(),
                          )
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
            ],
          ],
        ),
      ),
      actions: [
        Button(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () {
            final version = _version;
            if (version == null) return;
            if (_loader.isNotEmpty && _build.isEmpty) {
              showToast(context, 'Select a loader version', error: true);
              return;
            }
            Navigator.pop(
              context,
              _VersionChoice(
                version: version,
                loaderKind: _loader,
                loaderBuild: _build,
              ),
            );
          },
          child: const Text('Apply and install'),
        ),
      ],
    );
  }
}
