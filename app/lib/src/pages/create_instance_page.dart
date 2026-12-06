import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import '../ui/brand_icons.dart';
import '../ui/widgets.dart';

class _LoaderOption {
  const _LoaderOption(this.kind, this.label, this.asset);

  final String kind;
  final String label;
  final String asset;
}

const _loaderOptions = <_LoaderOption>[
  _LoaderOption('', 'Minecraft', 'minecraft'),
  _LoaderOption('fabric', 'Fabric', 'fabric'),
  _LoaderOption('quilt', 'Quilt', 'quilt'),
  _LoaderOption('forge', 'Forge', 'forge'),
  _LoaderOption('neoforge', 'NeoForge', 'neoforge'),
  _LoaderOption('legacyfabric', 'Legacy Fabric', 'legacyfabric'),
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

  bool get _loaderReady =>
      _loaderKind.isEmpty || (!_loadingBuilds && _loaderBuild.isNotEmpty);

  bool get _canInstall => !_submitting && _version != null && _loaderReady;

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
      showToast(
        context,
        tr('Failed to load loader versions: {error}', {'error': exception}),
        error: true,
      );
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
      setState(() => _error = tr('Missing Minecraft version'));
      return;
    }
    if (name.isEmpty) {
      setState(() => _error = tr('Enter an instance name'));
      return;
    }
    if (!_loaderReady) {
      setState(
        () => _error = _loadingBuilds
            ? tr('Wait for the loader versions to finish loading')
            : tr('Select a loader version'),
      );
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
    final theme = FluentTheme.of(context);
    final version = _version;
    return ScaffoldPage(
      padding: EdgeInsets.zero,
      content: Column(
        children: [
          Expanded(
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 70),
              child: Center(
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 880),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        tr('Minecraft {version}', {'version': version ?? ''}),
                        style: theme.typography.caption?.copyWith(
                          color: theme.resources.textFillColorSecondary,
                        ),
                      ),
                      const SizedBox(height: 10),
                      if (_error != null) ...[
                        ErrorBanner(message: _error!),
                        const SizedBox(height: 14),
                      ],
                      Card(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 18,
                          vertical: 14,
                        ),
                        child: Row(
                          children: [
                            SizedBox(
                              width: 100,
                              child: Text(
                                tr('Instance name'),
                                style: theme.typography.caption?.copyWith(
                                  color: theme.resources.textFillColorSecondary,
                                ),
                              ),
                            ),
                            Expanded(
                              child: TextBox(
                                controller: _name,
                                placeholder: tr('Enter an instance name'),
                                onChanged: (value) =>
                                    _nameTouched = value.trim().isNotEmpty,
                              ),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 18),
                      Text(
                        tr('Choose what to install'),
                        style: theme.typography.bodyStrong?.copyWith(
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(height: 8),
                      LayoutBuilder(
                        builder: (context, constraints) {
                          final columns = (constraints.maxWidth / 200)
                              .floor()
                              .clamp(2, 4);
                          return GridView.count(
                            crossAxisCount: columns,
                            shrinkWrap: true,
                            physics: const NeverScrollableScrollPhysics(),
                            mainAxisSpacing: 10,
                            crossAxisSpacing: 10,
                            childAspectRatio: 1.4,
                            children: [
                              _LoaderCard(
                                option: _loaderOptions.first,
                                selected: _loaderKind.isEmpty,
                                enabled: !_submitting,
                                subtitle: version ?? '',
                                onTap: () => _selectLoader(''),
                              ),
                              for (final option in _loaderOptions.skip(1))
                                _LoaderCard(
                                  option: option,
                                  selected: _loaderKind == option.kind,
                                  enabled: !_submitting,
                                  subtitle:
                                      _loadingBuilds &&
                                          _loaderKind == option.kind
                                      ? tr('Fetching versions…')
                                      : (_loaderKind == option.kind &&
                                                _loaderBuild.isNotEmpty
                                            ? _loaderBuild
                                            : tr('Latest')),
                                  onTap: () => _selectLoader(option.kind),
                                ),
                            ],
                          );
                        },
                      ),
                      if (_loaderKind.isNotEmpty && !_loadingBuilds) ...[
                        const SizedBox(height: 14),
                        Row(
                          children: [
                            SizedBox(
                              width: 90,
                              child: Text(tr('Loader version')),
                            ),
                            Expanded(
                              child: ComboBox<String>(
                                value: _loaderBuild.isEmpty
                                    ? null
                                    : _loaderBuild,
                                isExpanded: true,
                                items: [
                                  for (final build in _builds)
                                    ComboBoxItem(
                                      value: build.version,
                                      child: Text(build.version),
                                    ),
                                ],
                                onChanged: _submitting
                                    ? null
                                    : (value) => setState(
                                        () => _loaderBuild = value ?? '',
                                      ),
                              ),
                            ),
                            const SizedBox(width: 12),
                            Text(
                              _builds.isEmpty
                                  ? tr('No builds found')
                                  : tr('{count} versions', {
                                      'count': _builds.length,
                                    }),
                              style: theme.typography.caption?.copyWith(
                                color: _builds.isEmpty
                                    ? Colors.red.normal
                                    : theme.resources.textFillColorTertiary,
                              ),
                            ),
                          ],
                        ),
                        if (_builds.isEmpty) ...[
                          const SizedBox(height: 6),
                          Text(
                            tr(
                              'This loader has no build for Minecraft {version}. Choose another loader or game version.',
                              {'version': version},
                            ),
                            style: theme.typography.caption?.copyWith(
                              color: theme.resources.textFillColorSecondary,
                            ),
                          ),
                        ],
                      ],
                      const SizedBox(height: 18),
                      Row(
                        children: [
                          SizedBox(width: 90, child: Text(tr('Max memory'))),
                          Expanded(
                            child: Slider(
                              value: _memory.toDouble(),
                              min: 1024,
                              max: 32768,
                              divisions: 62,
                              label: _formatMemory(_memory),
                              onChanged: _submitting
                                  ? null
                                  : (value) => setState(
                                      () =>
                                          _memory = (value / 512).round() * 512,
                                    ),
                            ),
                          ),
                          SizedBox(
                            width: 64,
                            child: Text(
                              _formatMemory(_memory),
                              textAlign: TextAlign.right,
                              style: TextStyle(
                                color: theme.accentColor.normal,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      Text(
                        tr(
                          'Game files, Java and loaders are downloaded on demand into isolated directories.',
                        ),
                        style: theme.typography.caption?.copyWith(
                          color: theme.resources.textFillColorTertiary,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
          Container(
            padding: const EdgeInsets.fromLTRB(20, 10, 20, 14),
            decoration: BoxDecoration(
              color: theme.micaBackgroundColor,
              border: Border(
                top: BorderSide(
                  color: theme.resources.dividerStrokeColorDefault,
                ),
              ),
            ),
            child: Row(
              children: [
                Button(
                  onPressed: _submitting ? null : widget.onCancel,
                  child: Text(tr('Cancel')),
                ),
                const Spacer(),
                SizedBox(
                  width: 200,
                  height: 36,
                  child: FilledButton(
                    onPressed: _canInstall ? _install : null,
                    child: Row(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        if (_submitting || _loadingBuilds)
                          const SizedBox(
                            width: 14,
                            height: 14,
                            child: ProgressRing(strokeWidth: 2),
                          )
                        else
                          const Icon(Symbols.download, size: 15),
                        const SizedBox(width: 8),
                        Text(
                          _submitting
                              ? tr('Creating…')
                              : _loadingBuilds
                              ? tr('Loading versions…')
                              : tr('Install'),
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
          ),
        ],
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

class _LoaderCard extends StatelessWidget {
  const _LoaderCard({
    required this.option,
    required this.selected,
    required this.subtitle,
    required this.onTap,
    this.enabled = true,
  });

  final _LoaderOption option;
  final bool selected;
  final String subtitle;
  final VoidCallback onTap;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Opacity(
      opacity: enabled ? 1 : 0.55,
      child: GestureDetector(
        onTap: enabled ? onTap : null,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          decoration: BoxDecoration(
            color: selected
                ? theme.accentColor.lightest.withValues(
                    alpha: theme.brightness == Brightness.light ? 0.55 : 0.18,
                  )
                : theme.cardColor,
            borderRadius: BorderRadius.circular(4),
            border: Border.all(
              color: selected
                  ? theme.accentColor.normal
                  : theme.resources.controlStrokeColorDefault,
              width: selected ? 1.5 : 1,
            ),
          ),
          padding: const EdgeInsets.all(14),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              BrandIcon(option.asset, size: 32, radius: 4),
              const SizedBox(height: 8),
              Text(
                tr(option.label),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: theme.typography.body?.copyWith(
                  fontWeight: FontWeight.w600,
                ),
              ),
              const SizedBox(height: 2),
              Text(
                subtitle,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: theme.typography.caption?.copyWith(
                  fontSize: 10.5,
                  color: theme.resources.textFillColorSecondary,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
