import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:m3e_core/m3e_core.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:material_ui/material_ui.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/widgets.dart';

enum _InstanceAction { manage, duplicate, export, repair, openFolder, delete }

class InstancesPage extends StatefulWidget {
  const InstancesPage({
    super.key,
    required this.controller,
    required this.selectedId,
    required this.onOpen,
    required this.onLaunch,
    required this.onInstall,
    required this.onImport,
  });

  final AppController controller;
  final String? selectedId;
  final ValueChanged<InstanceVm> onOpen;
  final Future<void> Function(InstanceVm) onLaunch;
  final VoidCallback onInstall;
  final VoidCallback onImport;

  @override
  State<InstancesPage> createState() => _InstancesPageState();
}

class _InstancesPageState extends State<InstancesPage> {
  Future<void> _action(_InstanceAction action, InstanceVm instance) async {
    switch (action) {
      case _InstanceAction.manage:
        widget.onOpen(instance);
        break;
      case _InstanceAction.duplicate:
        await widget.controller.duplicateInstance(instance.id);
        break;
      case _InstanceAction.export:
        final location = await getSaveLocation(
          suggestedName: '${instance.name}.mrpack',
          acceptedTypeGroups: const [
            XTypeGroup(label: 'Modrinth 整合包', extensions: ['mrpack']),
          ],
        );
        if (location == null) break;
        try {
          await widget.controller.exportModpack(instance.id, location.path);
          if (mounted) showToast(context, '正在导出整合包…');
        } catch (exception) {
          if (mounted) showToast(context, exception.toString(), error: true);
        }
        break;
      case _InstanceAction.repair:
        await widget.controller.repairInstance(instance.id);
        break;
      case _InstanceAction.openFolder:
        await widget.controller.openInstanceDir(instance.id);
        break;
      case _InstanceAction.delete:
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

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final instances = widget.controller.instances;
    return CustomScrollView(
      slivers: [
        SliverPadding(
          padding: const EdgeInsets.fromLTRB(28, 20, 28, 16),
          sliver: SliverToBoxAdapter(
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        '${instances.length} 个实例',
                        style: Theme.of(context).textTheme.titleLarge?.copyWith(
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        '选择实例启动游戏，或管理它的 Mod、世界与设置',
                        style: TextStyle(color: colors.onSurfaceVariant),
                      ),
                    ],
                  ),
                ),
                OutlinedButton.icon(
                  onPressed: widget.onImport,
                  icon: const Icon(Symbols.unarchive),
                  label: const Text('导入整合包'),
                ),
                const SizedBox(width: 8),
                M3EButton.icon(
                  onPressed: widget.onInstall,
                  size: M3EButtonSize.md,
                  icon: const Icon(Symbols.add),
                  label: const Text('安装新游戏'),
                ),
              ],
            ),
          ),
        ),
        if (instances.isEmpty)
          SliverFillRemaining(
            hasScrollBody: false,
            child: EmptyState(
              icon: Symbols.sports_esports,
              title: '还没有游戏实例',
              message: '安装一个 Minecraft 版本，或导入现成的整合包。',
              action: FilledButton.icon(
                onPressed: widget.onInstall,
                icon: const Icon(Symbols.add),
                label: const Text('安装游戏'),
              ),
            ),
          )
        else
          SliverPadding(
            padding: const EdgeInsets.fromLTRB(28, 0, 28, 28),
            sliver: SliverGrid.builder(
              gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                maxCrossAxisExtent: 600,
                mainAxisExtent: 210,
                crossAxisSpacing: 16,
                mainAxisSpacing: 16,
              ),
              itemCount: instances.length,
              itemBuilder: (context, index) {
                final instance = instances[index];
                return _InstanceCard(
                  instance: instance,
                  selected: instance.id == widget.selectedId,
                  onOpen: () => widget.onOpen(instance),
                  onLaunch: () => widget.onLaunch(instance),
                  onAction: (action) => _action(action, instance),
                );
              },
            ),
          ),
      ],
    );
  }
}

class _InstanceCard extends StatefulWidget {
  const _InstanceCard({
    required this.instance,
    required this.selected,
    required this.onOpen,
    required this.onLaunch,
    required this.onAction,
  });

  final InstanceVm instance;
  final bool selected;
  final VoidCallback onOpen;
  final VoidCallback onLaunch;
  final ValueChanged<_InstanceAction> onAction;

  @override
  State<_InstanceCard> createState() => _InstanceCardState();
}

class _InstanceCardState extends State<_InstanceCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final instance = widget.instance;
    final selected = widget.selected;
    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: AnimatedScale(
        scale: _hover ? 1.008 : 1,
        duration: const Duration(milliseconds: 160),
        curve: Curves.easeOutCubic,
        child: Material(
      color: colors.surfaceContainerLow,
      borderRadius: BorderRadius.circular(22),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: widget.onOpen,
        hoverColor: colors.surfaceContainerHighest.withValues(alpha: 0.5),
        child: Padding(
          padding: const EdgeInsets.all(18),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  _InstanceAvatar(instance: instance),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            Flexible(
                              child: Text(
                                instance.name,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: Theme.of(context).textTheme.titleMedium
                                    ?.copyWith(fontWeight: FontWeight.w700),
                              ),
                            ),
                            if (selected) ...[
                              const SizedBox(width: 6),
                              Icon(
                                Symbols.check_circle,
                                size: 16,
                                color: colors.primary,
                              ),
                            ],
                          ],
                        ),
                        const SizedBox(height: 3),
                        Text(
                          'Minecraft ${instance.version}',
                          style: TextStyle(
                            color: colors.onSurfaceVariant,
                            fontSize: 12,
                          ),
                        ),
                      ],
                    ),
                  ),
                  PopupMenuButton<_InstanceAction>(
                    tooltip: '更多',
                    icon: const Icon(Symbols.more_vert),
                    onSelected: widget.onAction,
                    itemBuilder: (context) => const [
                      PopupMenuItem(
                        value: _InstanceAction.manage,
                        child: _MenuRow(Symbols.settings, '管理实例'),
                      ),
                      PopupMenuItem(
                        value: _InstanceAction.duplicate,
                        child: _MenuRow(Symbols.copy_all, '复制实例'),
                      ),
                      PopupMenuItem(
                        value: _InstanceAction.export,
                        child: _MenuRow(Symbols.ios_share, '导出整合包'),
                      ),
                      PopupMenuItem(
                        value: _InstanceAction.repair,
                        child: _MenuRow(Symbols.build, '校验文件'),
                      ),
                      PopupMenuItem(
                        value: _InstanceAction.openFolder,
                        child: _MenuRow(Symbols.folder_open, '打开文件夹'),
                      ),
                      PopupMenuDivider(),
                      PopupMenuItem(
                        value: _InstanceAction.delete,
                        child: _MenuRow(Symbols.delete, '删除实例'),
                      ),
                    ],
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Wrap(
                spacing: 8,
                runSpacing: 6,
                children: [
                  LoaderBadge(
                    kind: instance.loaderKind,
                    buildNumber: instance.loaderBuild,
                  ),
                  if (instance.modCount > 0)
                    _Tag('${instance.modCount} Mods', colors.secondary),
                  if (instance.running) _Tag('运行中', colors.tertiary),
                  if (instance.lastPlayedAt != null)
                    _Tag(
                      formatRelativeTime(instance.lastPlayedAt!),
                      colors.onSurfaceVariant,
                    ),
                ],
              ),
              const Spacer(),
              Row(
                children: [
                  Expanded(
                    child: FilledButton.icon(
                      onPressed: widget.onLaunch,
                      icon: Icon(
                        instance.running ? Symbols.stop_circle : Symbols.play_arrow,
                      ),
                      label: Text(instance.running ? '停止' : '启动游戏'),
                    ),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton.icon(
                    onPressed: widget.onOpen,
                    icon: const Icon(Symbols.tune),
                    label: const Text('管理'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
        ),
      ),
    );
  }
}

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

class _Tag extends StatelessWidget {
  const _Tag(this.label, this.color);

  final String label;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(999),
      ),
      child: Text(
        label,
        style: TextStyle(
          fontSize: 10.5,
          fontWeight: FontWeight.w600,
          color: color,
        ),
      ),
    );
  }
}

class _InstanceAvatar extends StatelessWidget {
  const _InstanceAvatar({required this.instance});

  final InstanceVm instance;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Container(
      width: 54,
      height: 54,
      decoration: BoxDecoration(
        color: colors.primaryContainer,
        borderRadius: BorderRadius.circular(16),
      ),
      clipBehavior: Clip.antiAlias,
      child: instance.icon == null
          ? Icon(
              Symbols.terrain,
              color: colors.onPrimaryContainer,
              size: 28,
            )
          : Image.file(
              File(instance.icon!),
              fit: BoxFit.cover,
              errorBuilder: (_, __, ___) => Icon(
                Symbols.terrain,
                color: colors.onPrimaryContainer,
                size: 28,
              ),
            ),
    );
  }
}
