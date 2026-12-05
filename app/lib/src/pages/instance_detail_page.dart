import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:m3e_core/m3e_core.dart';
import 'package:material_ui/material_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
import '../rust/api/types.dart' as rt;
import '../ui/widgets.dart';

class InstanceDetailPage extends StatefulWidget {
  const InstanceDetailPage({
    super.key,
    required this.controller,
    required this.instanceId,
    required this.initialName,
    this.embedded = false,
  });

  final AppController controller;
  final String instanceId;
  final String initialName;

  /// When true the page is shown inside the main shell rather than pushed as
  /// a route, so the back button is hidden.
  final bool embedded;

  @override
  State<InstanceDetailPage> createState() => _InstanceDetailPageState();
}

class _InstanceDetailPageState extends State<InstanceDetailPage> {
  InstanceDetailVm? _detail;
  InstanceFilesVm? _files;
  bool _loading = true;
  bool _saving = false;
  bool _dragging = false;
  String? _error;
  int _logRevision = -1;

  final _name = TextEditingController();
  final _server = TextEditingController();
  final _notes = TextEditingController();
  final _jvmArgs = TextEditingController();
  final _gameArgs = TextEditingController();
  final _width = TextEditingController();
  final _height = TextEditingController();
  bool _fullscreen = false;
  int _memory = 4096;
  _InstanceSection _section = _InstanceSection.overview;
  List<JavaVm> _javas = const [];
  String? _javaPath;
  bool _loadingJava = false;

  @override
  void initState() {
    super.initState();
    _load();
    _loadJava();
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
      showToast(context, '正在安装新的游戏版本与加载器');
      await _load(files: false);
    } catch (exception) {
      if (!mounted) return;
      showToast(context, exception.toString(), error: true);
    }
  }

  Future<void> _loadJava() async {
    if (_loadingJava) return;
    setState(() => _loadingJava = true);
    try {
      final javas = await widget.controller.detectJava();
      if (!mounted) return;
      setState(() => _javas = javas);
    } catch (_) {
      // Detection failures are non-fatal; automatic selection still works.
    } finally {
      if (mounted) setState(() => _loadingJava = false);
    }
  }

  Future<void> _pickIcon() async {
    const group = XTypeGroup(
      label: '实例图标',
      extensions: ['png', 'jpg', 'jpeg', 'webp'],
    );
    final file = await openFile(acceptedTypeGroups: const [group]);
    if (file == null || !mounted) return;
    try {
      await widget.controller.setInstanceIcon(widget.instanceId, file.path);
      if (!mounted) return;
      showToast(context, '实例图标已更新');
      await _load(files: false);
    } catch (exception) {
      if (!mounted) return;
      showToast(context, exception.toString(), error: true);
    }
  }

  @override
  void dispose() {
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
        _logRevision = widget.controller.logRevision;
      }
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
  }

  Future<void> _reloadFiles() async {
    try {
      final instanceFiles = await widget.controller.instanceFiles(
        widget.instanceId,
      );
      if (!mounted) return;
      setState(() => _files = instanceFiles);
    } catch (exception) {
      if (!mounted) return;
      showToast(context, exception.toString(), error: true);
    }
  }

  Future<void> _save() async {
    if (_saving) return;
    setState(() => _saving = true);
    try {
      final request = rt.UpdateInstanceRequest(
        id: widget.instanceId,
        name: _name.text.trim().isEmpty ? null : _name.text.trim(),
        javaPath: _javaPath,
        clearJavaPath: _javaPath == null,
        memoryMinMb: (_memory / 2).round().clamp(256, _memory),
        memoryMaxMb: _memory,
        jvmArgs: _splitArgs(_jvmArgs.text),
        gameArgs: _splitArgs(_gameArgs.text),
        notes: _notes.text,
        server: _server.text,
        clearServer: _server.text.trim().isEmpty,
        width: int.tryParse(_width.text),
        height: int.tryParse(_height.text),
        fullscreen: _fullscreen,
      );
      await widget.controller.updateInstance(request);
      if (!mounted) return;
      showToast(context, '实例设置已保存');
      await _load(files: false);
    } catch (exception) {
      if (!mounted) return;
      showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  List<String> _splitArgs(String input) {
    return input
        .split('\n')
        .expand((line) => line.split(' '))
        .map((value) => value.trim())
        .where((value) => value.isNotEmpty)
        .toList(growable: false);
  }

  Future<void> _handleDrop(DropDoneDetails details) async {
    final paths = details.files
        .map((item) => item.path)
        .where((path) => path.isNotEmpty)
        .toList(growable: false);
    if (paths.isEmpty) return;
    try {
      String message;
      if (_section == _InstanceSection.mods) {
        final count = await widget.controller.importMods(
          widget.instanceId,
          paths,
        );
        message = '已导入 $count 个 Mod';
      } else if (_section == _InstanceSection.resourcePacks) {
        final count = await widget.controller.importPacks(
          widget.instanceId,
          'resourcepack',
          paths,
        );
        message = '已导入 $count 个资源包';
      } else if (_section == _InstanceSection.shaders) {
        final count = await widget.controller.importPacks(
          widget.instanceId,
          'shader',
          paths,
        );
        message = '已导入 $count 个光影';
      } else if (_section == _InstanceSection.worlds) {
        final count = await widget.controller.importWorlds(
          widget.instanceId,
          paths,
        );
        message = '已导入 $count 个世界';
      } else {
        final packs = paths
            .where((path) => path.toLowerCase().endsWith('.mrpack'))
            .toList(growable: false);
        final jars = paths
            .where((path) => path.toLowerCase().endsWith('.jar'))
            .toList(growable: false);
        if (packs.isNotEmpty) {
          for (final pack in packs) {
            await widget.controller.importModpack(pack);
          }
          message = '已开始导入 ${packs.length} 个整合包';
        } else if (jars.isNotEmpty) {
          final count = await widget.controller.importMods(
            widget.instanceId,
            jars,
          );
          message = '已导入 $count 个 Mod';
        } else {
          if (mounted) {
            showToast(context, '请切换到对应管理页面后再拖入此类文件');
          }
          return;
        }
      }
      if (!mounted) return;
      showToast(context, message);
      await _reloadFiles();
    } catch (exception) {
      if (mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  Future<void> _export() async {
    final location = await getSaveLocation(
      suggestedName: '${_detail?.instance.name ?? widget.initialName}.mrpack',
      acceptedTypeGroups: const [
        XTypeGroup(label: 'Modrinth 整合包', extensions: ['mrpack']),
      ],
    );
    if (location == null || !mounted) return;
    try {
      await widget.controller.exportModpack(widget.instanceId, location.path);
      if (mounted) showToast(context, '正在导出整合包…');
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  String _sectionTitle() {
    return switch (_section) {
      _InstanceSection.overview => '概览',
      _InstanceSection.settings => '游戏设置',
      _InstanceSection.mods => 'Mods',
      _InstanceSection.resourcePacks => '资源包',
      _InstanceSection.shaders => '光影',
      _InstanceSection.worlds => '世界',
      _InstanceSection.screenshots => '截图',
      _InstanceSection.logs => '日志',
      _InstanceSection.network => '服务器',
    };
  }

  Widget _buildSection(InstanceDetailVm? detail) {
    final controller = widget.controller;
    switch (_section) {
      case _InstanceSection.overview:
        return _buildHub(context, detail);
      case _InstanceSection.settings:
        return _OverviewTab(
          controller: controller,
          detail: detail,
          memory: _memory,
          onMemory: (value) => setState(() => _memory = value),
          name: _name,
          server: _server,
          notes: _notes,
          jvmArgs: _jvmArgs,
          gameArgs: _gameArgs,
          width: _width,
          height: _height,
          fullscreen: _fullscreen,
          onFullscreen: (value) => setState(() => _fullscreen = value),
          javas: _javas,
          javaPath: _javaPath,
          loadingJava: _loadingJava,
          onReloadJava: _loadJava,
          onJavaPath: (value) => setState(() => _javaPath = value),
          onPickIcon: _pickIcon,
          onSave: _saving ? () {} : _save,
          saving: _saving,
        );
      case _InstanceSection.mods:
        return _ModsTab(
          controller: controller,
          instanceId: widget.instanceId,
          files: _files,
          onChanged: _reloadFiles,
        );
      case _InstanceSection.resourcePacks:
        return _PacksTab(
          controller: controller,
          instanceId: widget.instanceId,
          kind: 'resourcepack',
          title: '资源包',
          emptyIcon: Symbols.photo_library,
          files: _files?.resourcePacks ?? const [],
          onChanged: _reloadFiles,
        );
      case _InstanceSection.shaders:
        return _PacksTab(
          controller: controller,
          instanceId: widget.instanceId,
          kind: 'shader',
          title: '光影',
          emptyIcon: Symbols.wb_sunny,
          files: _files?.shaderPacks ?? const [],
          onChanged: _reloadFiles,
        );
      case _InstanceSection.worlds:
        return _WorldsTab(
          controller: controller,
          instanceId: widget.instanceId,
          worlds: _files?.worlds ?? const [],
          onChanged: _reloadFiles,
        );
      case _InstanceSection.screenshots:
        return _ScreenshotsTab(
          controller: controller,
          instanceId: widget.instanceId,
          gameDir: detail?.gameDir ?? '',
          screenshots: _files?.screenshots ?? const <ScreenshotVm>[],
          onChanged: _reloadFiles,
        );
      case _InstanceSection.logs:
        return _LogsTab(
          controller: controller,
          instanceId: widget.instanceId,
          logPath: detail?.logPath ?? '',
          revision: _logRevision,
        );
      case _InstanceSection.network:
        return ListView(
          padding: const EdgeInsets.all(24),
          children: [
            Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 760),
                child: _ServerPingCard(
                  controller: controller,
                  host: _server,
                ),
              ),
            ),
          ],
        );
    }
  }

  Widget _buildHub(BuildContext context, InstanceDetailVm? detail) {
    final colors = Theme.of(context).colorScheme;
    final instance = detail?.instance;
    final mods = _files?.mods.length ?? instance?.modCount ?? 0;
    final resourcePacks = _files?.resourcePacks.length ?? 0;
    final shaders = _files?.shaderPacks.length ?? 0;
    final worlds = _files?.worlds.length ?? 0;
    final screenshots = _files?.screenshots.length ?? 0;
    return ListView(
      padding: const EdgeInsets.fromLTRB(28, 22, 28, 30),
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Container(
              width: 76,
              height: 76,
              decoration: BoxDecoration(
                color: colors.primary,
                borderRadius: BorderRadius.circular(24),
              ),
              clipBehavior: Clip.antiAlias,
              child: instance?.icon != null
                  ? Image.file(
                      File(instance!.icon!),
                      fit: BoxFit.cover,
                      errorBuilder: (_, __, ___) => Icon(
                        Symbols.terrain,
                        color: colors.onPrimary,
                        size: 38,
                      ),
                    )
                  : Icon(Symbols.terrain, color: colors.onPrimary, size: 40),
            ),
            const SizedBox(width: 18),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Flexible(
                        child: Text(
                          instance?.name ?? widget.initialName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: Theme.of(context).textTheme.headlineSmall
                              ?.copyWith(
                                fontWeight: FontWeight.w800,
                                letterSpacing: -0.4,
                              ),
                        ),
                      ),
                      if (instance?.running == true) ...[
                        const SizedBox(width: 10),
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 9,
                            vertical: 3,
                          ),
                          decoration: BoxDecoration(
                            color: colors.tertiary,
                            borderRadius: BorderRadius.circular(999),
                          ),
                          child: Text(
                            '运行中',
                            style: TextStyle(
                              color: colors.onTertiary,
                              fontSize: 11,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 14,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      Text(
                        'Minecraft ${instance?.version ?? ''}',
                        style: TextStyle(
                          color: colors.onSurfaceVariant,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                      if (instance != null)
                        LoaderBadge(
                          kind: instance.loaderKind,
                          buildNumber: instance.loaderBuild,
                        ),
                    ],
                  ),
                ],
              ),
            ),
            PopupMenuButton<_HubAction>(
              tooltip: '更多操作',
              icon: const Icon(Symbols.more_horiz),
              onSelected: (action) {
                switch (action) {
                  case _HubAction.changeVersion:
                    _changeVersion();
                    break;
                  case _HubAction.openFolder:
                    widget.controller.openInstanceDir(widget.instanceId);
                    break;
                  case _HubAction.export:
                    _export();
                    break;
                }
              },
              itemBuilder: (context) => const [
                PopupMenuItem(
                  value: _HubAction.changeVersion,
                  child: _MenuRow(Symbols.upgrade, '更改游戏版本'),
                ),
                PopupMenuItem(
                  value: _HubAction.openFolder,
                  child: _MenuRow(Symbols.folder_open, '打开游戏目录'),
                ),
                PopupMenuItem(
                  value: _HubAction.export,
                  child: _MenuRow(Symbols.ios_share, '导出整合包'),
                ),
              ],
            ),
            const SizedBox(width: 10),
            M3EButton.icon(
              onPressed: instance == null
                  ? null
                  : () => instance.running
                        ? widget.controller.stop(instance.id)
                        : widget.controller.launch(instance.id),
              enabled: instance != null,
              size: M3EButtonSize.md,
              icon: Icon(
                instance?.running == true
                    ? Symbols.stop_circle
                    : Symbols.play_arrow,
              ),
              label: Text(instance?.running == true ? '停止游戏' : '启动游戏'),
            ),
          ],
        ),
        const SizedBox(height: 26),
        Text(
          '游戏管理',
          style: Theme.of(context).textTheme.titleLarge?.copyWith(
            fontWeight: FontWeight.w700,
          ),
        ),
        const SizedBox(height: 4),
        Text(
          '管理这个实例的内容、存档与运行参数',
          style: TextStyle(color: colors.onSurfaceVariant),
        ),
        const SizedBox(height: 16),
        LayoutBuilder(
          builder: (context, constraints) {
            final columns = (constraints.maxWidth / 250).floor().clamp(2, 4);
            return GridView.count(
              crossAxisCount: columns,
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              mainAxisSpacing: 14,
              crossAxisSpacing: 14,
              childAspectRatio: 2.1,
              children: [
                _ActionTile(
                  icon: Symbols.settings,
                  title: '游戏设置',
                  subtitle: '内存、Java 与启动参数',
                  onTap: () =>
                      setState(() => _section = _InstanceSection.settings),
                ),
                _ActionTile(
                  icon: Symbols.extension,
                  title: 'Mods',
                  subtitle: '$mods 个 Mod',
                  onTap: () =>
                      setState(() => _section = _InstanceSection.mods),
                ),
                _ActionTile(
                  icon: Symbols.photo_library,
                  title: '资源包',
                  subtitle: '$resourcePacks 个资源包',
                  onTap: () => setState(
                    () => _section = _InstanceSection.resourcePacks,
                  ),
                ),
                _ActionTile(
                  icon: Symbols.wb_sunny,
                  title: '光影',
                  subtitle: '$shaders 个光影',
                  onTap: () =>
                      setState(() => _section = _InstanceSection.shaders),
                ),
                _ActionTile(
                  icon: Symbols.public,
                  title: '世界',
                  subtitle: '$worlds 个存档',
                  onTap: () =>
                      setState(() => _section = _InstanceSection.worlds),
                ),
                _ActionTile(
                  icon: Symbols.photo_camera,
                  title: '截图',
                  subtitle: '$screenshots 张截图',
                  onTap: () =>
                      setState(() => _section = _InstanceSection.screenshots),
                ),
                _ActionTile(
                  icon: Symbols.terminal,
                  title: '日志',
                  subtitle: '查看游戏运行日志',
                  onTap: () =>
                      setState(() => _section = _InstanceSection.logs),
                ),
                _ActionTile(
                  icon: Symbols.dns,
                  title: '服务器',
                  subtitle: '测试目标服务器状态',
                  onTap: () =>
                      setState(() => _section = _InstanceSection.network),
                ),
              ],
            );
          },
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final detail = _detail;
    if (_loading) {
      return const Center(child: M3ECircularWavyProgressIndicator());
    }
    if (_error != null) {
      return Center(
        child: EmptyState(
          icon: Symbols.error,
          title: '加载失败',
          message: _error!,
          action: FilledButton(
            onPressed: _load,
            child: const Text('重试'),
          ),
        ),
      );
    }
    final page = Column(
      children: [
        if (_section != _InstanceSection.overview) ...[
          Container(
            color: colors.surface,
            padding: const EdgeInsets.fromLTRB(10, 8, 20, 8),
            child: Row(
              children: [
                IconButton(
                  tooltip: '返回管理页',
                  onPressed: () => setState(
                    () => _section = _InstanceSection.overview,
                  ),
                  icon: const Icon(Symbols.arrow_back),
                ),
                const SizedBox(width: 4),
                Text(
                  _sectionTitle(),
                  style: Theme.of(context).textTheme.titleLarge?.copyWith(
                    fontWeight: FontWeight.w700,
                  ),
                ),
                const Spacer(),
                if (_section == _InstanceSection.settings)
                  FilledButton.icon(
                    onPressed: _saving ? null : _save,
                    icon: _saving
                        ? const SizedBox(
                            width: 16,
                            height: 16,
                            child: M3ECircularWavyProgressIndicator(
                              strokeWidth: 2,
                            ),
                          )
                        : const Icon(Symbols.save),
                    label: const Text('保存设置'),
                  ),
              ],
            ),
          ),
          const Divider(height: 1),
        ],
        Expanded(
          child: AnimatedSwitcher(
            duration: const Duration(milliseconds: 240),
            switchInCurve: Curves.easeOutCubic,
            switchOutCurve: Curves.easeInCubic,
            transitionBuilder: (child, animation) {
              return FadeTransition(
                opacity: animation,
                child: SlideTransition(
                  position: Tween<Offset>(
                    begin: const Offset(0.02, 0),
                    end: Offset.zero,
                  ).animate(animation),
                  child: child,
                ),
              );
            },
            child: KeyedSubtree(
              key: ValueKey(_section),
              child: _buildSection(detail),
            ),
          ),
        ),
      ],
    );
    return DropTarget(
      enable: true,
      onDragEntered: (_) => setState(() => _dragging = true),
      onDragExited: (_) => setState(() => _dragging = false),
      onDragDone: (details) {
        setState(() => _dragging = false);
        _handleDrop(details);
      },
      child: Stack(
        children: [
          page,
          if (_dragging)
            Positioned.fill(
              child: IgnorePointer(
                child: Container(
                  color: colors.scrim.withValues(alpha: 0.35),
                  alignment: Alignment.center,
                  child: Container(
                    padding: const EdgeInsets.all(28),
                    decoration: BoxDecoration(
                      color: colors.surface,
                      borderRadius: BorderRadius.circular(28),
                      border: Border.all(color: colors.primary, width: 2),
                    ),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(Symbols.download, size: 44, color: colors.primary),
                        const SizedBox(height: 12),
                        Text(
                          '释放以导入到当前页面',
                          style: Theme.of(context).textTheme.titleLarge
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

enum _InstanceSection {
  overview,
  settings,
  mods,
  resourcePacks,
  shaders,
  worlds,
  screenshots,
  logs,
  network,
}

enum _HubAction { changeVersion, openFolder, export }

class _MenuRow extends StatelessWidget {
  const _MenuRow(this.icon, this.label);

  final IconData icon;
  final String label;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        Icon(icon, size: 20),
        const SizedBox(width: 12),
        Text(label),
      ],
    );
  }
}

class _ActionTile extends StatelessWidget {
  const _ActionTile({
    required this.icon,
    required this.title,
    required this.subtitle,
    required this.onTap,
  });

  final IconData icon;
  final String title;
  final String subtitle;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Material(
      color: colors.surfaceContainerLow,
      borderRadius: BorderRadius.circular(20),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        hoverColor: colors.surfaceContainerHighest.withValues(alpha: 0.6),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Row(
            children: [
              Container(
                width: 46,
                height: 46,
                decoration: BoxDecoration(
                  color: colors.secondaryContainer,
                  borderRadius: BorderRadius.circular(14),
                ),
                child: Icon(icon, color: colors.onSecondaryContainer),
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        fontWeight: FontWeight.w700,
                        fontSize: 14,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      subtitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 11.5,
                        color: colors.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
              Icon(
                Symbols.chevron_right,
                size: 18,
                color: colors.onSurfaceVariant,
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _OverviewTab extends StatelessWidget {
  const _OverviewTab({
    required this.controller,
    required this.detail,
    required this.memory,
    required this.onMemory,
    required this.name,
    required this.server,
    required this.notes,
    required this.jvmArgs,
    required this.gameArgs,
    required this.width,
    required this.height,
    required this.fullscreen,
    required this.onFullscreen,
    required this.javas,
    required this.javaPath,
    required this.loadingJava,
    required this.onReloadJava,
    required this.onJavaPath,
    required this.onPickIcon,
    required this.onSave,
    required this.saving,
  });

  final AppController controller;
  final InstanceDetailVm? detail;
  final int memory;
  final ValueChanged<int> onMemory;
  final TextEditingController name;
  final TextEditingController server;
  final TextEditingController notes;
  final TextEditingController jvmArgs;
  final TextEditingController gameArgs;
  final TextEditingController width;
  final TextEditingController height;
  final bool fullscreen;
  final ValueChanged<bool> onFullscreen;
  final List<JavaVm> javas;
  final String? javaPath;
  final bool loadingJava;
  final Future<void> Function() onReloadJava;
  final ValueChanged<String?> onJavaPath;
  final VoidCallback onPickIcon;
  final VoidCallback onSave;
  final bool saving;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return ListView(
      padding: kPagePadding,
      children: [
        Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 980),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const SectionLabel('基本信息'),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(
                      child: TextField(
                        controller: name,
                        decoration: InputDecoration(
                          labelText: '实例名称',
                          border: const OutlineInputBorder(),
                          prefixIcon: const Icon(Symbols.label),
                          suffixIcon: IconButton(
                            tooltip: '更换图标',
                            onPressed: onPickIcon,
                            icon: const Icon(Symbols.add_photo_alternate),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 16),
                    Expanded(
                      child: TextField(
                        controller: server,
                        decoration: const InputDecoration(
                          labelText: '自动进入服务器（可选）',
                          hintText: 'play.example.com',
                          border: OutlineInputBorder(),
                          prefixIcon: Icon(Symbols.dns),
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 24),
                const SectionLabel('性能'),
                Container(
                  padding: const EdgeInsets.all(20),
                  decoration: BoxDecoration(
                    color: colors.surfaceContainerLow,
                    borderRadius: BorderRadius.circular(20),
                  ),
                  child: Column(
                    children: [
                      Row(
                        children: [
                          const Icon(Symbols.memory, size: 20),
                          const SizedBox(width: 10),
                          const Text('最大内存'),
                          const Spacer(),
                          Text(
                            '${(memory / 1024).toStringAsFixed(memory % 1024 == 0 ? 0 : 1)} GB',
                            style: Theme.of(context).textTheme.titleMedium
                                ?.copyWith(
                                  fontWeight: FontWeight.w700,
                                  color: colors.primary,
                                ),
                          ),
                        ],
                      ),
                      Slider(
                        value: memory.toDouble().clamp(1024, 32768),
                        min: 1024,
                        max: 32768,
                        divisions: 62,
                        onChanged: (value) =>
                            onMemory((value / 512).round() * 512),
                      ),
                      const SizedBox(height: 8),
                      Row(
                        children: [
                          const Icon(Symbols.aspect_ratio, size: 20),
                          const SizedBox(width: 10),
                          const Text('窗口大小'),
                          const Spacer(),
                          Switch(value: fullscreen, onChanged: onFullscreen),
                          const Text('全屏'),
                        ],
                      ),
                      const SizedBox(height: 8),
                      Row(
                        children: [
                          SizedBox(
                            width: 160,
                            child: TextField(
                              controller: width,
                              keyboardType: TextInputType.number,
                              decoration: const InputDecoration(
                                labelText: '宽度',
                                hintText: '自动',
                                border: OutlineInputBorder(),
                              ),
                            ),
                          ),
                          const Padding(
                            padding: EdgeInsets.symmetric(horizontal: 10),
                            child: Text('×'),
                          ),
                          SizedBox(
                            width: 160,
                            child: TextField(
                              controller: height,
                              keyboardType: TextInputType.number,
                              decoration: const InputDecoration(
                                labelText: '高度',
                                hintText: '自动',
                                border: OutlineInputBorder(),
                              ),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 24),
                const SectionLabel('Java 运行时'),
                Container(
                  padding: const EdgeInsets.all(20),
                  decoration: BoxDecoration(
                    color: colors.surfaceContainerLow,
                    borderRadius: BorderRadius.circular(20),
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: DropdownButtonFormField<String?>(
                          initialValue: javaPath,
                          isExpanded: true,
                          decoration: const InputDecoration(
                            labelText: 'Java 运行时',
                            helperText: '留空则按游戏版本自动选择',
                            border: OutlineInputBorder(),
                          ),
                          items: [
                            const DropdownMenuItem<String?>(
                              value: null,
                              child: Text('自动选择'),
                            ),
                            for (final java in javas)
                              DropdownMenuItem<String?>(
                                value: java.path,
                                child: Text(
                                  'Java ${java.major} · ${java.vendor} · ${java.path}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                          ],
                          onChanged: onJavaPath,
                        ),
                      ),
                      const SizedBox(width: 12),
                      IconButton.filledTonal(
                        tooltip: '重新检测 Java',
                        onPressed: loadingJava ? null : onReloadJava,
                        icon: loadingJava
                            ? const SizedBox(
                                width: 18,
                                height: 18,
                                child: CircularProgressIndicator(
                                  strokeWidth: 2,
                                ),
                              )
                            : const Icon(Symbols.refresh),
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 24),
                _ServerPingCard(controller: controller, host: server),
                const SizedBox(height: 24),
                const SectionLabel('启动参数'),
                TextField(
                  controller: jvmArgs,
                  minLines: 2,
                  maxLines: 5,
                  style: const TextStyle(fontFamily: 'monospace'),
                  decoration: const InputDecoration(
                    labelText: 'JVM 参数',
                    hintText: '-XX:+UseG1GC -Dsun.stdout.encoding=UTF-8',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 16),
                TextField(
                  controller: gameArgs,
                  minLines: 1,
                  maxLines: 4,
                  style: const TextStyle(fontFamily: 'monospace'),
                  decoration: const InputDecoration(
                    labelText: '游戏参数',
                    hintText: '--demo --width 1280',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 24),
                const SectionLabel('备注'),
                TextField(
                  controller: notes,
                  minLines: 3,
                  maxLines: 8,
                  decoration: const InputDecoration(
                    hintText: '记录这个实例的用途、注意事项……',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 24),
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        '修改名称、内存或启动参数后需要保存。',
                        style: TextStyle(
                          fontSize: 12,
                          color: colors.onSurfaceVariant,
                        ),
                      ),
                    ),
                    const SizedBox(width: 16),
                    M3EButton.icon(
                      onPressed: saving ? null : onSave,
                      enabled: !saving,
                      size: M3EButtonSize.md,
                      icon: saving
                          ? const SizedBox(
                              width: 18,
                              height: 18,
                              child: M3ECircularWavyProgressIndicator(
                                strokeWidth: 2,
                              ),
                            )
                          : const Icon(Symbols.save),
                      label: Text(saving ? '保存中…' : '保存更改'),
                    ),
                  ],
                ),
                const SizedBox(height: 24),
                Container(
                  padding: const EdgeInsets.all(16),
                  decoration: BoxDecoration(
                    color: colors.surfaceContainerHighest,
                    borderRadius: BorderRadius.circular(16),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        '路径信息',
                        style: Theme.of(context).textTheme.titleSmall
                            ?.copyWith(fontWeight: FontWeight.w700),
                      ),
                      const SizedBox(height: 8),
                      _pathRow(context, '游戏目录', detail?.gameDir ?? ''),
                      _pathRow(context, 'Java', detail?.javaPath ?? '自动选择'),
                      _pathRow(context, '日志', detail?.logPath ?? ''),
                    ],
                  ),
                ),
                const SizedBox(height: 40),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _pathRow(BuildContext context, String label, String value) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 90,
            child: Text(
              label,
              style: TextStyle(color: colors.onSurfaceVariant),
            ),
          ),
          Expanded(
            child: SelectableText(
              value.isEmpty ? '—' : value,
              style: const TextStyle(fontSize: 12),
            ),
          ),
        ],
      ),
    );
  }
}

class _ServerPingCard extends StatefulWidget {
  const _ServerPingCard({required this.controller, required this.host});

  final AppController controller;
  final TextEditingController host;

  @override
  State<_ServerPingCard> createState() => _ServerPingCardState();
}

class _ServerPingCardState extends State<_ServerPingCard> {
  bool _pinging = false;
  ServerStatusVm? _status;
  String? _error;

  Future<void> _ping() async {
    final raw = widget.host.text.trim();
    if (raw.isEmpty) {
      setState(() => _error = '请先在上方填写服务器地址');
      return;
    }
    final parts = raw.split(':');
    final host = parts.first;
    final port = parts.length > 1 ? (int.tryParse(parts[1]) ?? 25565) : 25565;
    setState(() {
      _pinging = true;
      _error = null;
      _status = null;
    });
    try {
      final status = await widget.controller.pingServer(host, port);
      if (!mounted) return;
      setState(() => _status = status);
    } catch (exception) {
      if (!mounted) return;
      setState(() => _error = exception.toString());
    } finally {
      if (mounted) setState(() => _pinging = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final status = _status;
    return Container(
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: colors.surfaceContainerLow,
        borderRadius: BorderRadius.circular(20),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              const Icon(Symbols.dns, size: 20),
              const SizedBox(width: 10),
              const Text('服务器状态'),
              const Spacer(),
              OutlinedButton.icon(
                onPressed: _pinging ? null : _ping,
                icon: _pinging
                    ? const SizedBox(
                        width: 16,
                        height: 16,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      )
                    : const Icon(Symbols.network_ping, size: 18),
                label: Text(_pinging ? '正在连接…' : '测试连接'),
              ),
            ],
          ),
          if (status == null && _error == null) ...[
            const SizedBox(height: 8),
            Text(
              '填写上方服务器地址后可测试延迟与在线人数。',
              style: TextStyle(fontSize: 12, color: colors.onSurfaceVariant),
            ),
          ],
          if (_error != null) ...[
            const SizedBox(height: 12),
            Text(_error!, style: TextStyle(color: colors.error)),
          ],
          if (status != null) ...[
            const SizedBox(height: 12),
            Wrap(
              spacing: 10,
              runSpacing: 8,
              children: [
                _chip(
                  context,
                  status.online ? '在线' : '离线',
                  status.online ? colors.tertiary : colors.error,
                ),
                _chip(
                  context,
                  '${status.players}/${status.maxPlayers} 玩家',
                  colors.primary,
                ),
                if (status.version.isNotEmpty)
                  _chip(context, status.version, colors.secondary),
                _chip(
                  context,
                  '${status.latencyMs} ms',
                  colors.onSurfaceVariant,
                ),
              ],
            ),
            if (status.motd.isNotEmpty) ...[
              const SizedBox(height: 10),
              Text(
                status.motd,
                style: TextStyle(color: colors.onSurfaceVariant, height: 1.4),
              ),
            ],
          ],
        ],
      ),
    );
  }

  Widget _chip(BuildContext context, String label, Color tint) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(999),
      ),
      child: Text(
        label,
        style: TextStyle(
          color: tint,
          fontSize: 12,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }
}

class _ModsTab extends StatefulWidget {
  const _ModsTab({
    required this.controller,
    required this.instanceId,
    required this.files,
    required this.onChanged,
  });

  final AppController controller;
  final String instanceId;
  final InstanceFilesVm? files;
  final Future<void> Function() onChanged;

  @override
  State<_ModsTab> createState() => _ModsTabState();
}

class _ModsTabState extends State<_ModsTab> {
  bool _checking = false;

  Future<void> _import() async {
    const group = XTypeGroup(label: 'Mod', extensions: ['jar']);
    final selections = await openFiles(acceptedTypeGroups: const [group]);
    if (selections.isEmpty) return;
    try {
      final count = await widget.controller.importMods(
        widget.instanceId,
        selections.map((file) => file.path).toList(),
      );
      if (mounted) {
        showToast(context, '已导入 $count 个 Mod');
        await widget.onChanged();
      }
    } catch (exception) {
      if (mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  Future<void> _checkUpdates() async {
    if (_checking) return;
    setState(() => _checking = true);
    try {
      final updates = await widget.controller.checkModUpdates(
        widget.instanceId,
      );
      if (!mounted) return;
      if (updates.isEmpty) {
        showToast(context, '所有 Mod 都是最新版本');
        return;
      }
      await showDialog<void>(
        context: context,
        builder: (context) => _UpdatesDialog(
          controller: widget.controller,
          instanceId: widget.instanceId,
          updates: updates,
          onApplied: widget.onChanged,
        ),
      );
    } catch (exception) {
      if (mounted) {
        showToast(context, exception.toString(), error: true);
      }
    } finally {
      if (mounted) setState(() => _checking = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final mods = widget.files?.mods ?? const <ModVm>[];
    return Column(
      children: [
        _TabToolbar(
          title: '${mods.length} 个 Mod',
          actions: [
            OutlinedButton.icon(
              onPressed: _import,
              icon: const Icon(Symbols.add),
              label: const Text('导入 Mod'),
            ),
            const SizedBox(width: 8),
            IconButton.filledTonal(
              tooltip: '检查更新',
              onPressed: _checking ? null : _checkUpdates,
              icon: _checking
                  ? const SizedBox(
                      width: 18,
                      height: 18,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : const Icon(Symbols.sync),
            ),
          ],
        ),
        Expanded(
          child: mods.isEmpty
              ? const EmptyState(
                  icon: Symbols.extension_off,
                  title: '还没有安装 Mod',
                  message: '导入 .jar 文件，或前往「下载」页面从 Modrinth 安装。',
                )
              : ListView.builder(
                  padding: const EdgeInsets.fromLTRB(24, 8, 24, 24),
                  itemCount: mods.length,
                  itemBuilder: (context, index) {
                    final mod = mods[index];
                    return _ModTile(
                      mod: mod,
                      controller: widget.controller,
                      instanceId: widget.instanceId,
                      onChanged: widget.onChanged,
                    );
                  },
                ),
        ),
      ],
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
    if (_applying.contains(update.fileName)) return;
    setState(() => _applying.add(update.fileName));
    try {
      await widget.controller.applyModUpdate(widget.instanceId, update);
      if (!mounted) return;
      setState(
        () => _updates.removeWhere((item) => item.fileName == update.fileName),
      );
      await widget.onApplied();
      if (mounted) showToast(context, '已开始更新 ${update.name}');
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _applying.remove(update.fileName));
    }
  }

  Future<void> _applyAll() async {
    for (final update in List<ModUpdateVm>.from(_updates)) {
      await _apply(update);
    }
    if (mounted && _updates.isEmpty) Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Dialog(
      clipBehavior: Clip.antiAlias,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 640, maxHeight: 620),
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.all(22),
              child: Row(
                children: [
                  Icon(Symbols.system_update, color: colors.primary),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(
                      '${_updates.length} 个 Mod 可更新',
                      style: Theme.of(context).textTheme.titleLarge
                          ?.copyWith(fontWeight: FontWeight.w700),
                    ),
                  ),
                  IconButton(
                    onPressed: () => Navigator.of(context).pop(),
                    icon: const Icon(Symbols.close),
                  ),
                ],
              ),
            ),
            const Divider(height: 1),
            Expanded(
              child: _updates.isEmpty
                  ? const Center(child: Text('所有 Mod 已是最新版本'))
                  : ListView.builder(
                      padding: const EdgeInsets.all(16),
                      itemCount: _updates.length,
                      itemBuilder: (context, index) {
                        final update = _updates[index];
                        final applying = _applying.contains(update.fileName);
                        return Card(
                          elevation: 0,
                          color: colors.surfaceContainerLow,
                          margin: const EdgeInsets.only(bottom: 8),
                          child: ListTile(
                            title: Text(
                              update.name,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            subtitle: Text(
                              '${update.currentVersion} → ${update.latestVersion}',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                            trailing: FilledButton.tonalIcon(
                              onPressed: applying ? null : () => _apply(update),
                              icon: applying
                                  ? const SizedBox(
                                      width: 16,
                                      height: 16,
                                      child: CircularProgressIndicator(
                                        strokeWidth: 2,
                                      ),
                                    )
                                  : const Icon(Symbols.download, size: 18),
                              label: const Text('更新'),
                            ),
                          ),
                        );
                      },
                    ),
            ),
            const Divider(height: 1),
            Padding(
              padding: const EdgeInsets.all(16),
              child: Row(
                children: [
                  const Spacer(),
                  TextButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: const Text('关闭'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton.icon(
                    onPressed: _updates.isEmpty || _applying.isNotEmpty
                        ? null
                        : _applyAll,
                    icon: const Icon(Symbols.download_done),
                    label: const Text('全部更新'),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _ModTile extends StatelessWidget {
  const _ModTile({
    required this.mod,
    required this.controller,
    required this.instanceId,
    required this.onChanged,
  });

  final ModVm mod;
  final AppController controller;
  final String instanceId;
  final Future<void> Function() onChanged;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Card(
      margin: const EdgeInsets.only(bottom: 10),
      elevation: 0,
      color: colors.surfaceContainerLow,
      child: ListTile(
        contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
        leading: Container(
          width: 44,
          height: 44,
          decoration: BoxDecoration(
            color: colors.secondaryContainer,
            borderRadius: BorderRadius.circular(12),
          ),
          clipBehavior: Clip.antiAlias,
          child: mod.iconPath != null
              ? Image.file(
                  File(mod.iconPath!),
                  fit: BoxFit.cover,
                  errorBuilder: (_, __, ___) => Icon(
                    Symbols.extension,
                    color: colors.onSecondaryContainer,
                  ),
                )
              : Icon(Symbols.extension, color: colors.onSecondaryContainer),
        ),
        title: Row(
          children: [
            Flexible(
              child: Text(
                mod.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontWeight: FontWeight.w600),
              ),
            ),
            if (mod.version.isNotEmpty) ...[
              const SizedBox(width: 8),
              Text(
                mod.version,
                style: TextStyle(color: colors.onSurfaceVariant, fontSize: 12),
              ),
            ],
          ],
        ),
        subtitle: Text(
          mod.description.isEmpty ? mod.fileName : mod.description,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
        ),
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              formatBytes(mod.size),
              style: TextStyle(color: colors.onSurfaceVariant, fontSize: 12),
            ),
            const SizedBox(width: 8),
            Switch(
              value: mod.enabled,
              onChanged: (value) async {
                await controller.setModEnabled(instanceId, mod.fileName, value);
                await onChanged();
              },
            ),
            IconButton(
              tooltip: '删除',
              onPressed: () async {
                final confirmed = await confirmDialog(
                  context,
                  title: '删除 ${mod.name}？',
                  message: '将永久删除 ${mod.fileName}。',
                  destructive: true,
                  confirmLabel: '删除',
                );
                if (confirmed) {
                  await controller.deleteMod(instanceId, mod.fileName);
                  await onChanged();
                }
              },
              icon: const Icon(Symbols.delete_outline),
            ),
          ],
        ),
      ),
    );
  }
}

class _PacksTab extends StatelessWidget {
  const _PacksTab({
    required this.controller,
    required this.instanceId,
    required this.kind,
    required this.title,
    required this.emptyIcon,
    required this.files,
    required this.onChanged,
  });

  final AppController controller;
  final String instanceId;
  final String kind;
  final String title;
  final IconData emptyIcon;
  final List<PackVm> files;
  final Future<void> Function() onChanged;

  Future<void> _import(BuildContext context) async {
    const group = XTypeGroup(label: '内容包', extensions: ['zip']);
    final selections = await openFiles(acceptedTypeGroups: const [group]);
    if (selections.isEmpty) return;
    try {
      final count = await controller.importPacks(
        instanceId,
        kind,
        selections.map((file) => file.path).toList(),
      );
      if (context.mounted) {
        showToast(context, '已导入 $count 个文件');
        await onChanged();
      }
    } catch (exception) {
      if (context.mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Column(
      children: [
        _TabToolbar(
          title: '${files.length} 个$title',
          actions: [
            OutlinedButton.icon(
              onPressed: () => _import(context),
              icon: const Icon(Symbols.add),
              label: Text('导入$title'),
            ),
          ],
        ),
        Expanded(
          child: files.isEmpty
              ? EmptyState(
                  icon: emptyIcon,
                  title: '还没有$title',
                  message: '导入 .zip 文件，或前往「下载」页面安装。',
                )
              : ListView.builder(
                  padding: const EdgeInsets.fromLTRB(24, 8, 24, 24),
                  itemCount: files.length,
                  itemBuilder: (context, index) {
                    final pack = files[index];
                    return Card(
                      margin: const EdgeInsets.only(bottom: 10),
                      elevation: 0,
                      color: colors.surfaceContainerLow,
                      child: ListTile(
                        leading: Container(
                          width: 44,
                          height: 44,
                          decoration: BoxDecoration(
                            color: colors.tertiaryContainer,
                            borderRadius: BorderRadius.circular(12),
                          ),
                          clipBehavior: Clip.antiAlias,
                          child: pack.iconPath != null
                              ? Image.file(
                                  File(pack.iconPath!),
                                  fit: BoxFit.cover,
                                  errorBuilder: (_, __, ___) => Icon(
                                    emptyIcon,
                                    color: colors.onTertiaryContainer,
                                  ),
                                )
                              : Icon(
                                  emptyIcon,
                                  color: colors.onTertiaryContainer,
                                ),
                        ),
                        title: Text(
                          pack.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontWeight: FontWeight.w600),
                        ),
                        subtitle: Text(
                          pack.description.isEmpty
                              ? pack.fileName
                              : pack.description,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(
                              formatBytes(pack.size),
                              style: TextStyle(
                                color: colors.onSurfaceVariant,
                                fontSize: 12,
                              ),
                            ),
                            IconButton(
                              tooltip: '删除',
                              onPressed: () async {
                                final confirmed = await confirmDialog(
                                  context,
                                  title: '删除 ${pack.name}？',
                                  message: '此操作无法撤销。',
                                  destructive: true,
                                  confirmLabel: '删除',
                                );
                                if (confirmed) {
                                  await controller.deletePack(
                                    instanceId,
                                    kind,
                                    pack.fileName,
                                  );
                                  await onChanged();
                                }
                              },
                              icon: const Icon(Symbols.delete_outline),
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
}

class _WorldsTab extends StatelessWidget {
  const _WorldsTab({
    required this.controller,
    required this.instanceId,
    required this.worlds,
    required this.onChanged,
  });

  final AppController controller;
  final String instanceId;
  final List<WorldVm> worlds;
  final Future<void> Function() onChanged;

  Future<void> _import(BuildContext context) async {
    const group = XTypeGroup(label: 'Minecraft 世界压缩包', extensions: ['zip']);
    final selections = await openFiles(acceptedTypeGroups: const [group]);
    if (selections.isEmpty) return;
    try {
      final count = await controller.importWorlds(
        instanceId,
        selections.map((file) => file.path).toList(),
      );
      if (context.mounted) {
        showToast(context, '已导入 $count 个世界');
        await onChanged();
      }
    } catch (exception) {
      if (context.mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Column(
      children: [
        _TabToolbar(
          title: '${worlds.length} 个世界',
          actions: [
            OutlinedButton.icon(
              onPressed: () => _import(context),
              icon: const Icon(Symbols.unarchive),
              label: const Text('导入世界'),
            ),
            const SizedBox(width: 8),
            OutlinedButton.icon(
              onPressed: () => controller.openInstanceDir(instanceId),
              icon: const Icon(Symbols.folder_open),
              label: const Text('打开存档目录'),
            ),
          ],
        ),
        Expanded(
          child: worlds.isEmpty
              ? const EmptyState(
                  icon: Symbols.public_off,
                  title: '还没有世界',
                  message: '启动游戏创建新世界后，会在这里显示。',
                )
              : ListView.builder(
                  padding: const EdgeInsets.fromLTRB(24, 8, 24, 24),
                  itemCount: worlds.length,
                  itemBuilder: (context, index) {
                    final world = worlds[index];
                    return Card(
                      margin: const EdgeInsets.only(bottom: 10),
                      elevation: 0,
                      color: colors.surfaceContainerLow,
                      child: ListTile(
                        leading: Container(
                          width: 44,
                          height: 44,
                          decoration: BoxDecoration(
                            color: colors.primaryContainer,
                            borderRadius: BorderRadius.circular(12),
                          ),
                          clipBehavior: Clip.antiAlias,
                          child: world.iconPath != null
                              ? Image.file(
                                  File(world.iconPath!),
                                  fit: BoxFit.cover,
                                  errorBuilder: (_, __, ___) => Icon(
                                    Symbols.public,
                                    color: colors.onPrimaryContainer,
                                  ),
                                )
                              : Icon(
                                  Symbols.public,
                                  color: colors.onPrimaryContainer,
                                ),
                        ),
                        title: Text(
                          world.name,
                          style: const TextStyle(fontWeight: FontWeight.w600),
                        ),
                        subtitle: Text(
                          '${formatBytes(world.size)} · ${formatRelativeTime(world.lastModified)}',
                        ),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            IconButton(
                              tooltip: '导出世界',
                              onPressed: () async {
                                final location = await getSaveLocation(
                                  suggestedName: '${world.name}.zip',
                                  acceptedTypeGroups: const [
                                    XTypeGroup(
                                      label: 'Minecraft 世界压缩包',
                                      extensions: ['zip'],
                                    ),
                                  ],
                                );
                                if (location == null || !context.mounted) {
                                  return;
                                }
                                try {
                                  final backup = await controller.backupWorld(
                                    instanceId,
                                    world.folder,
                                  );
                                  await File(backup).copy(location.path);
                                  if (context.mounted) {
                                    showToast(
                                      context,
                                      '世界已导出到 ${location.path}',
                                    );
                                  }
                                } catch (exception) {
                                  if (context.mounted) {
                                    showToast(
                                      context,
                                      exception.toString(),
                                      error: true,
                                    );
                                  }
                                }
                              },
                              icon: const Icon(Symbols.ios_share),
                            ),
                            IconButton(
                              tooltip: '备份世界',
                              onPressed: () async {
                                try {
                                  final path = await controller.backupWorld(
                                    instanceId,
                                    world.folder,
                                  );
                                  if (context.mounted) {
                                    showToast(context, '已备份到 $path');
                                  }
                                } catch (exception) {
                                  if (context.mounted) {
                                    showToast(
                                      context,
                                      exception.toString(),
                                      error: true,
                                    );
                                  }
                                }
                              },
                              icon: const Icon(Symbols.archive),
                            ),
                            IconButton(
                              tooltip: '删除',
                              onPressed: () async {
                                final confirmed = await confirmDialog(
                                  context,
                                  title: '删除世界「${world.name}」？',
                                  message: '该世界的所有区块与建筑都会被永久删除。',
                                  destructive: true,
                                  confirmLabel: '删除',
                                );
                                if (confirmed) {
                                  await controller.deleteWorld(
                                    instanceId,
                                    world.folder,
                                  );
                                  await onChanged();
                                }
                              },
                              icon: const Icon(Symbols.delete_outline),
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
}

class _ScreenshotsTab extends StatelessWidget {
  const _ScreenshotsTab({
    required this.controller,
    required this.instanceId,
    required this.gameDir,
    required this.screenshots,
    required this.onChanged,
  });

  final AppController controller;
  final String instanceId;
  final String gameDir;
  final List<ScreenshotVm> screenshots;
  final Future<void> Function() onChanged;

  Future<void> _delete(BuildContext context, ScreenshotVm shot) async {
    final confirmed = await confirmDialog(
      context,
      title: '删除截图「${shot.fileName}」？',
      message: '文件将永久删除，无法恢复。',
    );
    if (!confirmed || !context.mounted) return;
    try {
      await controller.deleteScreenshot(instanceId, shot.fileName);
      if (!context.mounted) return;
      await onChanged();
    } catch (exception) {
      if (context.mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Column(
      children: [
        _TabToolbar(
          title: '${screenshots.length} 张截图',
          actions: [
            OutlinedButton.icon(
              onPressed: gameDir.isEmpty
                  ? null
                  : () => controller.openPath('$gameDir/screenshots'),
              icon: const Icon(Symbols.folder_open),
              label: const Text('打开截图目录'),
            ),
          ],
        ),
        Expanded(
          child: screenshots.isEmpty
              ? const EmptyState(
                  icon: Symbols.photo_camera,
                  title: '还没有截图',
                  message: '在游戏内按 F2 截图后，会在这里显示。',
                )
              : GridView.builder(
                  padding: const EdgeInsets.fromLTRB(24, 8, 24, 24),
                  gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                    maxCrossAxisExtent: 320,
                    mainAxisExtent: 210,
                    crossAxisSpacing: 14,
                    mainAxisSpacing: 14,
                  ),
                  itemCount: screenshots.length,
                  itemBuilder: (context, index) {
                    final shot = screenshots[index];
                    return Card(
                      elevation: 0,
                      clipBehavior: Clip.antiAlias,
                      color: colors.surfaceContainerLow,
                      child: InkWell(
                        onTap: () => controller.openPath(shot.path),
                        child: Stack(
                          fit: StackFit.expand,
                          children: [
                            Image.file(
                              File(shot.path),
                              fit: BoxFit.cover,
                              cacheWidth: 640,
                              errorBuilder: (_, __, ___) => Center(
                                child: Icon(
                                  Symbols.broken_image,
                                  color: colors.onSurfaceVariant,
                                ),
                              ),
                            ),
                            Positioned(
                              left: 0,
                              right: 0,
                              bottom: 0,
                              child: Container(
                                padding: const EdgeInsets.fromLTRB(
                                  12,
                                  20,
                                  6,
                                  6,
                                ),
                                decoration: BoxDecoration(
                                  gradient: LinearGradient(
                                    begin: Alignment.topCenter,
                                    end: Alignment.bottomCenter,
                                    colors: [
                                      Colors.transparent,
                                      Colors.black.withValues(alpha: 0.72),
                                    ],
                                  ),
                                ),
                                child: Row(
                                  children: [
                                    Expanded(
                                      child: Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          Text(
                                            shot.fileName,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: const TextStyle(
                                              color: Colors.white,
                                              fontWeight: FontWeight.w600,
                                              fontSize: 12,
                                            ),
                                          ),
                                          Text(
                                            '${formatBytes(shot.size)} · ${formatRelativeTime(shot.lastModified)}',
                                            style: const TextStyle(
                                              color: Colors.white70,
                                              fontSize: 11,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                    IconButton(
                                      tooltip: '删除',
                                      onPressed: () => _delete(context, shot),
                                      icon: const Icon(
                                        Symbols.delete_outline,
                                        color: Colors.white,
                                        size: 20,
                                      ),
                                    ),
                                  ],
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
}

class _LogsTab extends StatefulWidget {
  const _LogsTab({
    required this.controller,
    required this.instanceId,
    required this.logPath,
    required this.revision,
  });

  final AppController controller;
  final String instanceId;
  final String logPath;
  final int revision;

  @override
  State<_LogsTab> createState() => _LogsTabState();
}

class _LogsTabState extends State<_LogsTab> {
  final _scroll = ScrollController();
  bool _uploading = false;

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _upload() async {
    if (_uploading) return;
    setState(() => _uploading = true);
    try {
      final url = await widget.controller.uploadLog(widget.instanceId);
      if (!mounted) return;
      await showDialog<void>(
        context: context,
        builder: (context) => AlertDialog(
          icon: const Icon(Symbols.cloud_done),
          title: const Text('日志已上传'),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const Text('可通过以下链接分享日志（由 mclo.gs 提供）：'),
              const SizedBox(height: 12),
              SelectableText(url),
            ],
          ),
          actions: [
            TextButton.icon(
              onPressed: () async {
                await Clipboard.setData(ClipboardData(text: url));
                if (context.mounted) {
                  showToast(context, '链接已复制');
                  Navigator.of(context).pop();
                }
              },
              icon: const Icon(Symbols.content_copy, size: 18),
              label: const Text('复制链接'),
            ),
            FilledButton.icon(
              onPressed: () {
                widget.controller.openPath(url);
                Navigator.of(context).pop();
              },
              icon: const Icon(Symbols.open_in_new, size: 18),
              label: const Text('打开'),
            ),
          ],
        ),
      );
    } catch (exception) {
      if (mounted) {
        showToast(context, exception.toString(), error: true);
      }
    } finally {
      if (mounted) setState(() => _uploading = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return AnimatedBuilder(
      animation: widget.controller,
      builder: (context, _) {
        final lines = widget.controller.logs[widget.instanceId] ?? const [];
        return Column(
          children: [
            _TabToolbar(
              title: '${lines.length} 行',
              actions: [
                IconButton.filledTonal(
                  tooltip: '刷新日志',
                  onPressed: () =>
                      widget.controller.loadLogs(widget.instanceId),
                  icon: const Icon(Symbols.refresh),
                ),
                const SizedBox(width: 8),
                OutlinedButton.icon(
                  onPressed: _uploading ? null : _upload,
                  icon: _uploading
                      ? const SizedBox(
                          width: 16,
                          height: 16,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(Symbols.cloud_upload),
                  label: Text(_uploading ? '上传中…' : '上传日志'),
                ),
                const SizedBox(width: 8),
                OutlinedButton.icon(
                  onPressed: widget.logPath.isEmpty
                      ? null
                      : () => widget.controller.openPath(widget.logPath),
                  icon: const Icon(Symbols.open_in_new),
                  label: const Text('打开日志文件'),
                ),
                const SizedBox(width: 8),
                OutlinedButton.icon(
                  onPressed: () =>
                      widget.controller.clearLogs(widget.instanceId),
                  icon: const Icon(Symbols.delete_sweep),
                  label: const Text('清空'),
                ),
              ],
            ),
            Expanded(
              child: Container(
                margin: const EdgeInsets.fromLTRB(24, 0, 24, 24),
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: colors.surfaceContainerHighest,
                  borderRadius: BorderRadius.circular(16),
                ),
                child: lines.isEmpty
                    ? const Center(child: Text('暂无日志，启动游戏后会实时显示'))
                    : Scrollbar(
                        controller: _scroll,
                        child: ListView.builder(
                          controller: _scroll,
                          itemCount: lines.length,
                          itemBuilder: (context, index) {
                            final line = lines[index];
                            final lower = line.toLowerCase();
                            final color =
                                lower.contains('error') ||
                                    lower.contains('exception')
                                ? colors.error
                                : lower.contains('warn')
                                ? Colors.orange
                                : colors.onSurface;
                            return SelectableText(
                              line,
                              style: TextStyle(
                                fontFamily: 'monospace',
                                fontSize: 12,
                                height: 1.5,
                                color: color,
                              ),
                            );
                          },
                        ),
                      ),
              ),
            ),
          ],
        );
      },
    );
  }
}

class _TabToolbar extends StatelessWidget {
  const _TabToolbar({required this.title, required this.actions});

  final String title;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 16, 24, 12),
      child: Row(
        children: [
          Text(
            title,
            style: Theme.of(context).textTheme.titleMedium?.copyWith(
              fontWeight: FontWeight.w700,
              color: colors.onSurfaceVariant,
            ),
          ),
          const Spacer(),
          ...actions,
        ],
      ),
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
  static const _loaders = [
    ('', '原版'),
    ('fabric', 'Fabric'),
    ('quilt', 'Quilt'),
    ('forge', 'Forge'),
    ('neoforge', 'NeoForge'),
    ('legacyfabric', 'Legacy Fabric'),
  ];

  List<VersionVm> _versions = const [];
  List<LoaderBuildVm> _builds = const [];
  String? _version;
  late String _loaderKind = widget.currentLoader;
  String _loaderBuild = '';
  bool _loading = true;
  bool _loadingBuilds = false;
  String? _error;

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
      );
      if (!mounted) return;
      setState(() {
        _versions = versions;
        if (!versions.any((item) => item.id == _version)) {
          _version = versions.isEmpty ? null : versions.first.id;
        }
        _loading = false;
      });
      await _loadBuilds(initial: widget.currentBuild);
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
  }

  Future<void> _loadBuilds({String? initial}) async {
    final version = _version;
    if (version == null || _loaderKind.isEmpty) {
      if (mounted) {
        setState(() {
          _builds = const [];
          _loaderBuild = '';
          _loadingBuilds = false;
        });
      }
      return;
    }
    setState(() {
      _loadingBuilds = true;
      _builds = const [];
      _loaderBuild = '';
    });
    try {
      final builds = await widget.controller.loaderBuilds(_loaderKind, version);
      if (!mounted) return;
      final preferred = initial ?? widget.currentBuild;
      setState(() {
        _builds = builds;
        _loadingBuilds = false;
        _loaderBuild = builds.any((item) => item.version == preferred)
            ? preferred
            : (builds.isEmpty ? '' : builds.first.version);
      });
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loadingBuilds = false;
        _builds = const [];
        _error = '加载器版本获取失败：$exception';
      });
    }
  }

  void _submit() {
    final version = _version;
    if (version == null) return;
    if (_loaderKind.isNotEmpty && _loaderBuild.isEmpty) {
      setState(() => _error = '请选择加载器版本');
      return;
    }
    Navigator.of(context).pop(
      _VersionChoice(
        version: version,
        loaderKind: _loaderKind,
        loaderBuild: _loaderBuild,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Dialog(
      clipBehavior: Clip.antiAlias,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(26),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Container(
                    width: 46,
                    height: 46,
                    decoration: BoxDecoration(
                      color: colors.primaryContainer,
                      borderRadius: BorderRadius.circular(14),
                    ),
                    child: Icon(
                      Symbols.upgrade,
                      color: colors.onPrimaryContainer,
                    ),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          '更改游戏版本',
                          style: Theme.of(context).textTheme.titleLarge
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                        Text(
                          '缺失的文件会自动补全',
                          style: TextStyle(color: colors.onSurfaceVariant),
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    onPressed: () => Navigator.of(context).pop(),
                    icon: const Icon(Symbols.close),
                  ),
                ],
              ),
              const SizedBox(height: 22),
              if (_error != null) ErrorBanner(message: _error!),
              if (_loading)
                const Padding(
                  padding: EdgeInsets.symmetric(vertical: 30),
                  child: Center(child: CircularProgressIndicator()),
                )
              else ...[
                DropdownButtonFormField<String>(
                  initialValue: _version,
                  isExpanded: true,
                  decoration: const InputDecoration(
                    labelText: 'Minecraft 版本',
                    prefixIcon: Icon(Symbols.deployed_code),
                    border: OutlineInputBorder(),
                  ),
                  items: _versions
                      .map(
                        (version) => DropdownMenuItem(
                          value: version.id,
                          child: Text(version.id),
                        ),
                      )
                      .toList(),
                  onChanged: (value) {
                    setState(() => _version = value);
                    _loadBuilds();
                  },
                ),
                const SizedBox(height: 16),
                DropdownButtonFormField<String>(
                  initialValue: _loaderKind,
                  isExpanded: true,
                  decoration: const InputDecoration(
                    labelText: '模组加载器',
                    border: OutlineInputBorder(),
                  ),
                  items: _loaders
                      .map(
                        (entry) => DropdownMenuItem(
                          value: entry.$1,
                          child: Text(entry.$2),
                        ),
                      )
                      .toList(),
                  onChanged: (value) {
                    setState(() => _loaderKind = value ?? '');
                    _loadBuilds();
                  },
                ),
                if (_loaderKind.isNotEmpty) ...[
                  const SizedBox(height: 16),
                  if (_loadingBuilds)
                    const LinearProgressIndicator()
                  else
                    DropdownButtonFormField<String>(
                      initialValue: _loaderBuild.isEmpty ? null : _loaderBuild,
                      isExpanded: true,
                      decoration: const InputDecoration(
                        labelText: '加载器版本',
                        prefixIcon: Icon(Symbols.build),
                        border: OutlineInputBorder(),
                      ),
                      items: _builds
                          .map(
                            (build) => DropdownMenuItem(
                              value: build.version,
                              child: Text(build.version),
                            ),
                          )
                          .toList(),
                      onChanged: (value) =>
                          setState(() => _loaderBuild = value ?? ''),
                    ),
                ],
                const SizedBox(height: 20),
                Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    color: colors.surfaceContainerHighest,
                    borderRadius: BorderRadius.circular(14),
                  ),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Icon(
                        Symbols.info,
                        size: 18,
                        color: colors.onSurfaceVariant,
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Text(
                          '旧版本的世界与 Mod 会保留，但可能不兼容新版本。',
                          style: TextStyle(
                            color: colors.onSurfaceVariant,
                            height: 1.4,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 22),
                Row(
                  children: [
                    const Spacer(),
                    TextButton(
                      onPressed: () => Navigator.of(context).pop(),
                      child: const Text('取消'),
                    ),
                    const SizedBox(width: 8),
                    FilledButton.icon(
                      onPressed: _submit,
                      icon: const Icon(Symbols.check),
                      label: const Text('应用并安装'),
                    ),
                  ],
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
