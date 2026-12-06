import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import 'widgets.dart';

/// Lists prerequisites and lets the user choose a version for each one.
///
/// This widget is embedded directly in the install/update dialogs so the whole
/// flow stays in one dialog. It can also be wrapped by
/// [showDependencyDialog] for review-only contexts such as local imports.
class DependencyEditor extends StatefulWidget {
  const DependencyEditor({
    super.key,
    required this.controller,
    required this.instanceId,
    required this.groups,
    this.onMissingChanged,
    this.onBusyChanged,
  });

  final AppController controller;
  final String instanceId;
  final List<DependencyGroupVm> groups;
  final ValueChanged<bool>? onMissingChanged;
  final ValueChanged<bool>? onBusyChanged;

  @override
  State<DependencyEditor> createState() => _DependencyEditorState();
}

class _DependencyEntry {
  _DependencyEntry({
    required this.filteredVersions,
    required this.selected,
    required this.requiredVersionId,
    required this.requiredVersionNumber,
  }) : versions = filteredVersions;

  List<DependencyVm> filteredVersions;
  List<DependencyVm>? allVersions;
  List<DependencyVm> versions;
  DependencyVm selected;
  final String requiredVersionId;
  final String requiredVersionNumber;
  bool installing = false;
}

class _DependencyEditorState extends State<DependencyEditor> {
  late final List<_DependencyEntry> _entries = widget.groups
      .map((group) {
        final versions = group.versions.isEmpty
            ? [group.dependency]
            : group.versions;
        final selected = versions.firstWhere(
          (version) => version.versionId == group.dependency.versionId,
          orElse: () => group.dependency,
        );
        return _DependencyEntry(
          filteredVersions: versions,
          selected: selected,
          requiredVersionId: group.dependency.versionId,
          requiredVersionNumber: group.dependency.versionNumber,
        );
      })
      .toList(growable: false);

  bool _showAllVersions = false;
  bool _loadingAllVersions = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _notify());
  }

  void _notify() {
    if (!mounted) return;
    widget.onMissingChanged?.call(
      _entries.any((entry) => entry.selected.needsAttention),
    );
    widget.onBusyChanged?.call(_entries.any((entry) => entry.installing));
  }

  Future<void> _install(_DependencyEntry entry) async {
    setState(() => entry.installing = true);
    _notify();
    try {
      final taskId = await widget.controller.installDependency(
        widget.instanceId,
        entry.selected,
      );
      final task = await widget.controller.awaitTask(taskId);
      if (!mounted) return;
      if (task?.status == 'done') {
        await widget.controller.refresh();
        if (!mounted) return;
        setState(() {
          _markInstalled(
            entry,
            entry.selected.versionId,
            entry.selected.versionNumber,
            entry.selected.fileName,
          );
        });
      } else {
        showToast(
          context,
          task?.error ??
              tr('Could not install {name}', {'name': entry.selected.name}),
          error: true,
        );
      }
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) {
        setState(() => entry.installing = false);
        _notify();
      }
    }
  }

  void _select(_DependencyEntry entry, String? versionId) {
    if (versionId == null) return;
    setState(() {
      entry.selected = entry.versions.firstWhere(
        (version) => version.versionId == versionId,
        orElse: () => entry.selected,
      );
    });
    _notify();
  }

  Future<void> _setShowAllVersions(bool value) async {
    if (value == _showAllVersions || _loadingAllVersions) return;
    if (!value) {
      setState(() {
        _showAllVersions = false;
        for (final entry in _entries) {
          entry.versions = entry.filteredVersions;
          _ensureSelection(entry);
        }
      });
      _notify();
      return;
    }
    setState(() {
      _showAllVersions = true;
      _loadingAllVersions = true;
    });
    try {
      final pending = _entries
          .where((entry) => entry.allVersions == null)
          .toList(growable: false);
      if (pending.isNotEmpty) {
        final results = await widget.controller.listDependencyVersions(
          widget.instanceId,
          pending.map((entry) => entry.selected).toList(growable: false),
          includeAll: true,
        );
        if (!mounted) return;
        setState(() {
          for (var index = 0; index < pending.length; index++) {
            if (index < results.length && results[index].isNotEmpty) {
              pending[index].allVersions = results[index];
            }
          }
          for (final entry in _entries) {
            entry.versions = entry.allVersions ?? entry.filteredVersions;
            _ensureSelection(entry);
          }
        });
      } else {
        setState(() {
          for (final entry in _entries) {
            entry.versions = entry.allVersions ?? entry.filteredVersions;
            _ensureSelection(entry);
          }
        });
      }
      _notify();
    } catch (exception) {
      if (!mounted) return;
      setState(() => _showAllVersions = false);
      showToast(
        context,
        tr('Could not load all versions: {error}', {'error': exception}),
        error: true,
      );
    } finally {
      if (mounted) setState(() => _loadingAllVersions = false);
    }
  }

  void _ensureSelection(_DependencyEntry entry) {
    final selected = entry.versions
        .where((version) => version.versionId == entry.selected.versionId)
        .firstOrNull;
    if (selected != null) {
      entry.selected = selected;
      return;
    }
    final recommended = entry.versions
        .where((version) => version.versionId == entry.requiredVersionId)
        .firstOrNull;
    entry.selected = recommended ?? entry.versions.first;
  }

  void _markInstalled(
    _DependencyEntry entry,
    String versionId,
    String versionNumber,
    String fileName,
  ) {
    List<DependencyVm> mark(List<DependencyVm> versions) => versions
        .map(
          (version) => version.copyWith(
            installed: true,
            installedVersion: versionNumber,
            installedVersionId: versionId,
            installedFileName: fileName,
          ),
        )
        .toList(growable: false);
    entry.filteredVersions = mark(entry.filteredVersions);
    entry.allVersions = entry.allVersions == null
        ? null
        : mark(entry.allVersions!);
    entry.versions = mark(entry.versions);
    entry.selected = entry.versions.firstWhere(
      (version) => version.versionId == versionId,
      orElse: () => entry.selected,
    );
  }

  @override
  Widget build(BuildContext context) {
    if (_entries.isEmpty) {
      return Center(child: Text(tr('No prerequisites')));
    }
    final theme = FluentTheme.of(context);
    final hasUnresolved = _entries.any((entry) => !entry.selected.installable);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            ToggleSwitch(
              checked: _showAllVersions,
              onChanged: _loadingAllVersions ? null : _setShowAllVersions,
              content: Text(tr('Show all versions')),
            ),
            if (_loadingAllVersions) ...[
              const SizedBox(width: 8),
              const SizedBox(
                width: 12,
                height: 12,
                child: ProgressRing(strokeWidth: 2),
              ),
            ],
          ],
        ),
        if (_showAllVersions)
          Text(
            tr('Includes versions for other game versions and loaders.'),
            style: theme.typography.caption?.copyWith(
              color: theme.resources.textFillColorTertiary,
            ),
          ),
        const SizedBox(height: 6),
        if (hasUnresolved) ...[
          Text(
            tr(
              'Some prerequisites could not be matched to Modrinth or '
              'CurseForge and must be installed manually.',
            ),
            style: theme.typography.caption?.copyWith(
              color: Colors.orange.normal,
            ),
          ),
          const SizedBox(height: 6),
        ],
        Expanded(
          child: ListView.separated(
            itemCount: _entries.length,
            separatorBuilder: (_, _) => const SizedBox(height: 4),
            itemBuilder: (context, index) {
              final entry = _entries[index];
              return _DependencyRow(
                entry: entry,
                installing: entry.installing,
                onSelect: (versionId) => _select(entry, versionId),
                onInstall: () => _install(entry),
                versionLabel: (version) => _versionLabel(entry, version),
              );
            },
          ),
        ),
      ],
    );
  }

  String _versionLabel(_DependencyEntry entry, DependencyVm version) {
    final label = version.versionNumber.isNotEmpty
        ? version.versionNumber
        : version.versionId;
    final markers = <String>[];
    if (entry.requiredVersionId.isNotEmpty &&
        version.versionId == entry.requiredVersionId) {
      markers.add(tr('recommended'));
    }
    if (version.installed &&
        version.installedVersionId.isNotEmpty &&
        version.versionId == version.installedVersionId) {
      markers.add(tr('installed'));
    }
    return markers.isEmpty ? label : '$label · ${markers.join(', ')}';
  }
}

class _DependencyRow extends StatelessWidget {
  const _DependencyRow({
    required this.entry,
    required this.installing,
    required this.onSelect,
    required this.onInstall,
    required this.versionLabel,
  });

  final _DependencyEntry entry;
  final bool installing;
  final ValueChanged<String?> onSelect;
  final VoidCallback onInstall;
  final String Function(DependencyVm version) versionLabel;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final selected = entry.selected;
    final needsInstall = selected.needsAttention && selected.installable;
    final canChoose = selected.installable && entry.versions.length > 1;
    return Card(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
      child: Row(
        children: [
          Icon(
            selected.installable ? Symbols.extension : Symbols.help_outline,
            size: 18,
            color: theme.resources.textFillColorSecondary,
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  selected.name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: theme.typography.body?.copyWith(
                    fontWeight: FontWeight.w500,
                  ),
                ),
                Text(
                  entry.requiredVersionNumber.isEmpty
                      ? tr('Choose a compatible version')
                      : tr('Recommended {version}', {
                          'version': entry.requiredVersionNumber,
                        }),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          _DependencyStatus(dependency: selected),
          const SizedBox(width: 8),
          SizedBox(
            width: 196,
            child: canChoose
                ? ComboBox<String>(
                    value: selected.versionId,
                    isExpanded: true,
                    items: [
                      for (final version in entry.versions)
                        ComboBoxItem(
                          value: version.versionId,
                          child: Text(
                            versionLabel(version),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                    ],
                    onChanged: installing ? null : onSelect,
                  )
                : Text(
                    selected.installable
                        ? selected.versionNumber.isEmpty
                              ? tr('Version unavailable')
                              : selected.versionNumber
                        : tr('Not available on Modrinth or CurseForge'),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorSecondary,
                    ),
                  ),
          ),
          const SizedBox(width: 8),
          SizedBox(
            width: 82,
            height: 30,
            child: needsInstall
                ? FilledButton(
                    onPressed: installing ? null : onInstall,
                    child: installing
                        ? const SizedBox(
                            width: 12,
                            height: 12,
                            child: ProgressRing(strokeWidth: 2),
                          )
                        : Text(tr('Install')),
                  )
                : selected.installed
                ? Icon(
                    Symbols.check_circle,
                    size: 18,
                    color: Colors.green.normal,
                  )
                : const SizedBox.shrink(),
          ),
        ],
      ),
    );
  }
}

class _DependencyStatus extends StatelessWidget {
  const _DependencyStatus({required this.dependency});

  final DependencyVm dependency;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final (label, color) = !dependency.installable
        ? (tr('Unavailable'), theme.resources.textFillColorTertiary)
        : dependency.installed && !dependency.versionMatches
        ? (
            tr('Installed {version}', {'version': dependency.installedVersion}),
            Colors.orange.normal,
          )
        : dependency.installed
        ? (tr('Installed'), Colors.green.normal)
        : (tr('Missing'), Colors.red.normal);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(4),
      ),
      child: Text(
        label,
        style: theme.typography.caption?.copyWith(
          color: color,
          fontSize: 11,
          fontWeight: FontWeight.w500,
        ),
      ),
    );
  }
}

/// Opens prerequisites in a read/install-only dialog. Used after importing
/// local mods, where there is no outer install dialog to extend.
Future<void> showDependencyDialog(
  BuildContext context, {
  required AppController controller,
  required String instanceId,
  required String title,
  required List<DependencyGroupVm> groups,
  String? message,
}) async {
  await showDialog<void>(
    context: context,
    builder: (context) => ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 700, maxHeight: 620),
      title: Text(title),
      content: SizedBox(
        width: double.infinity,
        height: 380,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              message ??
                  tr(
                    'These prerequisites are required. Choose a version for '
                    'each one and install the missing ones directly here.',
                  ),
              style: FluentTheme.of(context).typography.caption?.copyWith(
                color: FluentTheme.of(context).resources.textFillColorSecondary,
                height: 1.45,
              ),
            ),
            const SizedBox(height: 10),
            Expanded(
              child: DependencyEditor(
                controller: controller,
                instanceId: instanceId,
                groups: groups,
              ),
            ),
          ],
        ),
      ),
      actions: [
        Button(
          onPressed: () => Navigator.pop(context),
          child: Text(tr('Close')),
        ),
      ],
    ),
  );
}
