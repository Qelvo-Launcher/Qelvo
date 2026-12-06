import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import '../ui/brand_icons.dart';
import '../ui/widgets.dart';

enum _InstanceAction { duplicate, export, repair, openFolder, delete }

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
      case _InstanceAction.duplicate:
        await widget.controller.duplicateInstance(instance.id);
        break;
      case _InstanceAction.export:
        final location = await getSaveLocation(
          suggestedName: '${instance.name}.mrpack',
          acceptedTypeGroups: [
            XTypeGroup(
              label: tr('Modrinth modpack'),
              extensions: const ['mrpack'],
            ),
          ],
        );
        if (location == null) break;
        try {
          await widget.controller.exportModpack(instance.id, location.path);
          if (mounted) showToast(context, tr('Exporting modpack…'));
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
          title: tr('Delete instance'),
          message: tr(
            "This removes the instance's mods, worlds and configuration. This cannot be undone.",
          ),
          confirmLabel: tr('Delete'),
          destructive: true,
        );
        if (confirmed) await widget.controller.deleteInstance(instance.id);
        break;
    }
  }

  @override
  Widget build(BuildContext context) {
    final instances = widget.controller.instances;
    return ScaffoldPage(
      padding: kPagePadding,
      content: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(bottom: 12),
            child: Row(
              children: [
                Text(
                  tr('{count} instances', {'count': instances.length}),
                  style: FluentTheme.of(context).typography.caption?.copyWith(
                    color: FluentTheme.of(context)
                        .resources
                        .textFillColorSecondary,
                  ),
                ),
                const Spacer(),
                Button(
                  onPressed: widget.onImport,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(Symbols.unarchive, size: 15),
                      const SizedBox(width: 6),
                      Text(tr('Import modpack')),
                    ],
                  ),
                ),
                const SizedBox(width: 6),
                FilledButton(
                  onPressed: widget.onInstall,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(Symbols.add, size: 15),
                      const SizedBox(width: 6),
                      Text(tr('Install new game')),
                    ],
                  ),
                ),
              ],
            ),
          ),
          Expanded(
            child: instances.isEmpty
                ? EmptyState(
                    icon: Symbols.sports_esports,
                    title: tr('No game instances'),
                    message: tr(
                      'Install a Minecraft version or import an existing modpack.',
                    ),
                    action: FilledButton(
                      onPressed: widget.onInstall,
                      child: Text(tr('Install game')),
                    ),
                  )
                : ListView.separated(
                    itemCount: instances.length,
                    separatorBuilder: (_, __) => const SizedBox(height: 6),
                    itemBuilder: (context, index) {
                      final instance = instances[index];
                      return _InstanceRow(
                        // Keep the row state (including an open menu) bound to
                        // its instance instead of being reused by index when
                        // the list changes.
                        key: ValueKey(instance.id),
                        controller: widget.controller,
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
      ),
    );
  }
}

class _InstanceRow extends StatefulWidget {
  const _InstanceRow({
    super.key,
    required this.controller,
    required this.instance,
    required this.selected,
    required this.onOpen,
    required this.onLaunch,
    required this.onAction,
  });

  final AppController controller;
  final InstanceVm instance;
  final bool selected;
  final VoidCallback onOpen;
  final VoidCallback onLaunch;
  final ValueChanged<_InstanceAction> onAction;

  @override
  State<_InstanceRow> createState() => _InstanceRowState();
}

class _InstanceRowState extends State<_InstanceRow> {
  final _flyout = FlyoutController();

  @override
  void dispose() {
    final flyout = _flyout;
    if (flyout.isOpen && flyout.isAttached) {
      // The row can disappear while its menu is open (for example when the
      // instance is removed by a refresh). The flyout lives in the navigator,
      // so it must be removed explicitly; defer it until unmounting is done.
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (flyout.isOpen) flyout.forceClose();
        flyout.dispose();
      });
    } else {
      flyout.dispose();
    }
    super.dispose();
  }

  void _act(_InstanceAction action) {
    _flyout.close();
    widget.onAction(action);
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final instance = widget.instance;
    final icon = instance.icon;
    final cacheSize = (44 * MediaQuery.devicePixelRatioOf(context)).round();
    return Card(
      padding: const EdgeInsets.fromLTRB(12, 9, 8, 9),
      borderColor: widget.selected ? theme.accentColor.normal : null,
      child: GestureDetector(
        onDoubleTap: widget.onOpen,
        child: Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(5),
              child: SizedBox(
                width: 44,
                height: 44,
                child: icon == null
                    ? const BrandIcon('minecraft', size: 44)
                    : Image.file(
                        File(icon),
                        fit: BoxFit.cover,
                        cacheWidth: cacheSize,
                        cacheHeight: cacheSize,
                        errorBuilder: (_, __, ___) =>
                            const BrandIcon('minecraft', size: 44),
                      ),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  Row(
                    children: [
                      Flexible(
                        child: Text(
                          instance.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.typography.bodyStrong?.copyWith(
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                      if (instance.running) ...[
                        const SizedBox(width: 8),
                        _MiniTag(tr('Running'), color: Colors.green.normal),
                      ],
                    ],
                  ),
                  const SizedBox(height: 3),
                  Wrap(
                    spacing: 8,
                    runSpacing: 3,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      Text(
                        tr('Minecraft {version}', {
                          'version': instance.version,
                        }),
                        style: theme.typography.caption?.copyWith(
                          color: theme.resources.textFillColorSecondary,
                        ),
                      ),
                      if (instance.loaderKind.isNotEmpty)
                        LoaderBadge(
                          kind: instance.loaderKind,
                          buildNumber: instance.loaderBuild,
                        ),
                      if (instance.modCount > 0)
                        _MiniTag(
                          tr('{count} Mods', {'count': instance.modCount}),
                        ),
                      if (instance.lastPlayedAt != null)
                        _MiniTag(formatRelativeTime(instance.lastPlayedAt!)),
                    ],
                  ),
                ],
              ),
            ),
            const SizedBox(width: 10),
            Button(onPressed: widget.onOpen, child: Text(tr('Settings'))),
            const SizedBox(width: 6),
            InstanceLaunchButton(
              controller: widget.controller,
              instance: instance,
              onLaunch: widget.onLaunch,
            ),
            const SizedBox(width: 4),
            FlyoutTarget(
              controller: _flyout,
              child: IconButton(
                onPressed: () => _flyout.showFlyout(
                  builder: (context) {
                    final operation = widget.controller.operationFor(
                      instance.id,
                    );
                    final blocked = operation != null || instance.running;
                    return MenuFlyout(
                      // Use the themed solid menu surface instead of the
                      // translucent acrylic backdrop, which renders as an
                      // incorrect grey panel on some platforms.
                      color: FluentTheme.of(context).menuColor,
                      items: [
                        MenuFlyoutItem(
                          text: Text(tr('Duplicate')),
                          onPressed: blocked
                              ? null
                              : () => _act(_InstanceAction.duplicate),
                        ),
                        MenuFlyoutItem(
                          text: Text(tr('Export modpack')),
                          onPressed: blocked
                              ? null
                              : () => _act(_InstanceAction.export),
                        ),
                        MenuFlyoutItem(
                          text: Text(tr('Verify files')),
                          onPressed: blocked
                              ? null
                              : () => _act(_InstanceAction.repair),
                        ),
                        MenuFlyoutItem(
                          text: Text(tr('Open game directory')),
                          onPressed: () => _act(_InstanceAction.openFolder),
                        ),
                        const MenuFlyoutSeparator(),
                        MenuFlyoutItem(
                          text: Text(
                            tr('Delete instance'),
                            style: TextStyle(color: Colors.red.normal),
                          ),
                          onPressed: blocked
                              ? null
                              : () => _act(_InstanceAction.delete),
                        ),
                      ],
                    );
                  },
                ),
                icon: const Icon(Symbols.more_vert, size: 16),
              ),
            ),
            const SizedBox(width: 4),
          ],
        ),
      ),
    );
  }
}

class _MiniTag extends StatelessWidget {
  const _MiniTag(this.label, {this.color});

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
        style: TextStyle(
          fontSize: 9.5,
          color: tint,
          fontWeight: FontWeight.w500,
        ),
      ),
    );
  }
}
