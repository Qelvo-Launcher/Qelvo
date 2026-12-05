import 'package:material_3_expressive/material_3_expressive.dart';
import 'package:material_ui/material_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/widgets.dart';

class CreateInstanceDialog extends StatefulWidget {
  const CreateInstanceDialog({super.key, required this.controller});

  final AppController controller;

  @override
  State<CreateInstanceDialog> createState() => _CreateInstanceDialogState();
}

class _CreateInstanceDialogState extends State<CreateInstanceDialog> {
  final _name = TextEditingController();
  final _nameFocus = FocusNode();

  List<VersionVm> _versions = const [];
  List<LoaderBuildVm> _builds = const [];
  String? _version;
  String _loaderKind = '';
  String _loaderBuild = '';
  int _memory = 4096;
  bool _loadingVersions = true;
  bool _loadingBuilds = false;
  bool _submitting = false;
  bool _nameTouched = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _memory = widget.controller.settings.defaultMemoryMb.clamp(1024, 16384);
    _name.addListener(() {
      if (_nameFocus.hasFocus) _nameTouched = true;
    });
    _loadVersions();
  }

  @override
  void dispose() {
    _name.dispose();
    _nameFocus.dispose();
    super.dispose();
  }

  Future<void> _loadVersions() async {
    try {
      final versions = await widget.controller.versions(
        snapshots: widget.controller.settings.showSnapshots,
      );
      if (!mounted) return;
      setState(() {
        _versions = versions;
        _loadingVersions = false;
        final releases = versions.where((version) => version.kind == 'release');
        final latest = releases.isEmpty ? null : releases.first;
        _version = latest?.id;
        if (!_nameTouched && latest != null) {
          _name.text = 'Minecraft ${latest.id}';
        }
      });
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
    if (version == null || _loaderKind.isEmpty) {
      setState(() => _builds = const []);
      return;
    }
    setState(() {
      _loadingBuilds = true;
      _builds = const [];
      _loaderBuild = '';
    });
    try {
      final builds = await widget.controller.loaderBuilds(
        _loaderKind,
        version,
      );
      if (!mounted) return;
      setState(() {
        _builds = builds;
        _loadingBuilds = false;
        if (builds.isNotEmpty) {
          _loaderBuild = builds.first.version;
        }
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

  Future<void> _submit() async {
    if (_submitting) return;
    final name = _name.text.trim();
    final version = _version;
    if (name.isEmpty) {
      setState(() => _error = '请输入实例名称');
      return;
    }
    if (version == null) {
      setState(() => _error = '请选择一个 Minecraft 版本');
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
      Navigator.of(context).pop(instance);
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
    final colors = M3ETheme.of(context).colorScheme;
    return Dialog(
      clipBehavior: Clip.antiAlias,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560, maxHeight: 720),
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(28),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Container(
                    width: 48,
                    height: 48,
                    decoration: BoxDecoration(
                      color: colors.primaryContainer,
                      borderRadius: BorderRadius.circular(16),
                    ),
                    child: Icon(
                      Symbols.add_box,
                      color: colors.onPrimaryContainer,
                    ),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          '创建实例',
                          style: Theme.of(context).textTheme.headlineSmall
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                        Text(
                          '选择版本与加载器，Qelvo 会在后台完成安装',
                          style: Theme.of(context).textTheme.bodyMedium
                              ?.copyWith(color: colors.onSurfaceVariant),
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    onPressed: _submitting
                        ? null
                        : () => Navigator.of(context).pop(),
                    icon: const Icon(Symbols.close),
                  ),
                ],
              ),
              const SizedBox(height: 24),
              if (_error != null) ErrorBanner(message: _error!),
              TextField(
                controller: _name,
                focusNode: _nameFocus,
                autofocus: true,
                decoration: const InputDecoration(
                  labelText: '实例名称',
                  prefixIcon: Icon(Symbols.label),
                  border: OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 18),
              if (_loadingVersions)
                const Padding(
                  padding: EdgeInsets.symmetric(vertical: 24),
                  child: Center(
                    child: Column(
                      children: [
                        CircularProgressIndicator(),
                        SizedBox(height: 12),
                        Text('正在获取 Minecraft 版本列表…'),
                      ],
                    ),
                  ),
                )
              else
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(
                      flex: 3,
                      child: DropdownButtonFormField<String>(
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
                                child: Row(
                                  children: [
                                    Expanded(child: Text(version.id)),
                                    if (version.kind != 'release')
                                      Text(
                                        version.kind == 'snapshot'
                                            ? '快照'
                                            : version.kind,
                                        style: TextStyle(
                                          color: colors.onSurfaceVariant,
                                          fontSize: 12,
                                        ),
                                      ),
                                  ],
                                ),
                              ),
                            )
                            .toList(),
                        onChanged: (value) {
                          setState(() {
                            _version = value;
                            if (!_nameTouched && value != null) {
                              _name.text = 'Minecraft $value';
                            }
                          });
                          _loadBuilds();
                        },
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      flex: 2,
                      child: DropdownButtonFormField<String>(
                        initialValue: _loaderKind,
                        isExpanded: true,
                        decoration: const InputDecoration(
                          labelText: '加载器',
                          border: OutlineInputBorder(),
                        ),
                        items: const [
                          DropdownMenuItem(value: '', child: Text('原版')),
                          DropdownMenuItem(value: 'fabric', child: Text('Fabric')),
                          DropdownMenuItem(value: 'quilt', child: Text('Quilt')),
                          DropdownMenuItem(value: 'forge', child: Text('Forge')),
                          DropdownMenuItem(
                            value: 'neoforge',
                            child: Text('NeoForge'),
                          ),
                          DropdownMenuItem(
                            value: 'legacyfabric',
                            child: Text('Legacy Fabric'),
                          ),
                        ],
                        onChanged: (value) {
                          setState(() => _loaderKind = value ?? '');
                          _loadBuilds();
                        },
                      ),
                    ),
                  ],
                ),
              if (_loaderKind.isNotEmpty) ...[
                const SizedBox(height: 18),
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
                            child: Text(
                              '${build.version}${build.stable ? '' : '（测试）'}',
                            ),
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
                  const Icon(Symbols.memory, size: 20),
                  const SizedBox(width: 8),
                  const Text('最大内存'),
                  const Spacer(),
                  Text(
                    _memory >= 1024
                        ? '${(_memory / 1024).toStringAsFixed(_memory % 1024 == 0 ? 0 : 1)} GB'
                        : '$_memory MB',
                    style: Theme.of(context).textTheme.titleMedium?.copyWith(
                      fontWeight: FontWeight.w700,
                      color: colors.primary,
                    ),
                  ),
                ],
              ),
              Slider(
                value: _memory.toDouble(),
                min: 1024,
                max: 16384,
                divisions: 30,
                onChanged: (value) =>
                    setState(() => _memory = (value / 512).round() * 512),
              ),
              const SizedBox(height: 12),
              Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: colors.surfaceContainerHighest,
                  borderRadius: BorderRadius.circular(14),
                ),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Icon(Symbols.info, size: 18, color: colors.onSurfaceVariant),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        '创建后会自动下载游戏文件、资源与 Java 运行时，可能占用数 GB 磁盘空间。',
                        style: Theme.of(context).textTheme.bodySmall?.copyWith(
                          color: colors.onSurfaceVariant,
                          height: 1.4,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 24),
              Row(
                children: [
                  const Spacer(),
                  TextButton(
                    onPressed: _submitting
                        ? null
                        : () => Navigator.of(context).pop(),
                    child: const Text('取消'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton.icon(
                    onPressed: _submitting || _loadingVersions ? null : _submit,
                    icon: _submitting
                        ? const SizedBox(
                            width: 18,
                            height: 18,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Symbols.rocket_launch),
                    label: Text(_submitting ? '正在创建…' : '创建并安装'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
