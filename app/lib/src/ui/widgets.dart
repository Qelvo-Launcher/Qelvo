import 'dart:io';

import 'package:material_3_expressive/material_3_expressive.dart';
import 'package:material_ui/material_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../model.dart';

const kContentMaxWidth = 1280.0;
const kPagePadding = EdgeInsets.fromLTRB(32, 24, 32, 32);

class PageHeader extends StatelessWidget {
  const PageHeader({
    super.key,
    required this.title,
    this.subtitle,
    this.trailing = const <Widget>[],
  });

  final String title;
  final String? subtitle;
  final List<Widget> trailing;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return Padding(
      padding: const EdgeInsets.only(bottom: 24),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: text.headlineMedium?.copyWith(
                    fontWeight: FontWeight.w700,
                    letterSpacing: -0.5,
                    color: colors.onSurface,
                  ),
                ),
                if (subtitle != null) ...[
                  const SizedBox(height: 6),
                  Text(
                    subtitle!,
                    style: text.bodyLarge?.copyWith(
                      color: colors.onSurfaceVariant,
                    ),
                  ),
                ],
              ],
            ),
          ),
          ...trailing.map(
            (widget) => Padding(
              padding: const EdgeInsets.only(left: 12),
              child: widget,
            ),
          ),
        ],
      ),
    );
  }
}

class SectionLabel extends StatelessWidget {
  const SectionLabel(this.label, {super.key, this.trailing});

  final String label;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 12, top: 8),
      child: Row(
        children: [
          Text(
            label,
            style: theme.textTheme.titleMedium?.copyWith(
              fontWeight: FontWeight.w700,
            ),
          ),
          const Spacer(),
          if (trailing != null) trailing!,
        ],
      ),
    );
  }
}

class LoaderBadge extends StatelessWidget {
  const LoaderBadge({super.key, required this.kind, this.buildNumber});

  final String kind;
  final String? buildNumber;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final (label, icon, tint) = switch (kind) {
      'fabric' => ('Fabric', Symbols.extension, colors.tertiary),
      'legacyfabric' => ('Legacy Fabric', Symbols.extension, colors.tertiary),
      'quilt' => ('Quilt', Symbols.layers, colors.secondary),
      'forge' => ('Forge', Symbols.handyman, colors.primary),
      'neoforge' => ('NeoForge', Symbols.bolt, colors.primary),
      _ => ('原版', Symbols.grass, colors.onSurfaceVariant),
    };
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(999),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 14, color: tint),
          const SizedBox(width: 6),
          Text(
            buildNumber == null || buildNumber!.isEmpty
                ? label
                : '$label ${buildNumber!}',
            style: Theme.of(context).textTheme.labelMedium?.copyWith(
              color: tint,
              fontWeight: FontWeight.w700,
            ),
          ),
        ],
      ),
    );
  }
}

class MetricPill extends StatelessWidget {
  const MetricPill({
    super.key,
    required this.icon,
    required this.label,
    this.color,
  });

  final IconData icon;
  final String label;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final tint = color ?? colors.onSurfaceVariant;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(icon, size: 15, color: tint),
        const SizedBox(width: 5),
        Text(
          label,
          style: Theme.of(context).textTheme.labelMedium?.copyWith(color: tint),
        ),
      ],
    );
  }
}

class InstanceCard extends StatefulWidget {
  const InstanceCard({
    super.key,
    required this.instance,
    required this.onOpen,
    required this.onPlay,
    required this.onStop,
    required this.onMenu,
  });

  final InstanceVm instance;
  final VoidCallback onOpen;
  final VoidCallback onPlay;
  final VoidCallback onStop;
  final ValueChanged<InstanceMenuAction> onMenu;

  @override
  State<InstanceCard> createState() => _InstanceCardState();
}

enum InstanceMenuAction { edit, duplicate, export, repair, openFolder, delete }

class _InstanceCardState extends State<InstanceCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final instance = widget.instance;
    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: AnimatedScale(
        scale: _hover ? 1.012 : 1,
        duration: const Duration(milliseconds: 180),
        curve: Curves.easeOutCubic,
        child: M3ECard(
          variant: M3ECardVariant.filled,
          color: Color.alphaBlend(
            colors.primary.withValues(alpha: _hover ? 0.09 : 0.05),
            colors.surfaceContainerLow,
          ),
          onPressed: widget.onOpen,
          child: Padding(
            padding: const EdgeInsets.all(18),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    _InstanceAvatar(
                      iconPath: instance.icon,
                      running: instance.running,
                    ),
                    const SizedBox(width: 14),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            instance.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: text.titleLarge?.copyWith(
                              fontWeight: FontWeight.w700,
                              letterSpacing: -0.2,
                            ),
                          ),
                          const SizedBox(height: 4),
                          Text(
                            'Minecraft ${instance.version}',
                            style: text.bodyMedium?.copyWith(
                              color: colors.onSurfaceVariant,
                            ),
                          ),
                        ],
                      ),
                    ),
                    PopupMenuButton<InstanceMenuAction>(
                      tooltip: '更多操作',
                      icon: const Icon(Symbols.more_vert),
                      onSelected: widget.onMenu,
                      itemBuilder: (context) => const [
                        PopupMenuItem(
                          value: InstanceMenuAction.edit,
                          child: ListTile(
                            leading: Icon(Symbols.edit),
                            title: Text('编辑'),
                            contentPadding: EdgeInsets.zero,
                          ),
                        ),
                        PopupMenuItem(
                          value: InstanceMenuAction.duplicate,
                          child: ListTile(
                            leading: Icon(Symbols.copy_all),
                            title: Text('复制'),
                            contentPadding: EdgeInsets.zero,
                          ),
                        ),
                        PopupMenuItem(
                          value: InstanceMenuAction.export,
                          child: ListTile(
                            leading: Icon(Symbols.ios_share),
                            title: Text('导出整合包'),
                            contentPadding: EdgeInsets.zero,
                          ),
                        ),
                        PopupMenuItem(
                          value: InstanceMenuAction.repair,
                          child: ListTile(
                            leading: Icon(Symbols.build),
                            title: Text('校验文件'),
                            contentPadding: EdgeInsets.zero,
                          ),
                        ),
                        PopupMenuItem(
                          value: InstanceMenuAction.openFolder,
                          child: ListTile(
                            leading: Icon(Symbols.folder_open),
                            title: Text('打开文件夹'),
                            contentPadding: EdgeInsets.zero,
                          ),
                        ),
                        PopupMenuDivider(),
                        PopupMenuItem(
                          value: InstanceMenuAction.delete,
                          child: ListTile(
                            leading: Icon(Symbols.delete),
                            title: Text('删除'),
                            contentPadding: EdgeInsets.zero,
                          ),
                        ),
                      ],
                    ),
                  ],
                ),
                const SizedBox(height: 16),
                Wrap(
                  spacing: 14,
                  runSpacing: 8,
                  children: [
                    LoaderBadge(
                      kind: instance.loaderKind,
                      buildNumber: instance.loaderBuild,
                    ),
                    MetricPill(
                      icon: Symbols.inventory_2,
                      label: '${instance.modCount} 个 Mod',
                    ),
                    MetricPill(
                      icon: Symbols.memory,
                      label: _memoryLabel(instance.memoryMaxMb),
                    ),
                    MetricPill(
                      icon: Symbols.schedule,
                      label: formatRelativeTime(instance.lastPlayedAt ?? 0),
                    ),
                  ],
                ),
                const SizedBox(height: 18),
                Row(
                  children: [
                    Expanded(
                      child: FilledButton.icon(
                        onPressed: instance.running ? widget.onStop : widget.onPlay,
                        icon: Icon(
                          instance.running ? Symbols.stop_circle : Symbols.play_arrow,
                        ),
                        label: Text(instance.running ? '停止' : '启动游戏'),
                        style: FilledButton.styleFrom(
                          minimumSize: const Size(0, 44),
                        ),
                      ),
                    ),
                    const SizedBox(width: 10),
                    OutlinedButton.icon(
                      onPressed: widget.onOpen,
                      icon: const Icon(Symbols.tune),
                      label: const Text('管理'),
                      style: OutlinedButton.styleFrom(
                        minimumSize: const Size(0, 44),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  String _memoryLabel(int mb) {
    if (mb >= 1024) {
      final gb = mb / 1024;
      return '${gb == gb.roundToDouble() ? gb.round() : gb.toStringAsFixed(1)} GB';
    }
    return '$mb MB';
  }
}

class _InstanceAvatar extends StatelessWidget {
  const _InstanceAvatar({this.iconPath, required this.running});

  final String? iconPath;
  final bool running;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    return SizedBox(
      width: 54,
      height: 54,
      child: Stack(
        clipBehavior: Clip.none,
        children: [
          Container(
            width: 54,
            height: 54,
            decoration: BoxDecoration(
              color: colors.primaryContainer,
              borderRadius: BorderRadius.circular(16),
            ),
            clipBehavior: Clip.antiAlias,
            child: iconPath == null
                ? Icon(
                    Symbols.terrain,
                    color: colors.onPrimaryContainer,
                    size: 28,
                  )
                : Image.file(
                    File(iconPath!),
                    fit: BoxFit.cover,
                    errorBuilder: (context, error, stack) => Icon(
                      Symbols.terrain,
                      color: colors.onPrimaryContainer,
                      size: 28,
                    ),
                  ),
          ),
          if (running)
            Positioned(
              right: -3,
              bottom: -3,
              child: Container(
                width: 16,
                height: 16,
                decoration: BoxDecoration(
                  color: colors.primary,
                  shape: BoxShape.circle,
                  border: Border.all(
                    color: colors.surfaceContainerLow,
                    width: 2.5,
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Small indirection kept for the eventual web target.
class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    required this.icon,
    required this.title,
    required this.message,
    this.action,
  });

  final IconData icon;
  final String title;
  final String message;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 420),
        child: Padding(
          padding: const EdgeInsets.all(32),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 84,
                height: 84,
                decoration: BoxDecoration(
                  color: colors.secondaryContainer,
                  borderRadius: BorderRadius.circular(28),
                ),
                child: Icon(
                  icon,
                  size: 40,
                  color: colors.onSecondaryContainer,
                ),
              ),
              const SizedBox(height: 20),
              Text(
                title,
                textAlign: TextAlign.center,
                style: text.titleLarge?.copyWith(fontWeight: FontWeight.w700),
              ),
              const SizedBox(height: 8),
              Text(
                message,
                textAlign: TextAlign.center,
                style: text.bodyMedium?.copyWith(
                  color: colors.onSurfaceVariant,
                  height: 1.5,
                ),
              ),
              if (action != null) ...[
                const SizedBox(height: 22),
                action!,
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class ErrorBanner extends StatelessWidget {
  const ErrorBanner({super.key, required this.message, this.onDismiss});

  final String message;
  final VoidCallback? onDismiss;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    return Container(
      margin: const EdgeInsets.only(bottom: 20),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: colors.errorContainer,
        borderRadius: BorderRadius.circular(16),
      ),
      child: Row(
        children: [
          Icon(Symbols.error, color: colors.onErrorContainer),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              message,
              style: TextStyle(color: colors.onErrorContainer),
            ),
          ),
          if (onDismiss != null)
            IconButton(
              onPressed: onDismiss,
              icon: Icon(Symbols.close, color: colors.onErrorContainer),
            ),
        ],
      ),
    );
  }
}

class SetCardWidth extends StatelessWidget {
  const SetCardWidth({super.key, required this.child, this.width = 360});

  final Widget child;
  final double width;

  @override
  Widget build(BuildContext context) {
    return SizedBox(width: width, child: child);
  }
}

Future<bool> confirmDialog(
  BuildContext context, {
  required String title,
  required String message,
  String confirmLabel = '确认',
  bool destructive = false,
}) async {
  final colors = M3ETheme.of(context).colorScheme;
  final result = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      icon: Icon(destructive ? Symbols.warning : Symbols.help, color: destructive ? colors.error : null),
      title: Text(title),
      content: Text(message),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('取消'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(true),
          style: destructive
              ? FilledButton.styleFrom(
                  backgroundColor: colors.error,
                  foregroundColor: colors.onError,
                )
              : null,
          child: Text(confirmLabel),
        ),
      ],
    ),
  );
  return result ?? false;
}

void showToast(BuildContext context, String message, {bool error = false}) {
  final colors = M3ETheme.of(context).colorScheme;
  ScaffoldMessenger.of(context)
    ..clearSnackBars()
    ..showSnackBar(
      SnackBar(
        content: Text(message),
        behavior: SnackBarBehavior.floating,
        backgroundColor: error ? colors.errorContainer : null,
        showCloseIcon: true,
      ),
    );
}
