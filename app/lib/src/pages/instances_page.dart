import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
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
          acceptedTypeGroups: const [
            XTypeGroup(label: 'Modrinth modpack', extensions: ['mrpack']),
          ],
        );
        if (location == null) break;
        try {
          await widget.controller.exportModpack(instance.id, location.path);
          if (mounted) showToast(context, 'Exporting modpack…');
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
          title: 'Delete instance',
          message: "This removes the instance's mods, worlds and configuration. This cannot be undone.",
          confirmLabel: 'Delete',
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
                  '${instances.length} instances',
                  style: FluentTheme.of(context).typography.caption?.copyWith(
                    color: FluentTheme.of(
                      context,
                    ).resources.textFillColorSecondary,
                  ),
                ),
                const Spacer(),
                Button(
                  onPressed: widget.onImport,
                  child: const Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(Symbols.unarchive, size: 15),
                      SizedBox(width: 6),
                      Text('Import modpack'),
                    ],
                  ),
                ),
                const SizedBox(width: 6),
                FilledButton(
                  onPressed: widget.onInstall,
                  child: const Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(Symbols.add, size: 15),
                      SizedBox(width: 6),
                      Text('Install new game'),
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
                    title: 'No game instances',
                    message: 'Install a Minecraft version or import an existing modpack.',
                    action: FilledButton(
                      onPressed: widget.onInstall,
                      child: const Text('Install game'),
                    ),
                  )
                : ListView.separated(
                    itemCount: instances.length,
                    separatorBuilder: (_, __) => const SizedBox(height: 6),
                    itemBuilder: (context, index) {
                      final instance = instances[index];
                      return _InstanceRow(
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

class _InstanceRow extends StatelessWidget {
  const _InstanceRow({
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
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final icon = instance.icon;
    return Card(
      padding: EdgeInsets.zero,
      borderColor: selected ? theme.accentColor.normal : null,
      child: GestureDetector(
        onDoubleTap: onOpen,
        child: Row(
          children: [
            const SizedBox(width: 12),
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
                        _MiniTag('Running', color: Colors.green.normal),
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
                        'Minecraft ${instance.version}',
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
                        _MiniTag('${instance.modCount} Mods'),
                      if (instance.lastPlayedAt != null)
                        _MiniTag(
                          formatRelativeTime(instance.lastPlayedAt!),
                        ),
                    ],
                  ),
                ],
              ),
            ),
            Button(
              onPressed: onOpen,
              child: const Text('Settings'),
            ),
            const SizedBox(width: 6),
            FilledButton(
              onPressed: onLaunch,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(
                    instance.running ? Symbols.stop : Symbols.play_arrow,
                    size: 14,
                  ),
                  const SizedBox(width: 5),
                  Text(instance.running ? 'Stop' : 'Launch'),
                ],
              ),
            ),
            const SizedBox(width: 4),
            DropDownButton(
              buttonBuilder: (context, open) => IconButton(
                onPressed: open,
                icon: const Icon(Symbols.more_vert, size: 16),
              ),
              items: [
                MenuFlyoutItem(
                  text: const Text('Duplicate'),
                  onPressed: () => onAction(_InstanceAction.duplicate),
                ),
                MenuFlyoutItem(
                  text: const Text('Export modpack'),
                  onPressed: () => onAction(_InstanceAction.export),
                ),
                MenuFlyoutItem(
                  text: const Text('Verify files'),
                  onPressed: () => onAction(_InstanceAction.repair),
                ),
                MenuFlyoutItem(
                  text: const Text('Open game directory'),
                  onPressed: () => onAction(_InstanceAction.openFolder),
                ),
                const MenuFlyoutSeparator(),
                MenuFlyoutItem(
                  text: const Text('Delete instance'),
                  onPressed: () => onAction(_InstanceAction.delete),
                ),
              ],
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
