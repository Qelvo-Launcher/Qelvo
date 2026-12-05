import 'package:m3e_core/m3e_core.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:material_ui/material_ui.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/widgets.dart';

class CreateInstancePage extends StatefulWidget {
  const CreateInstancePage({
    super.key,
    required this.controller,
    required this.onCancel,
    required this.onCreated,
  });

  final AppController controller;
  final VoidCallback onCancel;
  final ValueChanged<InstanceVm> onCreated;

  @override
  State<CreateInstancePage> createState() => _CreateInstancePageState();
}

class _CreateInstancePageState extends State<CreateInstancePage> {
  static const _loaders = [
    ('', '原版'),
    ('fabric', 'Fabric'),
    ('quilt', 'Quilt'),
    ('forge', 'Forge'),
    ('neoforge', 'NeoForge'),
    ('legacyfabric', 'Legacy'),
  ];

  final _search = TextEditingController();
  final _name = TextEditingController();
  bool _nameTouched = false;

  List<VersionVm> _versions = const [];
  List<LoaderBuildVm> _builds = const [];
  String? _version;
  String _loaderKind = '';
  String _loaderBuild = '';
  int _memory = 4096;
  bool _loadingVersions = true;
  bool _loadingBuilds = false;
  bool _submitting = false;
  String? _error;
  int _buildRequest = 0;

  @override
  void initState() {
    super.initState();
    _memory = widget.controller.settings.defaultMemoryMb.clamp(1024, 32768);
    _search.addListener(() => setState(() {}));
    _loadVersions();
  }

  @override
  void dispose() {
    _search.dispose();
    _name.dispose();
    super.dispose();
  }

  List<VersionVm> get _filteredVersions {
    final query = _search.text.trim().toLowerCase();
    if (query.isEmpty) return _versions;
    return _versions
        .where((version) => version.id.toLowerCase().contains(query))
        .toList(growable: false);
  }

  Future<void> _loadVersions() async {
    try {
      final versions = await widget.controller.versions(
        snapshots: widget.controller.settings.showSnapshots,
        old: widget.controller.settings.showOldVersions,
      );
      if (!mounted) return;
      final initial =
          versions.where((version) => version.kind == 'release').firstOrNull ??
          versions.firstOrNull;
      setState(() {
        _versions = versions;
        _loadingVersions = false;
        _version ??= initial?.id;
      });
      _suggestName();
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loadingVersions = false;
        _error = exception.toString();
      });
    }
  }

  Future<void> _loadBuilds() async {
    final version = _version;
    final request = ++_buildRequest;
    if (version == null || _loaderKind.isEmpty) {
      setState(() {
        _builds = const [];
        _loaderBuild = '';
        _loadingBuilds = false;
      });
      return;
    }
    setState(() {
      _loadingBuilds = true;
      _builds = const [];
      _loaderBuild = '';
    });
    try {
      final builds = await widget.controller.loaderBuilds(_loaderKind, version);
      if (!mounted || request != _buildRequest) return;
      setState(() {
        _builds = builds;
        _loadingBuilds = false;
        _loaderBuild = builds.isEmpty ? '' : builds.first.version;
      });
    } catch (exception) {
      if (!mounted || request != _buildRequest) return;
      setState(() {
        _loadingBuilds = false;
        _builds = const [];
        _error = '加载器版本获取失败：$exception';
      });
    }
  }

  void _suggestName() {
    if (_nameTouched) return;
    final version = _version;
    if (version == null) return;
    final loader = _loaders
        .firstWhere(
          (entry) => entry.$1 == _loaderKind,
          orElse: () => const ('', '原版'),
        )
        .$2;
    _name.text = _loaderKind.isEmpty ? version : '$version $loader';
  }

  void _selectVersion(String version) {
    setState(() {
      _version = version;
      _error = null;
    });
    _suggestName();
    _loadBuilds();
  }

  void _selectLoader(String kind) {
    setState(() {
      _loaderKind = kind;
      _error = null;
    });
    _suggestName();
    _loadBuilds();
  }

  Future<void> _install() async {
    if (_submitting) return;
    final version = _version;
    final name = _name.text.trim();
    if (version == null) {
      setState(() => _error = '请选择一个 Minecraft 版本');
      return;
    }
    if (name.isEmpty) {
      setState(() => _error = '请输入游戏名称');
      return;
    }
    if (_loaderKind.isNotEmpty && _loaderBuild.isEmpty && !_loadingBuilds) {
      setState(() => _error = '请选择加载器版本');
      return;
    }
    setState(() {
      _submitting = true;
      _error = null;
    });
    try {
      final instance = await widget.controller.createInstance(
        name: name,
        version: version,
        loaderKind: _loaderKind,
        loaderBuild: _loaderBuild,
        memoryMaxMb: _memory,
      );
      if (!mounted) return;
      widget.onCreated(instance);
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _submitting = false;
        _error = exception.toString();
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final versions = _filteredVersions;
    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 14, 24, 12),
          child: Row(
            children: [
              IconButton(
                tooltip: '返回',
                onPressed: widget.onCancel,
                icon: const Icon(Symbols.arrow_back),
              ),
              const SizedBox(width: 6),
              Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    '安装新游戏',
                    style: Theme.of(context).textTheme.headlineSmall?.copyWith(
                      fontWeight: FontWeight.w800,
                      letterSpacing: -0.3,
                    ),
                  ),
                  Text(
                    '选择版本与加载器，Qelvo 会自动完成下载和配置',
                    style: TextStyle(color: colors.onSurfaceVariant),
                  ),
                ],
              ),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SizedBox(
                width: 300,
                child: Column(
                  children: [
                    Padding(
                      padding: const EdgeInsets.fromLTRB(14, 14, 14, 8),
                      child: TextField(
                        controller: _search,
                        decoration: const InputDecoration(
                          isDense: true,
                          hintText: '搜索版本',
                          prefixIcon: Icon(Symbols.search, size: 20),
                        ),
                      ),
                    ),
                    Expanded(
                      child: _loadingVersions
                          ? const Center(
                              child: M3ECircularWavyProgressIndicator(),
                            )
                          : versions.isEmpty
                          ? const EmptyState(
                              icon: Symbols.search_off,
                              title: '没有匹配的版本',
                              message: '尝试更换搜索关键词。',
                            )
                          : M3ESegmentedList.builder(
                              itemCount: versions.length,
                              margin: const EdgeInsets.fromLTRB(12, 4, 12, 16),
                              padding: const EdgeInsets.symmetric(
                                horizontal: 12,
                                vertical: 10,
                              ),
                              outerRadius: 14,
                              innerRadius: 4,
                              gap: 2,
                              isSelected: (index) =>
                                  versions[index].id == _version,
                              selectedColor: colors.secondaryContainer,
                              onTap: (index) =>
                                  _selectVersion(versions[index].id),
                              itemBuilder: (context, index) {
                                final version = versions[index];
                                return Row(
                                  children: [
                                    Expanded(
                                      child: Text(
                                        version.id,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: const TextStyle(
                                          fontWeight: FontWeight.w600,
                                          fontSize: 13,
                                        ),
                                      ),
                                    ),
                                    const SizedBox(width: 6),
                                    _VersionKindBadge(kind: version.kind),
                                  ],
                                );
                              },
                            ),
                    ),
                  ],
                ),
              ),
              VerticalDivider(
                width: 1,
                color: colors.outlineVariant.withValues(alpha: 0.35),
              ),
              Expanded(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.fromLTRB(32, 26, 32, 40),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 620),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        if (_error != null) ...[
                          ErrorBanner(message: _error!),
                          const SizedBox(height: 18),
                        ],
                        const _FormLabel('游戏名称'),
                        const SizedBox(height: 8),
                        TextField(
                          controller: _name,
                          onChanged: (value) =>
                              _nameTouched = value.trim().isNotEmpty,
                          decoration: const InputDecoration(
                            hintText: '给这个游戏起个名字',
                            prefixIcon: Icon(Symbols.edit),
                          ),
                        ),
                        const SizedBox(height: 24),
                        const _FormLabel('Minecraft 版本'),
                        const SizedBox(height: 8),
                        Container(
                          width: double.infinity,
                          padding: const EdgeInsets.symmetric(
                            horizontal: 16,
                            vertical: 14,
                          ),
                          decoration: BoxDecoration(
                            color: colors.surfaceContainerHighest.withValues(
                              alpha: 0.55,
                            ),
                            borderRadius: BorderRadius.circular(14),
                          ),
                          child: Row(
                            children: [
                              Icon(
                                Symbols.deployed_code,
                                size: 20,
                                color: colors.onSurfaceVariant,
                              ),
                              const SizedBox(width: 10),
                              Text(
                                _version ?? '从左侧选择一个版本',
                                style: const TextStyle(
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(height: 24),
                        const _FormLabel('模组加载器'),
                        const SizedBox(height: 10),
                        M3ESegmentedRow(
                          selectionMode: M3ESelectionMode.single,
                          selectedIndices: {
                            _loaders.indexWhere(
                              (entry) => entry.$1 == _loaderKind,
                            ),
                          },
                          onSelectionChanged: (indices) {
                            final index = indices.firstOrNull;
                            if (index == null) return;
                            _selectLoader(_loaders[index].$1);
                          },
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 10,
                          ),
                          children: [
                            for (final entry in _loaders.take(3))
                              Text(
                                entry.$2,
                                style: const TextStyle(fontSize: 12.5),
                              ),
                          ],
                        ),
                        const SizedBox(height: 6),
                        M3ESegmentedRow(
                          selectionMode: M3ESelectionMode.single,
                          selectedIndices: {
                            _loaders.indexWhere(
                                  (entry) => entry.$1 == _loaderKind,
                                ) -
                                3,
                          },
                          onSelectionChanged: (indices) {
                            final index = indices.firstOrNull;
                            if (index == null) return;
                            _selectLoader(_loaders[index + 3].$1);
                          },
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 10,
                          ),
                          children: [
                            for (final entry in _loaders.skip(3))
                              Text(
                                entry.$2,
                                style: const TextStyle(fontSize: 12.5),
                              ),
                          ],
                        ),
                        if (_loaderKind.isNotEmpty) ...[
                          const SizedBox(height: 20),
                          const _FormLabel('加载器版本'),
                          const SizedBox(height: 8),
                          if (_loadingBuilds)
                            const Padding(
                              padding: EdgeInsets.symmetric(vertical: 10),
                              child: M3ELinearWavyProgressIndicator(value: null),
                            )
                          else
                            DropdownButtonFormField<String>(
                              initialValue: _loaderBuild.isEmpty
                                  ? null
                                  : _loaderBuild,
                              isExpanded: true,
                              decoration: const InputDecoration(
                                isDense: true,
                                prefixIcon: Icon(Symbols.build),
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
                        const SizedBox(height: 24),
                        Row(
                          children: [
                            const _FormLabel('最大内存'),
                            const Spacer(),
                            Text(
                              _formatMemory(_memory),
                              style: TextStyle(
                                color: colors.primary,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                          ],
                        ),
                        M3ESlider(
                          value: _memory.toDouble(),
                          min: 1024,
                          max: 32768,
                          divisions: 62,
                          onChanged: (value) => setState(
                            () => _memory = (value / 512).round() * 512,
                          ),
                        ),
                        const SizedBox(height: 16),
                        Container(
                          padding: const EdgeInsets.all(16),
                          decoration: BoxDecoration(
                            color: colors.surfaceContainerHighest.withValues(
                              alpha: 0.45,
                            ),
                            borderRadius: BorderRadius.circular(16),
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
                                  '游戏文件、Java 运行时与加载器会按需下载，并隔离存放在独立目录中。',
                                  style: TextStyle(
                                    color: colors.onSurfaceVariant,
                                    height: 1.45,
                                    fontSize: 12.5,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(height: 24),
                        SizedBox(
                          width: double.infinity,
                          child: M3EButton.icon(
                            onPressed: _submitting ? null : _install,
                            enabled: !_submitting,
                            size: M3EButtonSize.md,
                            icon: _submitting
                                ? const SizedBox(
                                    width: 18,
                                    height: 18,
                                    child: M3ECircularWavyProgressIndicator(
                                      strokeWidth: 2,
                                    ),
                                  )
                                : const Icon(Symbols.download),
                            label: Text(_submitting ? '正在创建…' : '安装游戏'),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  String _formatMemory(int mb) {
    final gb = mb / 1024;
    return gb == gb.roundToDouble()
        ? '${gb.round()} GB'
        : '${gb.toStringAsFixed(1)} GB';
  }
}

class _VersionKindBadge extends StatelessWidget {
  const _VersionKindBadge({required this.kind});

  final String kind;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final snapshot = kind == 'snapshot';
    final old = kind == 'old_beta' || kind == 'old_alpha';
    final tint = snapshot
        ? colors.tertiary
        : old
        ? colors.outline
        : colors.primary;
    final label = snapshot
        ? '快照'
        : old
        ? '远古'
        : '正式';
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.13),
        borderRadius: BorderRadius.circular(999),
      ),
      child: Text(
        label,
        style: TextStyle(
          fontSize: 9.5,
          fontWeight: FontWeight.w700,
          color: tint,
        ),
      ),
    );
  }
}

class _FormLabel extends StatelessWidget {
  const _FormLabel(this.label);

  final String label;

  @override
  Widget build(BuildContext context) {
    return Text(
      label,
      style: Theme.of(context).textTheme.labelLarge?.copyWith(
        fontWeight: FontWeight.w700,
      ),
    );
  }
}
