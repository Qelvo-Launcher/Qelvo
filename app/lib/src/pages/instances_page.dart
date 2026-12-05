import 'package:file_selector/file_selector.dart';
import 'package:material_3_expressive/material_3_expressive.dart';
import 'package:material_ui/material_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/widgets.dart';
import 'create_instance_dialog.dart';
import 'instance_detail_page.dart';

class InstancesPage extends StatefulWidget {
  const InstancesPage({super.key, required this.controller});

  final AppController controller;

  @override
  State<InstancesPage> createState() => _InstancesPageState();
}

class _InstancesPageState extends State<InstancesPage> {
  String _query = '';
  String _sort = '最近游玩';
  bool _importing = false;

  Future<void> _create() async {
    final instance = await showDialog<InstanceVm>(
      context: context,
      barrierDismissible: false,
      builder: (context) => CreateInstanceDialog(controller: widget.controller),
    );
    if (instance != null && mounted) {
      showToast(context, '已开始安装「${instance.name}」');
    }
  }

  Future<void> _importPack() async {
    if (_importing) return;
    const group = XTypeGroup(
      label: 'Modrinth / CurseForge 模组包',
      extensions: ['mrpack', 'zip'],
    );
    final file = await openFile(acceptedTypeGroups: const [group]);
    if (file == null || !mounted) return;
    setState(() => _importing = true);
    try {
      final result = await widget.controller.importModpack(file.path);
      if (!mounted) return;
      showToast(context, '正在导入「${result.name}」');
    } catch (exception) {
      if (!mounted) return;
      showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _importing = false);
    }
  }

  List<InstanceVm> get _visible {
    final query = _query.trim().toLowerCase();
    final list = widget.controller.instances.where((instance) {
      if (query.isEmpty) return true;
      return instance.name.toLowerCase().contains(query) ||
          instance.version.toLowerCase().contains(query) ||
          instance.loaderKind.toLowerCase().contains(query);
    }).toList();
    switch (_sort) {
      case '名称':
        list.sort((a, b) => a.name.toLowerCase().compareTo(b.name.toLowerCase()));
        break;
      case '创建时间':
        list.sort((a, b) => b.createdAt.compareTo(a.createdAt));
        break;
      case '游戏版本':
        list.sort((a, b) => b.version.compareTo(a.version));
        break;
      default:
        list.sort(
          (a, b) => (b.lastPlayedAt ?? 0).compareTo(a.lastPlayedAt ?? 0),
        );
    }
    return list;
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final colors = M3ETheme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final running = controller.instances.where((item) => item.running).length;
    final mods = controller.instances.fold<int>(0, (sum, item) => sum + item.modCount);
    final visible = _visible;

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
                    PageHeader(
                      title: _greeting(),
                      subtitle:
                          '${controller.instances.length} 个实例 · $running 个正在运行 · 共 $mods 个 Mod',
                      trailing: [
                        IconButton.filledTonal(
                          tooltip: '导入模组包',
                          onPressed: _importing ? null : _importPack,
                          icon: _importing
                              ? const SizedBox(
                                  width: 18,
                                  height: 18,
                                  child: CircularProgressIndicator(strokeWidth: 2),
                                )
                              : const Icon(Symbols.inventory),
                        ),
                        FilledButton.icon(
                          onPressed: _create,
                          icon: const Icon(Symbols.add),
                          label: const Text('新建实例'),
                          style: FilledButton.styleFrom(
                            minimumSize: const Size(0, 48),
                            padding: const EdgeInsets.symmetric(horizontal: 22),
                          ),
                        ),
                      ],
                    ),
                    _OverviewStrip(
                      instances: controller.instances.length,
                      running: running,
                      accounts: controller.accounts.length,
                      onOpenBrowse: () => controller.requestNavigation?.call(1),
                    ),
                    const SizedBox(height: 28),
                    if (controller.error != null)
                      ErrorBanner(
                        message: controller.error!,
                        onDismiss: () => controller.error = null,
                      ),
                    Row(
                      children: [
                        Expanded(
                          child: SizedBox(
                            height: 48,
                            child: TextField(
                              onChanged: (value) => setState(() => _query = value),
                              decoration: InputDecoration(
                                hintText: '搜索实例、版本或加载器',
                                prefixIcon: const Icon(Symbols.search),
                                border: OutlineInputBorder(
                                  borderRadius: BorderRadius.circular(16),
                                  borderSide: BorderSide.none,
                                ),
                                filled: true,
                                fillColor: colors.surfaceContainerHighest,
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 12),
                        PopupMenuButton<String>(
                          initialValue: _sort,
                          tooltip: '排序',
                          onSelected: (value) => setState(() => _sort = value),
                          itemBuilder: (context) => const [
                            PopupMenuItem(value: '最近游玩', child: Text('最近游玩')),
                            PopupMenuItem(value: '名称', child: Text('名称')),
                            PopupMenuItem(value: '创建时间', child: Text('创建时间')),
                            PopupMenuItem(value: '游戏版本', child: Text('游戏版本')),
                          ],
                          child: Container(
                            height: 48,
                            padding: const EdgeInsets.symmetric(horizontal: 16),
                            decoration: BoxDecoration(
                              color: colors.surfaceContainerHighest,
                              borderRadius: BorderRadius.circular(16),
                            ),
                            child: Row(
                              children: [
                                const Icon(Symbols.swap_vert, size: 20),
                                const SizedBox(width: 8),
                                Text(_sort, style: text.labelLarge),
                              ],
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 20),
                    if (controller.instances.isEmpty)
                      SizedBox(
                        height: 420,
                        child: EmptyState(
                          icon: Symbols.rocket_launch,
                          title: '还没有任何实例',
                          message: '创建一个实例来安装 Minecraft，Qelvo 会自动处理游戏文件、Java 与加载器。',
                          action: FilledButton.icon(
                            onPressed: _create,
                            icon: const Icon(Symbols.add),
                            label: const Text('创建第一个实例'),
                          ),
                        ),
                      )
                    else if (visible.isEmpty)
                      SizedBox(
                        height: 320,
                        child: EmptyState(
                          icon: Symbols.search_off,
                          title: '没有匹配的实例',
                          message: '试试其他关键词，或者创建一个新实例。',
                        ),
                      )
                    else
                      LayoutBuilder(
                        builder: (context, constraints) {
                          final columns = constraints.maxWidth >= 1080
                              ? 3
                              : constraints.maxWidth >= 680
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
                              for (final instance in visible)
                                SizedBox(
                                  width: width,
                                  child: InstanceCard(
                                    instance: instance,
                                    onOpen: () => _open(instance),
                                    onPlay: () => controller.launch(instance.id),
                                    onStop: () => controller.stop(instance.id),
                                    onMenu: (action) => _menu(action, instance),
                                  ),
                                ),
                            ],
                          );
                        },
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  String _greeting() {
    final hour = DateTime.now().hour;
    if (hour < 6) return '夜深了';
    if (hour < 12) return '早上好';
    if (hour < 18) return '下午好';
    return '晚上好';
  }

  Future<void> _open(InstanceVm instance) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (context) => InstanceDetailPage(
          controller: widget.controller,
          instanceId: instance.id,
          initialName: instance.name,
        ),
      ),
    );
  }

  Future<void> _menu(InstanceMenuAction action, InstanceVm instance) async {
    switch (action) {
      case InstanceMenuAction.edit:
        await _open(instance);
        break;
      case InstanceMenuAction.duplicate:
        await widget.controller.duplicateInstance(instance.id);
        break;
      case InstanceMenuAction.export:
        final location = await getSaveLocation(
          suggestedName: '${instance.name}.mrpack',
          acceptedTypeGroups: const [
            XTypeGroup(label: 'Modrinth 整合包', extensions: ['mrpack']),
          ],
        );
        if (location != null) {
          try {
            await widget.controller.exportModpack(
              instance.id,
              location.path,
            );
            if (mounted) showToast(context, '正在导出整合包…');
          } catch (exception) {
            if (mounted) {
              showToast(context, exception.toString(), error: true);
            }
          }
        }
        break;
      case InstanceMenuAction.repair:
        await widget.controller.repairInstance(instance.id);
        break;
      case InstanceMenuAction.openFolder:
        await widget.controller.openInstanceDir(instance.id);
        break;
      case InstanceMenuAction.delete:
        if (!mounted) return;
        final confirmed = await confirmDialog(
          context,
          title: '删除「${instance.name}」？',
          message: '该实例的 Mod、世界与配置将一并删除，此操作无法撤销。',
          confirmLabel: '删除',
          destructive: true,
        );
        if (confirmed) {
          await widget.controller.deleteInstance(instance.id);
        }
        break;
    }
  }
}

class _OverviewStrip extends StatelessWidget {
  const _OverviewStrip({
    required this.instances,
    required this.running,
    required this.accounts,
    required this.onOpenBrowse,
  });

  final int instances;
  final int running;
  final int accounts;
  final VoidCallback onOpenBrowse;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return LayoutBuilder(
      builder: (context, constraints) {
        final wide = constraints.maxWidth >= 760;
        final cards = [
          _stat(
            context,
            icon: Symbols.inventory_2,
            value: '$instances',
            label: '实例',
            tint: colors.primary,
          ),
          _stat(
            context,
            icon: Symbols.play_circle,
            value: '$running',
            label: '运行中',
            tint: colors.tertiary,
          ),
          _stat(
            context,
            icon: Symbols.person,
            value: '$accounts',
            label: '账户',
            tint: colors.secondary,
          ),
          if (wide)
            Expanded(
              flex: 2,
              child: InkWell(
                borderRadius: BorderRadius.circular(20),
                onTap: onOpenBrowse,
                child: Container(
                  height: 86,
                  padding: const EdgeInsets.symmetric(horizontal: 20),
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      colors: [
                        colors.primary,
                        colors.tertiary,
                      ],
                    ),
                    borderRadius: BorderRadius.circular(20),
                  ),
                  child: Row(
                    children: [
                      const Icon(
                        Symbols.explore,
                        color: Colors.white,
                        size: 30,
                      ),
                      const SizedBox(width: 14),
                      Expanded(
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              '发现新内容',
                              style: text.titleMedium?.copyWith(
                                color: Colors.white,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                            Text(
                              '从 Modrinth 一键安装 Mod 与整合包',
                              style: text.bodySmall?.copyWith(
                                color: Colors.white.withValues(alpha: 0.85),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
        ];
        return Row(
          children: [
            for (var index = 0; index < cards.length; index++) ...[
              if (index > 0) const SizedBox(width: 12),
              if (cards[index] is Expanded)
                cards[index] as Expanded
              else
                Expanded(child: cards[index]),
            ],
          ],
        );
      },
    );
  }

  Widget _stat(
    BuildContext context, {
    required IconData icon,
    required String value,
    required String label,
    required Color tint,
  }) {
    final colors = M3ETheme.of(context).colorScheme;
    return Container(
      height: 86,
      padding: const EdgeInsets.symmetric(horizontal: 18),
      decoration: BoxDecoration(
        color: colors.surfaceContainerHigh,
        borderRadius: BorderRadius.circular(20),
      ),
      child: Row(
        children: [
          Container(
            width: 42,
            height: 42,
            decoration: BoxDecoration(
              color: tint.withValues(alpha: 0.13),
              borderRadius: BorderRadius.circular(12),
            ),
            child: Icon(icon, color: tint, size: 22),
          ),
          const SizedBox(width: 12),
          Column(
            mainAxisAlignment: MainAxisAlignment.center,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                value,
                style: Theme.of(context).textTheme.titleLarge?.copyWith(
                  fontWeight: FontWeight.w800,
                ),
              ),
              Text(
                label,
                style: Theme.of(context).textTheme.labelMedium?.copyWith(
                  color: colors.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
