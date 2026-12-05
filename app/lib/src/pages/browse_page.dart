import 'package:cached_network_image/cached_network_image.dart';
import 'package:m3e_core/m3e_core.dart';
import 'package:material_ui/material_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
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
  final _search = TextEditingController();
  String _source = 'modrinth';
  String _type = 'game';
  String? _gameVersion;
  String? _loader;
  List<VersionVm> _versions = const [];
  List<VersionVm> _gameVersions = const [];
  bool _loadingGames = true;
  bool _loading = false;
  bool _loadingMore = false;
  bool _hasMore = true;
  String? _error;
  List<ContentHitVm> _hits = const [];

  @override
  void initState() {
    super.initState();
    _search.addListener(() => setState(() {}));
    _loadVersions();
    _loadGames();
    _run();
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
        _error = exception.toString();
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

  Future<void> _loadVersions() async {
    try {
      final versions = await widget.controller.versions();
      if (!mounted) return;
      setState(() => _versions = versions.take(80).toList(growable: false));
    } catch (_) {
      // Filters are optional; search still works without them.
    }
  }

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  Future<void> _run({bool reset = true}) async {
    if (_type == 'game' || _loading) return;
    setState(() {
      _loading = true;
      _error = null;
      if (reset) {
        _hits = const [];
        _hasMore = true;
      }
    });
    try {
      final hits = await widget.controller.search(
        _search.text.trim(),
        source: _source,
        projectType: _type,
        gameVersion: _gameVersion,
        loader: _loader,
      );
      if (!mounted) return;
      setState(() {
        _hits = hits;
        _loading = false;
        _hasMore = hits.length >= 20;
      });
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
  }

  Future<void> _loadMore() async {
    if (_loading || _loadingMore || !_hasMore) return;
    setState(() => _loadingMore = true);
    try {
      final more = await widget.controller.search(
        _search.text.trim(),
        source: _source,
        projectType: _type,
        gameVersion: _gameVersion,
        loader: _loader,
        offset: _hits.length,
      );
      if (!mounted) return;
      setState(() {
        _hits = [..._hits, ...more];
        _hasMore = more.length >= 20;
        _loadingMore = false;
      });
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loadingMore = false;
        _error = exception.toString();
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final content = _type == 'game'
        ? _buildGameBrowser(context)
        : _buildContentBrowser(context);
    return AnimatedSwitcher(
      duration: const Duration(milliseconds: 240),
      switchInCurve: Curves.easeOutCubic,
      switchOutCurve: Curves.easeInCubic,
      transitionBuilder: (child, animation) => FadeTransition(
        opacity: animation,
        child: SlideTransition(
          position: Tween<Offset>(
            begin: const Offset(0.02, 0),
            end: Offset.zero,
          ).animate(animation),
          child: child,
        ),
      ),
      child: KeyedSubtree(key: ValueKey(_type), child: content),
    );
  }

  Widget _buildContentBrowser(BuildContext context) {
    final hasQuery = _search.text.trim().isNotEmpty;
    return CustomScrollView(
      slivers: [
        SliverPadding(
          padding: kPagePadding,
          sliver: SliverToBoxAdapter(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: kContentMaxWidth),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const PageHeader(title: '下载'),
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Expanded(
                          child: SizedBox(
                            height: 52,
                            child: TextField(
                              controller: _search,
                              textInputAction: TextInputAction.search,
                              onSubmitted: (_) => _run(),
                              decoration: InputDecoration(
                                hintText: '搜索项目名称，例如 Sodium、Iris、Create…',
                                prefixIcon: const Icon(Symbols.search),
                                suffixIcon: IconButton(
                                  onPressed: () => _run(),
                                  icon: const Icon(Symbols.arrow_forward),
                                ),
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 12),
                        SizedBox(
                          width: 176,
                          child: DropdownButtonFormField<String>(
                            initialValue: _source,
                            isExpanded: true,
                            decoration: const InputDecoration(
                              isDense: true,
                              prefixIcon: Icon(Symbols.storefront, size: 20),
                            ),
                            items: const [
                              DropdownMenuItem(
                                value: 'modrinth',
                                child: Text('Modrinth'),
                              ),
                              DropdownMenuItem(
                                value: 'curseforge',
                                child: Text('CurseForge'),
                              ),
                            ],
                            onChanged: (value) {
                              if (value == null) return;
                              setState(() => _source = value);
                              _run();
                            },
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 16),
                    Wrap(
                      spacing: 8,
                      children: [
                        for (final entry in const [
                          ('game', '游戏', Symbols.sports_esports),
                          ('mod', 'Mod', Symbols.extension),
                          ('modpack', '整合包', Symbols.inventory_2),
                          ('resourcepack', '资源包', Symbols.photo_library),
                          ('shader', '光影', Symbols.wb_sunny),
                        ])
                          ChoiceChip(
                            selected: _type == entry.$1,
                            onSelected: (_) {
                              setState(() {
                                _type = entry.$1;
                                if (_type == 'resourcepack' ||
                                    _type == 'shader') {
                                  _loader = null;
                                }
                              });
                              _run();
                            },
                            avatar: Icon(entry.$3, size: 18),
                            label: Text(entry.$2),
                          ),
                      ],
                    ),
                    const SizedBox(height: 12),
                    Wrap(
                      spacing: 12,
                      runSpacing: 8,
                      children: [
                        SizedBox(
                          width: 190,
                          child: DropdownButtonFormField<String?>(
                            initialValue: _gameVersion,
                            isExpanded: true,
                            decoration: const InputDecoration(
                              labelText: '游戏版本',
                              isDense: true,
                            ),
                            items: [
                              const DropdownMenuItem<String?>(
                                value: null,
                                child: Text('全部版本'),
                              ),
                              for (final version in _versions)
                                DropdownMenuItem<String?>(
                                  value: version.id,
                                  child: Text(version.id),
                                ),
                            ],
                            onChanged: (value) {
                              setState(() => _gameVersion = value);
                              _run();
                            },
                          ),
                        ),
                        if (_type == 'mod' || _type == 'modpack')
                          SizedBox(
                            width: 170,
                            child: DropdownButtonFormField<String?>(
                              initialValue: _loader,
                              isExpanded: true,
                              decoration: const InputDecoration(
                                labelText: '加载器',
                                isDense: true,
                              ),
                              items: const [
                                DropdownMenuItem<String?>(
                                  value: null,
                                  child: Text('全部加载器'),
                                ),
                                DropdownMenuItem<String?>(
                                  value: 'fabric',
                                  child: Text('Fabric'),
                                ),
                                DropdownMenuItem<String?>(
                                  value: 'quilt',
                                  child: Text('Quilt'),
                                ),
                                DropdownMenuItem<String?>(
                                  value: 'forge',
                                  child: Text('Forge'),
                                ),
                                DropdownMenuItem<String?>(
                                  value: 'neoforge',
                                  child: Text('NeoForge'),
                                ),
                                DropdownMenuItem<String?>(
                                  value: 'legacyfabric',
                                  child: Text('Legacy Fabric'),
                                ),
                              ],
                              onChanged: (value) {
                                setState(() => _loader = value);
                                _run();
                              },
                            ),
                          ),
                        if (_gameVersion != null || _loader != null)
                          Align(
                            alignment: Alignment.center,
                            child: TextButton.icon(
                              onPressed: () {
                                setState(() {
                                  _gameVersion = null;
                                  _loader = null;
                                });
                                _run();
                              },
                              icon: const Icon(
                                Symbols.filter_alt_off,
                                size: 18,
                              ),
                              label: const Text('清除筛选'),
                            ),
                          ),
                      ],
                    ),
                    const SizedBox(height: 20),
                    if (_error != null) ...[
                      if (_source == 'curseforge' &&
                          _error!.contains('CurseForge API Key'))
                        _HintCard(
                          icon: Symbols.key,
                          title: '需要 CurseForge API Key',
                          message: '前往「设置」填入 CurseForge API Key 后即可使用 CurseForge 搜索。',
                        )
                      else
                        ErrorBanner(message: _error!),
                    ],
                    if (_loading)
                      const Padding(
                        padding: EdgeInsets.symmetric(vertical: 72),
                        child: Center(
                          child: M3ECircularWavyProgressIndicator(),
                        ),
                      )
                    else if (_hits.isEmpty)
                      SizedBox(
                        height: 300,
                        child: EmptyState(
                          icon: hasQuery
                              ? Symbols.search_off
                              : Symbols.travel_explore,
                          title: hasQuery ? '没有找到内容' : '搜索 Minecraft 内容',
                          message: hasQuery ? '尝试更换关键词或调整筛选条件。' : '输入项目名称，从 Modrinth 或 CurseForge 安装 Mod、整合包、资源包与光影。',
                        ),
                      )
                    else
                      LayoutBuilder(
                        builder: (context, constraints) {
                          final columns = constraints.maxWidth >= 1080
                              ? 3
                              : constraints.maxWidth >= 700
                              ? 2
                              : 1;
                          const gap = 16.0;
                          final width =
                              (constraints.maxWidth - gap * (columns - 1)) /
                              columns;
                          return Wrap(
                            spacing: gap,
                            runSpacing: gap,
                            children: [
                              for (final hit in _hits)
                                SizedBox(
                                  width: width,
                                  child: _HitCard(
                                    hit: hit,
                                    source: _source,
                                    onTap: () => _openProject(hit),
                                  ),
                                ),
                            ],
                          );
                        },
                      ),
                    if (!_loading && _hits.isNotEmpty && _hasMore)
                      Padding(
                        padding: const EdgeInsets.only(top: 20),
                        child: Center(
                          child: OutlinedButton.icon(
                            onPressed: _loadingMore ? null : _loadMore,
                            icon: _loadingMore
                                ? const SizedBox(
                                    width: 16,
                                    height: 16,
                                    child: CircularProgressIndicator(
                                      strokeWidth: 2,
                                    ),
                                  )
                                : const Icon(Symbols.expand_more),
                            label: Text(_loadingMore ? '正在加载…' : '加载更多'),
                          ),
                        ),
                      ),
                    const SizedBox(height: 40),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildGameBrowser(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final versions = _filteredGames;
    return CustomScrollView(
      slivers: [
        SliverPadding(
          padding: kPagePadding,
          sliver: SliverToBoxAdapter(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: kContentMaxWidth),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      '安装游戏',
                      style: Theme.of(context).textTheme.titleLarge?.copyWith(
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      '选择 Minecraft 版本，然后安装加载器并创建实例',
                      style: TextStyle(color: colors.onSurfaceVariant),
                    ),
                    const SizedBox(height: 16),
                    TextField(
                      controller: _search,
                      decoration: const InputDecoration(
                        hintText: '搜索 Minecraft 版本',
                        prefixIcon: Icon(Symbols.search),
                      ),
                    ),
                    const SizedBox(height: 12),
                    Wrap(
                      spacing: 8,
                      children: [
                        for (final entry in const [
                          ('game', '游戏', Symbols.sports_esports),
                          ('mod', 'Mod', Symbols.extension),
                          ('modpack', '整合包', Symbols.inventory_2),
                          ('resourcepack', '资源包', Symbols.photo_library),
                          ('shader', '光影', Symbols.wb_sunny),
                        ])
                          ChoiceChip(
                            selected: _type == entry.$1,
                            onSelected: (_) {
                              setState(() => _type = entry.$1);
                              if (entry.$1 != 'game') _run();
                            },
                            avatar: Icon(entry.$3, size: 18),
                            label: Text(entry.$2),
                          ),
                      ],
                    ),
                    const SizedBox(height: 16),
                    SizedBox(
                      height: 620,
                      child: _loadingGames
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
                              margin: const EdgeInsets.only(bottom: 12),
                              padding: const EdgeInsets.symmetric(
                                horizontal: 14,
                                vertical: 11,
                              ),
                              outerRadius: 16,
                              innerRadius: 5,
                              gap: 2,
                              isSelected: (index) => false,
                              onTap: (index) => widget.onInstallGame(
                                versions[index].id,
                              ),
                              itemBuilder: (context, index) {
                                final version = versions[index];
                                return Row(
                                  children: [
                                    Icon(
                                      version.kind == 'snapshot'
                                          ? Symbols.science
                                          : Symbols.deployed_code,
                                      size: 20,
                                      color: colors.onSurfaceVariant,
                                    ),
                                    const SizedBox(width: 12),
                                    Expanded(
                                      child: Text(
                                        version.id,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: const TextStyle(
                                          fontWeight: FontWeight.w600,
                                          fontSize: 13.5,
                                        ),
                                      ),
                                    ),
                                    _VersionKindBadge(kind: version.kind),
                                    const SizedBox(width: 12),
                                    FilledButton.tonal(
                                      onPressed: () => widget.onInstallGame(
                                        version.id,
                                      ),
                                      child: const Text('安装'),
                                    ),
                                  ],
                                );
                              },
                            ),
                    ),
                    const SizedBox(height: 40),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Future<void> _openProject(ContentHitVm hit) async {
    if (widget.controller.instances.isEmpty && _type != 'modpack') {
      showToast(context, '请先创建一个实例，再安装内容');
      return;
    }
    await showDialog<void>(
      context: context,
      builder: (context) => _ProjectDialog(
        controller: widget.controller,
        hit: hit,
        source: _source,
        type: _type,
      ),
    );
  }
}

class _HintCard extends StatelessWidget {
  const _HintCard({
    required this.icon,
    required this.title,
    required this.message,
  });

  final IconData icon;
  final String title;
  final String message;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Container(
      margin: const EdgeInsets.only(bottom: 20),
      padding: const EdgeInsets.all(18),
      decoration: BoxDecoration(
        color: colors.secondaryContainer,
        borderRadius: BorderRadius.circular(18),
      ),
      child: Row(
        children: [
          Icon(icon, color: colors.onSecondaryContainer),
          const SizedBox(width: 14),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: TextStyle(
                    fontWeight: FontWeight.w700,
                    color: colors.onSecondaryContainer,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  message,
                  style: TextStyle(color: colors.onSecondaryContainer),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _HitCard extends StatefulWidget {
  const _HitCard({
    required this.hit,
    required this.source,
    required this.onTap,
  });

  final ContentHitVm hit;
  final String source;
  final VoidCallback onTap;

  @override
  State<_HitCard> createState() => _HitCardState();
}

class _HitCardState extends State<_HitCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final hit = widget.hit;
    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: AnimatedScale(
        scale: _hover ? 1.01 : 1,
        duration: const Duration(milliseconds: 180),
        child: _CardSurface(
          color: Color.alphaBlend(
            colors.primary.withValues(alpha: _hover ? 0.08 : 0.04),
            colors.surfaceContainerLow,
          ),
          onTap: widget.onTap,
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    ClipRRect(
                      borderRadius: BorderRadius.circular(14),
                      child: hit.iconUrl == null
                          ? Container(
                              width: 54,
                              height: 54,
                              color: colors.secondaryContainer,
                              child: Icon(
                                Symbols.extension,
                                color: colors.onSecondaryContainer,
                              ),
                            )
                          : CachedNetworkImage(
                              imageUrl: hit.iconUrl!,
                              width: 54,
                              height: 54,
                              fit: BoxFit.cover,
                              errorWidget: (_, __, ___) => Container(
                                width: 54,
                                height: 54,
                                color: colors.secondaryContainer,
                                child: Icon(
                                  Symbols.extension,
                                  color: colors.onSecondaryContainer,
                                ),
                              ),
                            ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            hit.title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: Theme.of(context).textTheme.titleMedium
                                ?.copyWith(fontWeight: FontWeight.w700),
                          ),
                          const SizedBox(height: 3),
                          Text(
                            hit.author.isEmpty ? '未知作者' : hit.author,
                            style: TextStyle(
                              color: colors.onSurfaceVariant,
                              fontSize: 12,
                            ),
                          ),
                          const SizedBox(height: 4),
                          Row(
                            children: [
                              Icon(
                                Symbols.download,
                                size: 13,
                                color: colors.onSurfaceVariant,
                              ),
                              const SizedBox(width: 4),
                              Text(
                                _formatDownloads(hit.downloads),
                                style: TextStyle(
                                  color: colors.onSurfaceVariant,
                                  fontSize: 12,
                                ),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                Text(
                  hit.description,
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: colors.onSurfaceVariant,
                    height: 1.4,
                    fontSize: 13,
                  ),
                ),
                if (hit.categories.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  Wrap(
                    spacing: 6,
                    runSpacing: 4,
                    children: [
                      for (final category in hit.categories.take(3))
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 3,
                          ),
                          decoration: BoxDecoration(
                            color: colors.surfaceContainerHighest,
                            borderRadius: BorderRadius.circular(999),
                          ),
                          child: Text(
                            category,
                            style: TextStyle(
                              fontSize: 10,
                              color: colors.onSurfaceVariant,
                            ),
                          ),
                        ),
                    ],
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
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
    required this.type,
  });

  final AppController controller;
  final ContentHitVm hit;
  final String source;
  final String type;

  @override
  State<_ProjectDialog> createState() => _ProjectDialogState();
}

class _ProjectDialogState extends State<_ProjectDialog> {
  InstanceVm? _target;
  List<ContentVersionVm> _versions = const [];
  bool _loading = true;
  String? _error;
  String? _installing;

  @override
  void initState() {
    super.initState();
    _target = widget.controller.instances.firstOrNull;
    _load();
  }

  String get _kind => widget.type == 'mod' ? 'mod' : widget.type;

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final instance = _target ?? widget.controller.instances.firstOrNull;
      final versions = await widget.controller.contentVersions(
        widget.hit.id,
        source: widget.source,
        gameVersion: _kind == 'modpack' ? null : instance?.version,
        loader: widget.type == 'mod' ? instance?.loaderKind : null,
      );
      if (!mounted) return;
      setState(() {
        _versions = versions;
        _loading = false;
      });
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = exception.toString();
      });
    }
  }

  Future<void> _install(ContentVersionVm version) async {
    final isPack = _kind == 'modpack';
    final target = _target;
    if (!isPack && target == null) return;
    setState(() => _installing = version.id);
    try {
      await widget.controller.installContent(
        target?.id ?? '',
        version,
        source: widget.source,
        kind: _kind,
      );
      if (!mounted) return;
      showToast(context, isPack ? '已开始创建整合包实例' : '已开始安装 ${version.name}');
    } catch (exception) {
      if (!mounted) return;
      showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _installing = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final hit = widget.hit;
    return Dialog(
      clipBehavior: Clip.antiAlias,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 760, maxHeight: 760),
        child: Column(
          children: [
            Container(
              padding: const EdgeInsets.all(22),
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  colors: [
                    colors.primaryContainer.withValues(alpha: 0.7),
                    colors.surface,
                  ],
                  begin: Alignment.topLeft,
                  end: Alignment.bottomRight,
                ),
              ),
              child: Row(
                children: [
                  ClipRRect(
                    borderRadius: BorderRadius.circular(16),
                    child: hit.iconUrl == null
                        ? Container(
                            width: 64,
                            height: 64,
                            color: colors.secondaryContainer,
                            child: const Icon(Symbols.extension),
                          )
                        : CachedNetworkImage(
                            imageUrl: hit.iconUrl!,
                            width: 64,
                            height: 64,
                            fit: BoxFit.cover,
                            errorWidget: (_, __, ___) => Container(
                              width: 64,
                              height: 64,
                              color: colors.secondaryContainer,
                              child: const Icon(Symbols.extension),
                            ),
                          ),
                  ),
                  const SizedBox(width: 16),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          hit.title,
                          style: Theme.of(context).textTheme.headlineSmall
                              ?.copyWith(fontWeight: FontWeight.w800),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          hit.description,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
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
            ),
            if (_kind != 'modpack')
              Padding(
                padding: const EdgeInsets.fromLTRB(22, 16, 22, 8),
                child: Row(
                  children: [
                    const Icon(Symbols.install_desktop, size: 20),
                    const SizedBox(width: 10),
                    const Text('安装到'),
                    const SizedBox(width: 12),
                    Expanded(
                      child: DropdownButtonFormField<String>(
                        initialValue: _target?.id,
                        decoration: const InputDecoration(
                          isDense: true,
                          border: OutlineInputBorder(),
                        ),
                        items: widget.controller.instances
                            .map(
                              (instance) => DropdownMenuItem(
                                value: instance.id,
                                child: Text(
                                  '${instance.name} · ${instance.version}',
                                ),
                              ),
                            )
                            .toList(),
                        onChanged: (value) {
                          final instance = widget.controller.instances
                              .where((item) => item.id == value)
                              .firstOrNull;
                          setState(() => _target = instance);
                          _load();
                        },
                      ),
                    ),
                  ],
                ),
              ),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 22),
                child: ErrorBanner(message: _error!),
              ),
            Expanded(
              child: _loading
                  ? const Center(child: CircularProgressIndicator())
                  : _versions.isEmpty
                  ? EmptyState(
                      icon: Symbols.search_off,
                      title: '没有兼容的版本',
                      message: _target == null
                          ? '请选择一个安装目标。'
                          : '该内容没有适用于 Minecraft ${_target!.version} 的版本。',
                      action: OutlinedButton(
                        onPressed: _load,
                        child: const Text('重新查询'),
                      ),
                    )
                  : ListView.builder(
                      padding: const EdgeInsets.fromLTRB(16, 8, 16, 20),
                      itemCount: _versions.length,
                      itemBuilder: (context, index) {
                        final version = _versions[index];
                        final installing = _installing == version.id;
                        return Card(
                          elevation: 0,
                          color: colors.surfaceContainerLow,
                          margin: const EdgeInsets.only(bottom: 8),
                          child: ListTile(
                            contentPadding: const EdgeInsets.symmetric(
                              horizontal: 14,
                              vertical: 4,
                            ),
                            title: Text(
                              version.name,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            subtitle: Text(
                              [
                                if (version.versionNumber.isNotEmpty)
                                  version.versionNumber,
                                if (version.gameVersions.isNotEmpty)
                                  'MC ${version.gameVersions.take(2).join(', ')}',
                                if (version.fileSize > 0)
                                  formatBytes(version.fileSize),
                              ].join(' · '),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                            trailing: FilledButton.tonalIcon(
                              onPressed: installing || _installing != null
                                  ? null
                                  : () => _install(version),
                              icon: installing
                                  ? const SizedBox(
                                      width: 16,
                                      height: 16,
                                      child: CircularProgressIndicator(
                                        strokeWidth: 2,
                                      ),
                                    )
                                  : const Icon(Symbols.download, size: 18),
                              label: const Text('安装'),
                            ),
                          ),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    );
  }
}

extension<T> on List<T> {
  T? get firstOrNull => isEmpty ? null : first;
}

class _CardSurface extends StatelessWidget {
  const _CardSurface({
    required this.color,
    required this.onTap,
    required this.child,
  });

  final Color color;
  final VoidCallback? onTap;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: color,
      borderRadius: BorderRadius.circular(22),
      clipBehavior: Clip.antiAlias,
      child: InkWell(onTap: onTap, child: child),
    );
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
