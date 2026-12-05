import 'package:m3e_core/m3e_core.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:material_ui/material_ui.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/widgets.dart';

class _LoaderOption {
  const _LoaderOption(this.kind, this.label, this.icon);

  final String kind;
  final String label;
  final IconData icon;
}

const _loaderOptions = <_LoaderOption>[
  _LoaderOption('', 'Minecraft', Symbols.terrain),
  _LoaderOption('fabric', 'Fabric', Symbols.extension),
  _LoaderOption('quilt', 'Quilt', Symbols.grid_view),
  _LoaderOption('forge', 'Forge', Symbols.handyman),
  _LoaderOption('neoforge', 'NeoForge', Symbols.auto_awesome),
  _LoaderOption('legacyfabric', 'Legacy Fabric', Symbols.history),
];

class CreateInstancePage extends StatefulWidget {
  const CreateInstancePage({
    super.key,
    required this.controller,
    required this.initialVersion,
    required this.onCancel,
    required this.onCreated,
  });

  final AppController controller;
  final String? initialVersion;
  final VoidCallback onCancel;
  final ValueChanged<InstanceVm> onCreated;

  @override
  State<CreateInstancePage> createState() => _CreateInstancePageState();
}

class _CreateInstancePageState extends State<CreateInstancePage> {
  final _name = TextEditingController();
  bool _nameTouched = false;

  List<LoaderBuildVm> _builds = const [];
  String _loaderKind = '';
  String _loaderBuild = '';
  int _memory = 4096;
  bool _loadingBuilds = false;
  bool _submitting = false;
  String? _error;
  int _buildRequest = 0;

  String? get _version => widget.initialVersion;

  @override
  void initState() {
    super.initState();
    _memory = widget.controller.settings.defaultMemoryMb.clamp(1024, 32768);
    _suggestName();
  }

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _suggestName() {
    if (_nameTouched) return;
    final version = _version;
    if (version == null) return;
    final loader = _loaderOptions
        .firstWhere(
          (entry) => entry.kind == _loaderKind,
          orElse: () => _loaderOptions.first,
        )
        .label;
    _name.text = _loaderKind.isEmpty ? version : '$version-$loader';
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
      });
      if (mounted) {
        showToast(context, '加载器版本获取失败：$exception', error: true);
      }
    }
  }

  void _selectLoader(String kind) {
    if (_loaderKind == kind) return;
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
      setState(() => _error = '缺少 Minecraft 版本');
      return;
    }
    if (name.isEmpty) {
      setState(() => _error = '请输入游戏实例名称');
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
    final version = _version;
    return Column(
      children: [
        Expanded(
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(28, 22, 28, 120),
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 900),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (_error != null) ...[
                      ErrorBanner(message: _error!),
                      const SizedBox(height: 16),
                    ],
                    Material(
                      color: colors.surfaceContainerLow,
                      borderRadius: BorderRadius.circular(22),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 22,
                          vertical: 16,
                        ),
                        child: Row(
                          children: [
                            SizedBox(
                              width: 110,
                              child: Text(
                                '游戏实例名称',
                                style: TextStyle(
                                  color: colors.onSurfaceVariant,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ),
                            Expanded(
                              child: TextField(
                                controller: _name,
                                onChanged: (value) =>
                                    _nameTouched = value.trim().isNotEmpty,
                                decoration: InputDecoration(
                                  isDense: true,
                                  hintText: '输入实例名称',
                                  fillColor: colors.surfaceContainerHighest
                                      .withValues(alpha: 0.5),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(height: 24),
                    Text(
                      '选择要安装的内容',
                      style: Theme.of(context).textTheme.titleLarge?.copyWith(
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const SizedBox(height: 4),
                    Text(
                      'Minecraft ${version ?? ''}',
                      style: TextStyle(color: colors.onSurfaceVariant),
                    ),
                    const SizedBox(height: 16),
                    LayoutBuilder(
                      builder: (context, constraints) {
                        final columns = (constraints.maxWidth / 220)
                            .floor()
                            .clamp(2, 4);
                        return GridView.count(
                          crossAxisCount: columns,
                          shrinkWrap: true,
                          physics: const NeverScrollableScrollPhysics(),
                          mainAxisSpacing: 14,
                          crossAxisSpacing: 14,
                          childAspectRatio: 1.18,
                          children: [
                            _LoaderCard(
                              option: _loaderOptions.first,
                              version: version ?? '',
                              selected: _loaderKind.isEmpty,
                              subtitle: version ?? '',
                              enabled: true,
                              onTap: () => _selectLoader(''),
                            ),
                            for (final option in _loaderOptions.skip(1))
                              _LoaderCard(
                                option: option,
                                version: option.label,
                                selected: _loaderKind == option.kind,
                                subtitle: _loadingBuilds &&
                                        _loaderKind == option.kind
                                    ? '正在获取版本…'
                                    : (_loaderKind == option.kind &&
                                              _loaderBuild.isNotEmpty
                                          ? _loaderBuild
                                          : '最新版本'),
                                enabled: true,
                                onTap: () => _selectLoader(option.kind),
                              ),
                          ],
                        );
                      },
                    ),
                    if (_loaderKind.isNotEmpty && !_loadingBuilds) ...[
                      const SizedBox(height: 18),
                      Row(
                        children: [
                          const Text('加载器版本'),
                          const SizedBox(width: 14),
                          SizedBox(
                            width: 280,
                            child: DropdownButtonFormField<String>(
                              initialValue:
                                  _loaderBuild.isEmpty ? null : _loaderBuild,
                              isExpanded: true,
                              decoration: const InputDecoration(isDense: true),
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
                          ),
                          const Spacer(),
                          Text(
                            '${_builds.length} 个可用版本',
                            style: TextStyle(
                              color: colors.onSurfaceVariant,
                              fontSize: 12,
                            ),
                          ),
                        ],
                      ),
                    ],
                    const SizedBox(height: 18),
                    Row(
                      children: [
                        const Text('最大内存'),
                        const SizedBox(width: 14),
                        Expanded(
                          child: M3ESlider(
                            value: _memory.toDouble(),
                            min: 1024,
                            max: 32768,
                            divisions: 62,
                            onChanged: (value) => setState(
                              () => _memory = (value / 512).round() * 512,
                            ),
                          ),
                        ),
                        SizedBox(
                          width: 66,
                          child: Text(
                            _formatMemory(_memory),
                            textAlign: TextAlign.right,
                            style: TextStyle(
                              color: colors.primary,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 10),
                    Text(
                      '游戏文件、Java 运行时与加载器会按需下载，并隔离存放在独立目录中。',
                      style: TextStyle(
                        color: colors.onSurfaceVariant,
                        fontSize: 12.5,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        Container(
          padding: const EdgeInsets.fromLTRB(28, 12, 28, 16),
          decoration: BoxDecoration(
            color: colors.surface,
            border: Border(
              top: BorderSide(
                color: colors.outlineVariant.withValues(alpha: 0.4),
              ),
            ),
          ),
          child: Row(
            children: [
              TextButton(
                onPressed: _submitting ? null : widget.onCancel,
                child: const Text('取消'),
              ),
              const Spacer(),
              SizedBox(
                width: 220,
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
                  label: Text(_submitting ? '正在创建…' : '安装'),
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

class _LoaderCard extends StatelessWidget {
  const _LoaderCard({
    required this.option,
    required this.version,
    required this.selected,
    required this.subtitle,
    required this.enabled,
    required this.onTap,
  });

  final _LoaderOption option;
  final String version;
  final bool selected;
  final String subtitle;
  final bool enabled;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Material(
      color: Colors.transparent,
      borderRadius: BorderRadius.circular(20),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: enabled ? onTap : null,
        hoverColor: colors.surfaceContainerHighest.withValues(alpha: 0.5),
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 220),
          curve: Curves.easeOutCubic,
          decoration: BoxDecoration(
            color: selected
                ? colors.primaryContainer.withValues(alpha: 0.65)
                : colors.surfaceContainerLow,
            borderRadius: BorderRadius.circular(20),
            border: Border.all(
              color: selected ? colors.primary : Colors.transparent,
              width: 1.8,
            ),
          ),
          padding: const EdgeInsets.all(16),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              Container(
                width: 52,
                height: 52,
                decoration: BoxDecoration(
                  color: selected
                      ? colors.primary
                      : colors.secondaryContainer,
                  borderRadius: BorderRadius.circular(16),
                ),
                child: Icon(
                  option.icon,
                  size: 28,
                  color: selected
                      ? colors.onPrimary
                      : colors.onSecondaryContainer,
                ),
              ),
              const SizedBox(height: 10),
              Text(
                option.label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontWeight: FontWeight.w700),
              ),
              const SizedBox(height: 2),
              Text(
                subtitle.isEmpty ? version : subtitle,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textAlign: TextAlign.center,
                style: TextStyle(
                  fontSize: 11.5,
                  color: colors.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
