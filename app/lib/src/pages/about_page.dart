import 'package:fluent_ui/fluent_ui.dart';

import '../controller.dart';
import '../l10n.dart';
import '../ui/brand_icons.dart';
import '../ui/widgets.dart';

class AboutPage extends StatelessWidget {
  const AboutPage({super.key, required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return ScaffoldPage(
      padding: kPagePadding,
      content: SingleChildScrollView(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 760),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    const BrandIcon('qelvo', size: 72, radius: 14),
                    const SizedBox(width: 18),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            'Qelvo',
                            style: theme.typography.title?.copyWith(
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          const SizedBox(height: 4),
                          Text(
                            tr('Version {version}', {
                              'version': controller.version,
                            }),
                            style: theme.typography.caption?.copyWith(
                              color: theme.resources.textFillColorSecondary,
                            ),
                          ),
                          const SizedBox(height: 6),
                          Text(
                            tr(
                              'A fast, cross-platform Minecraft: Java Edition launcher built with Flutter and Rust.',
                            ),
                            style: theme.typography.caption?.copyWith(
                              color: theme.resources.textFillColorSecondary,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 24),
                _Section(
                  title: tr('Environment'),
                  children: [
                    _InfoRow(
                      tr('Operating system'),
                      '${controller.os} · ${controller.arch}',
                    ),
                    _InfoRow(tr('Data directory'), controller.dataDir),
                    _InfoRow(tr('Game directory'), controller.gameRoot),
                    Padding(
                      padding: const EdgeInsets.fromLTRB(14, 6, 14, 12),
                      child: Wrap(
                        spacing: 6,
                        children: [
                          Button(
                            onPressed: () =>
                                controller.openPath(controller.dataDir),
                            child: Text(tr('Open data directory')),
                          ),
                          Button(
                            onPressed: () =>
                                controller.openPath(controller.gameRoot),
                            child: Text(tr('Open game directory')),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                _Section(
                  title: tr('Components'),
                  children: [
                    const Padding(
                      padding: EdgeInsets.all(14),
                      child: Wrap(
                        spacing: 20,
                        runSpacing: 14,
                        children: [
                          _Component('Minecraft', 'minecraft'),
                          _Component('Fabric', 'fabric'),
                          _Component('Quilt', 'quilt'),
                          _Component('Forge', 'forge'),
                          _Component('NeoForge', 'neoforge'),
                          _Component('Modrinth', 'modrinth'),
                          _Component('CurseForge', 'curseforge'),
                          _Component('Java', 'java'),
                          _Component('Microsoft', 'microsoft'),
                        ],
                      ),
                    ),
                  ],
                ),
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Text(
                    tr(
                      'Qelvo uses Flutter and Rust. Minecraft files come from Mojang, Fabric, Forge, NeoForge, Quilt and Azul. '
                      'Brand marks belong to their respective owners and are used only to identify the corresponding platforms.',
                    ),
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorTertiary,
                      height: 1.5,
                    ),
                  ),
                ),
                const SizedBox(height: 30),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Component extends StatelessWidget {
  const _Component(this.label, this.asset);

  final String label;
  final String asset;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        BrandIcon(asset, size: 20, radius: 3),
        const SizedBox(width: 7),
        Text(label, style: theme.typography.caption),
      ],
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.title, required this.children});

  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 2, bottom: 6),
            child: Text(
              title,
              style: theme.typography.bodyStrong?.copyWith(
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          Card(
            padding: EdgeInsets.zero,
            child: Column(
              children: [
                for (var index = 0; index < children.length; index++) ...[
                  if (index > 0)
                    Container(
                      height: 1,
                      color: theme.resources.dividerStrokeColorDefault,
                    ),
                  children[index],
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _InfoRow extends StatelessWidget {
  const _InfoRow(this.label, this.value);

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 130,
            child: Text(
              label,
              style: theme.typography.caption?.copyWith(
                color: theme.resources.textFillColorSecondary,
              ),
            ),
          ),
          Expanded(
            child: SelectableText(value, style: theme.typography.caption),
          ),
        ],
      ),
    );
  }
}
