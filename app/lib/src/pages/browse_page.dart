import 'dart:io';

import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import '../ui/brand_icons.dart';
import '../ui/dependency_dialog.dart';
import '../ui/widgets.dart';

class BrowsePage extends StatefulWidget {
  const BrowsePage({
    super.key,
    required this.controller,
    required this.onInstallGame,
  });

  final AppController controller;
  final ValueChanged<String> onInstallGame;

  @override
  State<BrowsePage> createState() => _BrowsePageState();
}

class _BrowsePageState extends State<BrowsePage> {
  static const _tabs = <(String, String, IconData)>[
    ('game', 'Game', Symbols.sports_esports),
    ('mod', 'Mod', Symbols.extension),
    ('modpack', 'Modpack', Symbols.inventory_2),
    ('resourcepack', 'Resource Packs', Symbols.photo_library),
    ('shader', 'Shaders', Symbols.wb_sunny),
  ];

  final _search = TextEditingController();
  String _type = 'game';
  int _tabDirection = 1;
  String _source = 'modrinth';
  String? _gameVersion;
  String? _loader;

  List<VersionVm> _gameVersions = const [];
  bool _loadingGames = true;
  String? _gameError;

  List<ContentHitVm> _hits = const [];
  bool _loading = false;
  String? _error;
  final Map<String, List<ContentHitVm>> _cache = {};
  final Map<String, DateTime> _cacheAt = {};
  int _searchRequest = 0;
  bool _searched = false;

  @override
  void initState() {
    super.initState();
    final devType = Platform.environment['QELVO_DL_TYPE'];
    if (devType != null && devType.isNotEmpty) {
      _type = devType;
    }
    final devQuery = Platform.environment['QELVO_DL_QUERY'];
    if (devQuery != null && devQuery.isNotEmpty) {
      _search.text = devQuery;
    }
    _loadGames();
    if (_type != 'game' && _search.text.isNotEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _searchContent());
    }
  }

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  Future<void> _loadGames() async {
    try {
      final versions = await widget.controller.versions(
        snapshots: widget.controller.settings.showSnapshots,
        old: widget.controller.settings.showOldVersions,
      );
      if (!mounted) return;
      setState(() {
        _gameVersions = versions;
        _loadingGames = false;
      });
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loadingGames = false;
        _gameError = exception.toString();
      });
    }
  }

  List<VersionVm> get _filteredGames {
    final query = _search.text.trim().toLowerCase();
    if (query.isEmpty) return _gameVersions;
    return _gameVersions
        .where((version) => version.id.toLowerCase().contains(query))
        .toList(growable: false);
  }

  String _cacheKey() => [
    _source,
    _type,
    _search.text.trim(),
    _gameVersion ?? '',
    _loader ?? '',
  ].join('|');

  static const _maxCacheEntries = 24;

  void _remember(String key, List<ContentHitVm> hits) {
    _cache[key] = hits;
    _cacheAt[key] = DateTime.now();
    if (_cache.length <= _maxCacheEntries) return;
    // Evict the least recently stored query so long browsing sessions cannot
    // grow the in-memory result cache without bound.
    String? oldestKey;
    DateTime? oldestAt;
    for (final entry in _cacheAt.entries) {
      if (oldestAt == null || entry.value.isBefore(oldestAt)) {
        oldestAt = entry.value;
        oldestKey = entry.key;
      }
    }
    if (oldestKey != null) {
      _cache.remove(oldestKey);
      _cacheAt.remove(oldestKey);
    }
  }

  Future<void> _searchContent({bool force = false}) async {
    final key = _cacheKey();
    if (!force) {
      final cached = _cache[key];
      final at = _cacheAt[key];
      if (cached != null &&
          at != null &&
          DateTime.now().difference(at) < const Duration(minutes: 5)) {
        _searchRequest++;
        setState(() {
          _hits = cached;
          _error = null;
          _loading = false;
          _searched = true;
        });
        return;
      }
    }
    final request = ++_searchRequest;
    setState(() {
      _loading = true;
      _error = null;
      _hits = const [];
    });
    try {
      final hits = await widget.controller.search(
        _search.text.trim(),
        source: _source,
        projectType: _type,
        gameVersion: _gameVersion,
        loader: _loader,
      );
      _remember(key, hits);
      if (!mounted || request != _searchRequest) return;
      setState(() {
        _hits = hits;
        _loading = false;
        _searched = true;
      });
    } catch (exception) {
      if (!mounted || request != _searchRequest) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
  }

  void _selectTab(String type) {
    if (_type == type) return;
    final oldIndex = _tabs.indexWhere((tab) => tab.$1 == _type);
    final newIndex = _tabs.indexWhere((tab) => tab.$1 == type);
    _searchRequest++;
    setState(() {
      _tabDirection = newIndex >= oldIndex ? 1 : -1;
      _type = type;
      _hits = const [];
      _error = null;
      _loading = false;
      _searched = false;
    });
    if (type != 'game') _searchContent();
  }

  @override
  Widget build(BuildContext context) {
    return ScaffoldPage(
      padding: kPagePadding,
      content: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Wrap(
            spacing: 4,
            runSpacing: 4,
            children: [
              for (final tab in _tabs)
                ToggleButton(
                  checked: _type == tab.$1,
                  onChanged: (_) => _selectTab(tab.$1),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(tab.$3, size: 14),
                      const SizedBox(width: 6),
                      Text(tr(tab.$2)),
                    ],
                  ),
                ),
            ],
          ),
          const SizedBox(height: 12),
          Row(
            children: [
              Expanded(
                child: TextBox(
                  controller: _search,
                  placeholder: _type == 'game'
                      ? tr('Search Minecraft versions')
                      : tr('Search projects'),
                  prefix: const Padding(
                    padding: EdgeInsets.only(left: 8),
                    child: Icon(Symbols.search, size: 15),
                  ),
                  onSubmitted: (_) {
                    if (_type == 'game') {
                      setState(() {});
                    } else {
                      _searchContent(force: true);
                    }
                  },
                ),
              ),
              if (_type != 'game') ...[
                const SizedBox(width: 8),
                SizedBox(
                  width: 150,
                  child: ComboBox<String>(
                    value: _source,
                    isExpanded: true,
                    items: const [
                      ComboBoxItem(
                        value: 'modrinth',
                        child: Row(
                          children: [
                            const BrandIcon('modrinth', size: 14, radius: 2),
                            const SizedBox(width: 6),
                            const Text('Modrinth'),
                          ],
                        ),
                      ),
                      ComboBoxItem(
                        value: 'curseforge',
                        child: Row(
                          children: [
                            const BrandIcon('curseforge', size: 14, radius: 2),
                            const SizedBox(width: 6),
                            const Text('CurseForge'),
                          ],
                        ),
                      ),
                    ],
                    onChanged: (value) {
                      if (value == null) return;
                      setState(() => _source = value);
                      _searchContent();
                    },
                  ),
                ),
                const SizedBox(width: 6),
                SizedBox(
                  width: 120,
                  child: ComboBox<String?>(
                    value: _gameVersion,
                    placeholder: Text(tr('Game version')),
                    isExpanded: true,
                    items: [
                      ComboBoxItem(
                        value: null,
                        child: Text(tr('All versions')),
                      ),
                      for (final version in _gameVersions.take(60))
                        ComboBoxItem(
                          value: version.id,
                          child: Text(version.id),
                        ),
                    ],
                    onChanged: (value) {
                      setState(() => _gameVersion = value);
                      _searchContent();
                    },
                  ),
                ),
                const SizedBox(width: 6),
                SizedBox(
                  width: 100,
                  child: ComboBox<String?>(
                    value: _loader,
                    placeholder: Text(tr('Loader')),
                    isExpanded: true,
                    items: [
                      ComboBoxItem(value: null, child: Text(tr('All'))),
                      const ComboBoxItem(
                        value: 'fabric',
                        child: Text('Fabric'),
                      ),
                      const ComboBoxItem(value: 'quilt', child: Text('Quilt')),
                      const ComboBoxItem(value: 'forge', child: Text('Forge')),
                      const ComboBoxItem(
                        value: 'neoforge',
                        child: Text('NeoForge'),
                      ),
                      ComboBoxItem(
                        value: 'legacyfabric',
                        child: Text(tr('Legacy')),
                      ),
                    ],
                    onChanged: (value) {
                      setState(() => _loader = value);
                      _searchContent();
                    },
                  ),
                ),
                const SizedBox(width: 6),
                FilledButton(
                  onPressed: () => _searchContent(force: true),
                  child: Text(tr('Search')),
                ),
              ],
            ],
          ),
          const SizedBox(height: 12),
          Expanded(
            child: QTransitionSwitcher(
              direction: _tabDirection,
              duration: const Duration(milliseconds: 180),
              distance: 0.012,
              child: KeyedSubtree(
                key: ValueKey(_type),
                child: _type == 'game'
                    ? _buildGames(context)
                    : _buildContent(context),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildGames(BuildContext context) {
    final theme = FluentTheme.of(context);
    if (_loadingGames) {
      return const Center(child: ProgressRing());
    }
    if (_gameError != null) {
      return Center(child: ErrorBanner(message: _gameError!));
    }
    final versions = _filteredGames;
    if (versions.isEmpty) {
      return EmptyState(
        icon: Symbols.search_off,
        title: tr('No matching versions'),
        message: tr('Try a different search term.'),
      );
    }
    return ListView.separated(
      addAutomaticKeepAlives: false,
      itemCount: versions.length,
      separatorBuilder: (_, __) => const SizedBox(height: 4),
      itemBuilder: (context, index) {
        final version = versions[index];
        return Card(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
          child: Row(
            children: [
              const BrandIcon('minecraft', size: 18, radius: 2),
              const SizedBox(width: 10),
              Expanded(
                child: Text(
                  version.id,
                  style: theme.typography.body?.copyWith(
                    fontWeight: FontWeight.w500,
                  ),
                ),
              ),
              _VersionBadge(kind: version.kind),
              const SizedBox(width: 10),
              FilledButton(
                onPressed: () => widget.onInstallGame(version.id),
                child: Text(tr('Install')),
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildContent(BuildContext context) {
    if (_loading) return const Center(child: ProgressRing());
    if (_error != null) {
      return Center(child: ErrorBanner(message: _error!));
    }
    if (_hits.isEmpty) {
      if (!_searched) {
        return EmptyState(
          icon: Symbols.travel_explore,
          title: tr('Search for content'),
          message: tr(
            'Search mods, modpacks, resource packs and shaders on Modrinth or CurseForge.',
          ),
        );
      }
      return EmptyState(
        icon: Symbols.search_off,
        title: tr('No results'),
        message: tr(
          'Try a different query or loosen the version and loader filters.',
        ),
      );
    }
    return GridView.builder(
      addAutomaticKeepAlives: false,
      gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
        maxCrossAxisExtent: 360,
        mainAxisExtent: 168,
        crossAxisSpacing: 10,
        mainAxisSpacing: 10,
      ),
      itemCount: _hits.length,
      itemBuilder: (context, index) {
        final hit = _hits[index];
        return _HitCard(hit: hit, onTap: () => _openProject(context, hit));
      },
    );
  }

  Future<void> _openProject(BuildContext context, ContentHitVm hit) async {
    if (widget.controller.instances.isEmpty && _type != 'modpack') {
      showToast(context, tr('Create an instance before installing content'));
      return;
    }
    await showDialog<void>(
      context: context,
      builder: (context) => _ProjectDialog(
        controller: widget.controller,
        hit: hit,
        source: _source,
        kind: _type,
      ),
    );
  }
}

class _VersionBadge extends StatelessWidget {
  const _VersionBadge({required this.kind});

  final String kind;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final snapshot = kind == 'snapshot';
    final old = kind == 'old_beta' || kind == 'old_alpha';
    final tint = snapshot
        ? Colors.orange.normal
        : old
        ? theme.resources.textFillColorTertiary
        : Colors.green.normal;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(4),
      ),
      child: Text(
        snapshot
            ? tr('Snapshot')
            : old
            ? tr('Old')
            : tr('Release'),
        style: TextStyle(
          fontSize: 11.5,
          fontWeight: FontWeight.w500,
          color: tint,
        ),
      ),
    );
  }
}

class _HitCard extends StatelessWidget {
  const _HitCard({required this.hit, required this.onTap});

  final ContentHitVm hit;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final cacheSize = (40 * MediaQuery.devicePixelRatioOf(context)).round();
    return HoverButton(
      onPressed: onTap,
      builder: (context, states) {
        return Container(
          decoration: BoxDecoration(
            color: states.isHovered
                ? theme.resources.subtleFillColorSecondary
                : theme.cardColor,
            borderRadius: BorderRadius.circular(4),
            border: Border.all(
              color: theme.resources.controlStrokeColorDefault,
            ),
          ),
          padding: const EdgeInsets.all(12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  ClipRRect(
                    borderRadius: BorderRadius.circular(4),
                    child: SizedBox(
                      width: 40,
                      height: 40,
                      child: hit.iconUrl == null
                          ? ColoredBox(
                              color: theme.resources.subtleFillColorSecondary,
                              child: Icon(
                                Symbols.extension,
                                size: 20,
                                color: theme.resources.textFillColorSecondary,
                              ),
                            )
                          : Image.network(
                              hit.iconUrl!,
                              fit: BoxFit.cover,
                              cacheWidth: cacheSize,
                              cacheHeight: cacheSize,
                              errorBuilder: (_, __, ___) => ColoredBox(
                                color: theme.resources.subtleFillColorSecondary,
                                child: Icon(
                                  Symbols.extension,
                                  size: 20,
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
                          hit.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.typography.body?.copyWith(
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        Text(
                          hit.author.isEmpty
                              ? tr('Unknown author')
                              : hit.author,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.typography.caption?.copyWith(
                            color: theme.resources.textFillColorSecondary,
                          ),
                        ),
                      ],
                    ),
                  ),
                  Icon(
                    Symbols.download,
                    size: 12,
                    color: theme.resources.textFillColorTertiary,
                  ),
                  const SizedBox(width: 3),
                  Text(
                    _formatDownloads(hit.downloads),
                    style: theme.typography.caption?.copyWith(
                      fontSize: 10,
                      color: theme.resources.textFillColorTertiary,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              Expanded(
                child: Text(
                  hit.description,
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                    height: 1.4,
                  ),
                ),
              ),
              if (hit.categories.isNotEmpty)
                Wrap(
                  spacing: 4,
                  children: [
                    for (final category in hit.categories.take(3))
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 5,
                          vertical: 1,
                        ),
                        decoration: BoxDecoration(
                          color: theme.resources.subtleFillColorSecondary,
                          borderRadius: BorderRadius.circular(3),
                        ),
                        child: Text(
                          category,
                          style: theme.typography.caption?.copyWith(
                            fontSize: 9.5,
                            color: theme.resources.textFillColorSecondary,
                          ),
                        ),
                      ),
                  ],
                ),
            ],
          ),
        );
      },
    );
  }

  String _formatDownloads(int downloads) {
    if (downloads >= 1000000) {
      return '${(downloads / 1000000).toStringAsFixed(1)}M';
    }
    if (downloads >= 1000) {
      return '${(downloads / 1000).toStringAsFixed(1)}K';
    }
    return '$downloads';
  }
}

class _ProjectDialog extends StatefulWidget {
  const _ProjectDialog({
    required this.controller,
    required this.hit,
    required this.source,
    required this.kind,
  });

  final AppController controller;
  final ContentHitVm hit;
  final String source;
  final String kind;

  @override
  State<_ProjectDialog> createState() => _ProjectDialogState();
}

class _ProjectDialogState extends State<_ProjectDialog> {
  List<ContentVersionVm> _versions = const [];
  bool _loading = true;
  String? _error;
  String? _installing;
  InstanceVm? _target;
  int _loadRequest = 0;

  int _step = 1;
  ContentVersionVm? _pendingVersion;
  List<DependencyGroupVm> _dependencyGroups = const [];
  bool _loadingDependencies = false;
  String? _dependencyError;
  bool _hasMissingPrereqs = false;
  bool _prereqInstalling = false;

  @override
  void initState() {
    super.initState();
    _target = widget.controller.instances.firstOrNull;
    _load();
  }

  Future<void> _load() async {
    final request = ++_loadRequest;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final versions = await widget.controller.contentVersions(
        widget.hit.id,
        source: widget.source,
        gameVersion: widget.kind == 'modpack' ? null : _target?.version,
        loader: widget.kind == 'mod' ? _target?.loaderKind : null,
      );
      if (!mounted || request != _loadRequest) return;
      setState(() {
        _versions = versions;
        _loading = false;
      });
    } catch (exception) {
      if (!mounted || request != _loadRequest) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
  }

  Future<void> _install(ContentVersionVm version) async {
    if (widget.kind == 'mod' && version.requiredDependencyCount > 0) {
      await _openPrerequisites(version);
      return;
    }
    await _installNow(version);
  }

  Future<void> _showDependencies(ContentVersionVm version) async {
    await _openPrerequisites(version);
  }

  Future<void> _openPrerequisites(ContentVersionVm version) async {
    final instanceId = _target?.id ?? '';
    if (instanceId.isEmpty) {
      showToast(context, tr('Create an instance first'));
      return;
    }
    setState(() {
      _step = 2;
      _pendingVersion = version;
      _loadingDependencies = true;
      _dependencyError = null;
      _dependencyGroups = const [];
      _hasMissingPrereqs = false;
      _prereqInstalling = false;
    });
    try {
      final groups = await widget.controller.checkDependencies(
        instanceId,
        version.dependencies,
        source: widget.source,
      );
      if (!mounted) return;
      setState(() {
        _dependencyGroups = groups;
        _loadingDependencies = false;
        _hasMissingPrereqs = groups.any(
          (group) => group.dependency.needsAttention,
        );
      });
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loadingDependencies = false;
        _dependencyError = exception.toString();
      });
    }
  }

  Future<void> _installNow(ContentVersionVm version) async {
    setState(() => _installing = version.id);
    try {
      await widget.controller.installContent(
        _target?.id ?? '',
        version,
        source: widget.source,
        kind: widget.kind,
      );
      if (!mounted) return;
      // The download/install task has already been queued, so there is no
      // reason to keep the picker open and block the user.
      Navigator.of(context).pop();
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _installing = null);
    }
  }

  void _backToVersions() {
    setState(() {
      _step = 1;
      _pendingVersion = null;
      _dependencyGroups = const [];
      _dependencyError = null;
      _loadingDependencies = false;
      _hasMissingPrereqs = false;
      _prereqInstalling = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final stepTwo = _step == 2;
    return ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 760, maxHeight: 680),
      title: Text(widget.hit.title),
      content: SizedBox(
        width: double.infinity,
        height: 460,
        child: stepTwo
            ? _buildPrerequisiteStep(theme)
            : _buildVersionStep(theme),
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

  Widget _buildVersionStep(FluentThemeData theme) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          widget.hit.description,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: theme.typography.caption?.copyWith(
            color: theme.resources.textFillColorSecondary,
          ),
        ),
        if (widget.kind != 'modpack') ...[
          const SizedBox(height: 10),
          Row(
            children: [
              Text(tr('Install to')),
              const SizedBox(width: 8),
              SizedBox(
                width: 320,
                child: ComboBox<String>(
                  value: _target?.id,
                  isExpanded: true,
                  items: [
                    for (final instance in widget.controller.instances)
                      ComboBoxItem(
                        value: instance.id,
                        child: Text(
                          '${instance.name} · ${instance.version}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                  ],
                  onChanged: (value) {
                    final instance = widget.controller.instances
                        .where((item) => item.id == value)
                        .firstOrNull;
                    if (instance != null) {
                      setState(() => _target = instance);
                      _load();
                    }
                  },
                ),
              ),
            ],
          ),
        ],
        const SizedBox(height: 10),
        Expanded(
          child: _loading
              ? const Center(child: ProgressRing())
              : _error != null
              ? Center(child: ErrorBanner(message: _error!))
              : _versions.isEmpty
              ? Center(child: Text(tr('No compatible versions')))
              : ListView.separated(
                  itemCount: _versions.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 4),
                  itemBuilder: (context, index) {
                    final version = _versions[index];
                    final installing = _installing == version.id;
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
                                Text(
                                  version.name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: theme.typography.body?.copyWith(
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                                Text(
                                  [
                                    if (version.versionNumber.isNotEmpty)
                                      version.versionNumber,
                                    if (version.gameVersions.isNotEmpty)
                                      version.gameVersions.first,
                                  ].join(' · '),
                                  style: theme.typography.caption?.copyWith(
                                    color:
                                        theme.resources.textFillColorSecondary,
                                  ),
                                ),
                              ],
                            ),
                          ),
                          if (widget.kind == 'mod' &&
                              version.requiredDependencyCount > 0) ...[
                            const SizedBox(width: 8),
                            Tooltip(
                              message: tr('Review prerequisites'),
                              child: HoverButton(
                                onPressed: () => _showDependencies(version),
                                builder: (context, states) {
                                  return Container(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 8,
                                      vertical: 3,
                                    ),
                                    decoration: BoxDecoration(
                                      color: Colors.orange.normal.withValues(
                                        alpha: states.isHovered ? 0.2 : 0.12,
                                      ),
                                      borderRadius: BorderRadius.circular(4),
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Icon(
                                          Symbols.link,
                                          size: 12,
                                          color: Colors.orange.normal,
                                        ),
                                        const SizedBox(width: 4),
                                        Text(
                                          tr(
                                            version.requiredDependencyCount == 1
                                                ? '{count} prereq'
                                                : '{count} prereqs',
                                            {
                                              'count': version
                                                  .requiredDependencyCount,
                                            },
                                          ),
                                          style: theme.typography.caption
                                              ?.copyWith(
                                                fontSize: 11,
                                                color: Colors.orange.normal,
                                                fontWeight: FontWeight.w600,
                                              ),
                                        ),
                                      ],
                                    ),
                                  );
                                },
                              ),
                            ),
                          ],
                          SizedBox(
                            width: 82,
                            height: 30,
                            child: FilledButton(
                              onPressed: installing || _installing != null
                                  ? null
                                  : () => _install(version),
                              child: installing
                                  ? const SizedBox(
                                      width: 12,
                                      height: 12,
                                      child: ProgressRing(strokeWidth: 2),
                                    )
                                  : Text(tr('Install')),
                            ),
                          ),
                        ],
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }

  Widget _buildPrerequisiteStep(FluentThemeData theme) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          tr('Step 2 of 2 · Prerequisites for {name}', {
            'name': _pendingVersion?.name ?? '',
          }),
          style: theme.typography.caption?.copyWith(
            color: theme.resources.textFillColorSecondary,
          ),
        ),
        const SizedBox(height: 6),
        Text(
          tr(
            'Choose a version for each prerequisite. Install the missing ones '
            'directly below, then install the mod.',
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
                  instanceId: _target?.id ?? '',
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
    final version = _pendingVersion;
    final busy =
        _loadingDependencies || _prereqInstalling || _installing != null;
    return [
      Button(onPressed: () => Navigator.pop(context), child: Text(tr('Close'))),
      Button(onPressed: busy ? null : _backToVersions, child: Text(tr('Back'))),
      FilledButton(
        onPressed: busy || version == null ? null : () => _installNow(version),
        child: _installing != null
            ? const SizedBox(
                width: 12,
                height: 12,
                child: ProgressRing(strokeWidth: 2),
              )
            : Text(_hasMissingPrereqs ? tr('Install anyway') : tr('Install')),
      ),
    ];
  }
}
