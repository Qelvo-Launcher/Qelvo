import 'dart:math' as math;

import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import 'brand_icons.dart';

export 'transitions.dart';

const kContentMaxWidth = 1180.0;
const kPagePadding = EdgeInsets.fromLTRB(20, 16, 20, 20);

/// Constrains a [ContentDialog] to a sensible size for the current window.
///
/// [maxWidth] and [maxHeight] describe the whole dialog, including its
/// padding. They are clamped so the dialog keeps a comfortable margin instead
/// of touching the window edges (the smallest supported window is 960×600).
BoxConstraints dialogConstraints(
  BuildContext context, {
  double maxWidth = 460,
  double maxHeight = 720,
}) {
  final size = MediaQuery.sizeOf(context);
  return BoxConstraints(
    maxWidth: math.max(280.0, math.min(maxWidth, size.width - 48)),
    maxHeight: math.max(240.0, math.min(maxHeight, size.height - 48)),
  );
}

TextStyle? fluentSecondary(BuildContext context) {
  final theme = FluentTheme.of(context);
  return theme.typography.body?.copyWith(
    color: theme.resources.textFillColorSecondary,
  );
}

Color fluentCardColor(BuildContext context) =>
    FluentTheme.of(context).cardColor;

Color fluentBorderColor(BuildContext context) =>
    FluentTheme.of(context).resources.controlStrokeColorDefault;

class QPageHeader extends StatelessWidget {
  const QPageHeader({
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
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 18),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: theme.typography.subtitle?.copyWith(
                    fontWeight: FontWeight.w600,
                  ),
                ),
                if (subtitle != null) ...[
                  const SizedBox(height: 2),
                  Text(
                    subtitle!,
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorSecondary,
                    ),
                  ),
                ],
              ],
            ),
          ),
          ...trailing.map(
            (widget) =>
                Padding(padding: const EdgeInsets.only(left: 8), child: widget),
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
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 8, top: 4),
      child: Row(
        children: [
          Text(
            label,
            style: theme.typography.bodyStrong?.copyWith(
              fontWeight: FontWeight.w600,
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
    final theme = FluentTheme.of(context);
    final accent = theme.accentColor;
    final (label, tint) = switch (kind) {
      'fabric' => ('Fabric', accent.light),
      'legacyfabric' => ('Legacy Fabric', accent.light),
      'quilt' => ('Quilt', accent.lighter),
      'forge' => ('Forge', accent.normal),
      'neoforge' => ('NeoForge', accent.normal),
      _ => ('Vanilla', theme.resources.textFillColorSecondary),
    };
    final asset = loaderIconAsset(kind) ?? 'minecraft';
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(4),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          BrandIcon(asset, size: 12, radius: 2),
          const SizedBox(width: 4),
          Text(
            buildNumber == null || buildNumber!.isEmpty
                ? tr(label)
                : '$label ${buildNumber!}',
            style: TextStyle(
              fontSize: 10.5,
              fontWeight: FontWeight.w500,
              color: tint,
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
    this.tint,
  });

  final IconData icon;
  final String label;
  final Color? tint;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final color = tint ?? theme.resources.textFillColorSecondary;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(icon, size: 14, color: color),
        const SizedBox(width: 4),
        Text(label, style: TextStyle(fontSize: 11, color: color)),
      ],
    );
  }
}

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
    final theme = FluentTheme.of(context);
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 380),
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                icon,
                size: 36,
                color: theme.resources.textFillColorTertiary,
              ),
              const SizedBox(height: 14),
              Text(
                title,
                textAlign: TextAlign.center,
                style: theme.typography.bodyStrong?.copyWith(
                  fontWeight: FontWeight.w600,
                ),
              ),
              const SizedBox(height: 4),
              Text(
                message,
                textAlign: TextAlign.center,
                style: theme.typography.caption?.copyWith(
                  color: theme.resources.textFillColorSecondary,
                ),
              ),
              if (action != null) ...[const SizedBox(height: 16), action!],
            ],
          ),
        ),
      ),
    );
  }
}

class ErrorBanner extends StatelessWidget {
  const ErrorBanner({super.key, required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
      decoration: BoxDecoration(
        color: Colors.red.normal.withValues(alpha: 0.08),
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: Colors.red.normal.withValues(alpha: 0.35)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(Symbols.error, size: 16, color: Colors.red.normal),
          const SizedBox(width: 8),
          Expanded(
            child: SelectableText(
              message,
              style: theme.typography.caption?.copyWith(
                color: Colors.red.normal,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class SetCardWidth extends StatelessWidget {
  const SetCardWidth({super.key, required this.width, required this.child});

  final double width;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Align(
      alignment: Alignment.topLeft,
      child: SizedBox(width: width, child: child),
    );
  }
}

/// Launch/stop control that shows preparation, installation and stopping
/// progress directly on the button. It listens to task progress on its own so
/// the surrounding page does not have to rebuild on every download tick.
class InstanceLaunchButton extends StatelessWidget {
  const InstanceLaunchButton({
    super.key,
    required this.controller,
    required this.instance,
    required this.onLaunch,
    this.expanded = false,
    this.onNeedsAccount,
  });

  final AppController controller;
  final InstanceVm instance;
  final VoidCallback onLaunch;
  final bool expanded;
  final VoidCallback? onNeedsAccount;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([controller, controller.tasksListenable]),
      builder: (context, _) {
        final latest =
            controller.instances
                .where((item) => item.id == instance.id)
                .firstOrNull ??
            instance;
        final operation = controller.operationFor(latest.id);
        final running = latest.running;
        final fontSize = expanded ? 14.0 : 12.5;
        final height = expanded ? 42.0 : 32.0;
        final iconSize = expanded ? 18.0 : 14.0;

        Widget child(String label, IconData icon) {
          return Row(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              Icon(icon, size: iconSize),
              const SizedBox(width: 7),
              Text(
                label,
                style: TextStyle(
                  fontSize: fontSize,
                  fontWeight: expanded ? FontWeight.w600 : FontWeight.w500,
                ),
              ),
            ],
          );
        }

        Widget progressChild(InstanceOperation op) {
          final progress = op.progress;
          return Row(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              SizedBox(
                width: iconSize - 2,
                height: iconSize - 2,
                child: ProgressRing(
                  value: progress == null ? null : progress * 100,
                  strokeWidth: 2,
                ),
              ),
              const SizedBox(width: 7),
              ConstrainedBox(
                constraints: BoxConstraints(
                  maxWidth: expanded ? double.infinity : 150,
                ),
                child: Text(
                  op.label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: fontSize,
                    fontWeight: FontWeight.w500,
                  ),
                ),
              ),
            ],
          );
        }

        Widget button({VoidCallback? onPressed, required Widget child}) {
          return SizedBox(
            height: height,
            width: expanded ? double.infinity : null,
            child: FilledButton(onPressed: onPressed, child: child),
          );
        }

        if (running) {
          if (operation != null && operation.isStopping) {
            return button(child: progressChild(operation));
          }
          return button(
            onPressed: onLaunch,
            child: child(tr('Stop game'), Symbols.stop_circle),
          );
        }

        if (operation != null) {
          return Tooltip(
            message: operation.message?.isNotEmpty == true
                ? operation.message!
                : operation.label,
            child: button(child: progressChild(operation)),
          );
        }

        if (!controller.hasAccount) {
          if (onNeedsAccount != null) {
            return button(
              onPressed: onNeedsAccount,
              child: child(tr('Add account to play'), Symbols.person_add),
            );
          }
          return Tooltip(
            message: tr('Add a Minecraft account before launching'),
            child: button(child: child(tr('No account'), Symbols.person_off)),
          );
        }

        return button(
          onPressed: onLaunch,
          child: child(tr('Launch game'), Symbols.play_arrow),
        );
      },
    );
  }
}

/// Inline progress banner for instance pages. It is only visible while a
/// background installation, repair or other blocking operation is running.
class InstanceOperationBanner extends StatelessWidget {
  const InstanceOperationBanner({
    super.key,
    required this.controller,
    required this.instanceId,
    this.onOpenTasks,
  });

  final AppController controller;
  final String instanceId;
  final VoidCallback? onOpenTasks;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: controller.tasksListenable,
      builder: (context, _) {
        final operation = controller.operationFor(instanceId);
        if (operation == null ||
            operation.isLaunching ||
            operation.isStopping) {
          return const SizedBox.shrink();
        }
        final theme = FluentTheme.of(context);
        final progress = operation.progress;
        return Container(
          margin: const EdgeInsets.fromLTRB(16, 10, 16, 0),
          padding: const EdgeInsets.fromLTRB(14, 10, 12, 10),
          decoration: BoxDecoration(
            color: theme.resources.subtleFillColorSecondary,
            borderRadius: BorderRadius.circular(4),
            border: Border.all(
              color: theme.resources.controlStrokeColorDefault,
            ),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  const SizedBox(
                    width: 14,
                    height: 14,
                    child: ProgressRing(strokeWidth: 2),
                  ),
                  const SizedBox(width: 9),
                  Expanded(
                    child: Text(
                      operation.message?.isNotEmpty == true
                          ? '${operation.label} · ${operation.message}'
                          : operation.label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: theme.typography.body?.copyWith(
                        fontWeight: FontWeight.w600,
                        fontSize: 12.5,
                      ),
                    ),
                  ),
                  if (operation.canCancel)
                    Tooltip(
                      message: tr('Cancel'),
                      child: IconButton(
                        onPressed: () =>
                            controller.cancelTask(operation.taskId!),
                        icon: const Icon(Symbols.close, size: 14),
                      ),
                    ),
                  if (onOpenTasks != null)
                    Button(
                      onPressed: onOpenTasks,
                      child: Text(tr('View tasks')),
                    ),
                ],
              ),
              const SizedBox(height: 8),
              ProgressBar(
                value: progress == null ? null : progress * 100,
                strokeWidth: 3,
              ),
              const SizedBox(height: 5),
              Text(
                tr(
                  'You can keep browsing while this runs. Progress stays visible here and in Tasks.',
                ),
                style: theme.typography.caption?.copyWith(
                  fontSize: 10.5,
                  color: theme.resources.textFillColorTertiary,
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

Future<bool> confirmDialog(
  BuildContext context, {
  required String title,
  required String message,
  String confirmLabel = 'OK',
  bool destructive = false,
}) async {
  final result = await showDialog<bool>(
    context: context,
    barrierDismissible: true,
    builder: (context) => ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 440),
      title: Text(title),
      content: Text(message),
      actions: [
        Button(
          onPressed: () => Navigator.pop(context, false),
          child: Text(tr('Cancel')),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, true),
          style: destructive
              ? ButtonStyle(
                  backgroundColor: WidgetStatePropertyAll(Colors.red.normal),
                )
              : null,
          child: Text(tr(confirmLabel)),
        ),
      ],
    ),
  );
  return result ?? false;
}

void showToast(BuildContext context, String message, {bool error = false}) {
  displayInfoBar(
    context,
    builder: (context, close) => InfoBar(
      title: Text(message),
      severity: error ? InfoBarSeverity.error : InfoBarSeverity.success,
      onClose: close,
    ),
  );
}
