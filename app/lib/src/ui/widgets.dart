import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import 'brand_icons.dart';

const kContentMaxWidth = 1180.0;
const kPagePadding = EdgeInsets.fromLTRB(20, 16, 20, 20);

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
            (widget) => Padding(
              padding: const EdgeInsets.only(left: 8),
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
                ? label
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
        Text(
          label,
          style: TextStyle(fontSize: 11, color: color),
        ),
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
              if (action != null) ...[
                const SizedBox(height: 16),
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
              style: theme.typography.caption?.copyWith(color: Colors.red.normal),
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
      title: Text(title),
      content: Text(message),
      actions: [
        Button(
          onPressed: () => Navigator.pop(context, false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, true),
          style: destructive
              ? ButtonStyle(
                  backgroundColor: WidgetStatePropertyAll(Colors.red.normal),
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
  displayInfoBar(
    context,
    builder: (context, close) => InfoBar(
      title: Text(message),
      severity: error ? InfoBarSeverity.error : InfoBarSeverity.success,
      onClose: close,
    ),
  );
}
