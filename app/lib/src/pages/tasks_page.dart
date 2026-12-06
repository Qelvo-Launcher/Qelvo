import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import '../ui/widgets.dart';

class TasksPage extends StatelessWidget {
  const TasksPage({super.key, required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: Listenable.merge([controller, controller.tasksListenable]),
      builder: (context, _) {
        final tasks = controller.tasks.reversed.toList(growable: false);
        final running = tasks.where((task) => task.status == 'running').length;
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
                      tr('{count} tasks', {'count': tasks.length}),
                      style: FluentTheme.of(context).typography.caption
                          ?.copyWith(
                            color: FluentTheme.of(context)
                                .resources
                                .textFillColorSecondary,
                          ),
                    ),
                    const Spacer(),
                    if (running > 0)
                      _CancelAllButton(
                        controller: controller,
                        taskIds: tasks
                            .where((task) => task.status == 'running')
                            .map((task) => task.id)
                            .toList(growable: false),
                      ),
                    IconButton(
                      onPressed: controller.refresh,
                      icon: const Icon(Symbols.refresh, size: 16),
                    ),
                  ],
                ),
              ),
              Expanded(
                child: tasks.isEmpty
                    ? EmptyState(
                        icon: Symbols.task_alt,
                        title: tr('No tasks'),
                        message: tr(
                          'Tasks appear here while installing games or downloading content.',
                        ),
                      )
                    : ListView.separated(
                        itemCount: tasks.length,
                        separatorBuilder: (_, __) => const SizedBox(height: 8),
                        itemBuilder: (context, index) {
                          final task = tasks[index];
                          return _TaskCard(
                            task: task,
                            onCancel: () => controller.cancelTask(task.id),
                            onOpen: () =>
                                _showTaskDetails(context, controller, task.id),
                          );
                        },
                      ),
              ),
            ],
          ),
        );
      },
    );
  }
}

class _CancelAllButton extends StatefulWidget {
  const _CancelAllButton({required this.controller, required this.taskIds});

  final AppController controller;
  final List<String> taskIds;

  @override
  State<_CancelAllButton> createState() => _CancelAllButtonState();
}

class _CancelAllButtonState extends State<_CancelAllButton> {
  bool _cancelling = false;

  Future<void> _cancelAll() async {
    if (_cancelling) return;
    setState(() => _cancelling = true);
    try {
      await Future.wait(widget.taskIds.map(widget.controller.cancelTask));
    } finally {
      if (mounted) setState(() => _cancelling = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Button(
      onPressed: _cancelling ? null : _cancelAll,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (_cancelling)
            const SizedBox(
              width: 12,
              height: 12,
              child: ProgressRing(strokeWidth: 2),
            )
          else
            const Icon(Symbols.stop_circle, size: 15),
          const SizedBox(width: 6),
          Text(_cancelling ? tr('Cancelling…') : tr('Cancel all')),
        ],
      ),
    );
  }
}

Future<void> _showTaskDetails(
  BuildContext context,
  AppController controller,
  String taskId,
) {
  return showDialog<void>(
    context: context,
    builder: (context) => AnimatedBuilder(
      animation: Listenable.merge([controller, controller.tasksListenable]),
      builder: (context, _) {
        final task = controller.tasks
            .where((candidate) => candidate.id == taskId)
            .firstOrNull;
        if (task == null) {
          return ContentDialog(
            constraints: dialogConstraints(context, maxWidth: 420),
            title: Text(tr('Task')),
            content: Text(tr('This task is no longer available.')),
            actions: [
              Button(
                onPressed: () => Navigator.of(context).pop(),
                child: Text(tr('Close')),
              ),
            ],
          );
        }
        return _TaskDetailDialog(
          task: task,
          onCancel: () => controller.cancelTask(task.id),
        );
      },
    ),
  );
}

class _TaskDetailDialog extends StatelessWidget {
  const _TaskDetailDialog({required this.task, required this.onCancel});

  final TaskVm task;
  final VoidCallback onCancel;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final running = task.status == 'running';
    final progress = task.progress;
    return ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 820, maxHeight: 700),
      title: Row(
        children: [
          Icon(
            running ? Symbols.downloading : Symbols.task_alt,
            size: 20,
            color: running
                ? theme.accentColor.normal
                : theme.resources.textFillColorSecondary,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              trTaskTitle(task.title),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: double.infinity,
        height: 500,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Text(
                  running
                      ? (task.message.isEmpty ? tr('Working…') : task.message)
                      : _taskStatus(task),
                  style: theme.typography.bodyStrong,
                ),
                const Spacer(),
                if (running && task.speed > 0) ...[
                  const Icon(Symbols.speed, size: 16),
                  const SizedBox(width: 5),
                  Text(
                    formatSpeed(task.speed),
                    style: theme.typography.bodyStrong?.copyWith(
                      color: theme.accentColor.normal,
                    ),
                  ),
                ],
              ],
            ),
            const SizedBox(height: 10),
            SizedBox(
              width: double.infinity,
              child: ProgressBar(
                value: progress == null ? null : progress * 100,
                strokeWidth: 4,
              ),
            ),
            const SizedBox(height: 8),
            Row(
              children: [
                Text(
                  task.total > 0
                      ? '${formatBytes(task.current)} / ${formatBytes(task.total)}'
                      : formatBytes(task.current),
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
                if (task.total > 0) ...[
                  const SizedBox(width: 8),
                  Text(
                    '${(progress! * 100).toStringAsFixed(1)}%',
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorSecondary,
                    ),
                  ),
                ],
                const Spacer(),
                Text(
                  tr('{done} / {total} files', {
                    'done': task.filesDone,
                    'total': task.files.length,
                  }),
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 16),
            Text(tr('Files'), style: theme.typography.bodyStrong),
            const SizedBox(height: 6),
            Expanded(
              child: task.files.isEmpty
                  ? Center(
                      child: Text(
                        running
                            ? tr('Preparing the file list…')
                            : tr('No file details were recorded.'),
                        style: theme.typography.caption?.copyWith(
                          color: theme.resources.textFillColorSecondary,
                        ),
                      ),
                    )
                  : ListView.separated(
                      itemCount: task.files.length,
                      separatorBuilder: (_, __) => const SizedBox(height: 7),
                      itemBuilder: (context, index) =>
                          _TaskFileRow(file: task.files[index]),
                    ),
            ),
            if (!running && task.error != null) ...[
              const SizedBox(height: 10),
              ErrorBanner(message: task.error!),
            ],
          ],
        ),
      ),
      actions: [
        Button(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(tr('Close')),
        ),
        if (running)
          FilledButton(
            onPressed: onCancel,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Icon(Symbols.stop_circle, size: 15),
                const SizedBox(width: 6),
                Text(tr('Cancel task')),
              ],
            ),
          ),
      ],
    );
  }

  String _taskStatus(TaskVm task) {
    return switch (task.status) {
      'done' => tr('Completed'),
      'failed' => tr('Failed'),
      'cancelled' => tr('Cancelled'),
      _ => task.message.isEmpty ? tr('Working…') : task.message,
    };
  }
}

class _TaskFileRow extends StatelessWidget {
  const _TaskFileRow({required this.file});

  final TaskFileVm file;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final progress = file.progress;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Icon(
              file.done ? Symbols.check_circle : Symbols.download,
              size: 14,
              color: file.done ? Colors.green.normal : theme.accentColor.normal,
            ),
            const SizedBox(width: 7),
            Expanded(
              child: Text(
                file.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: theme.typography.caption,
              ),
            ),
            const SizedBox(width: 10),
            Text(
              file.total > 0
                  ? '${formatBytes(file.current)} / ${formatBytes(file.total)}'
                  : file.done
                  ? formatBytes(file.total)
                  : '—',
              style: theme.typography.caption?.copyWith(
                fontSize: 10.5,
                color: theme.resources.textFillColorSecondary,
              ),
            ),
          ],
        ),
        const SizedBox(height: 4),
        SizedBox(
          width: double.infinity,
          child: ProgressBar(
            value: file.done
                ? 100
                : progress == null
                ? null
                : progress * 100,
            strokeWidth: 2,
          ),
        ),
      ],
    );
  }
}

class _TaskCard extends StatelessWidget {
  const _TaskCard({
    required this.task,
    required this.onCancel,
    required this.onOpen,
  });

  final TaskVm task;
  final VoidCallback onCancel;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final running = task.status == 'running';
    final failed = task.status == 'failed';
    final cancelled = task.status == 'cancelled';
    final tint = failed
        ? Colors.red.normal
        : cancelled
        ? theme.resources.textFillColorTertiary
        : running
        ? theme.accentColor.normal
        : Colors.green.normal;
    final icon = switch (task.kind) {
      'install' => Symbols.download_for_offline,
      'modpack' => Symbols.inventory_2,
      'launch' => Symbols.rocket_launch,
      'java' => Symbols.coffee,
      'export' => Symbols.ios_share,
      _ => Symbols.sync,
    };
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onOpen,
        child: Card(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Icon(icon, size: 18, color: tint),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          trTaskTitle(task.title),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.typography.body?.copyWith(
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        const SizedBox(height: 2),
                        Text(
                          failed
                              ? (task.error ?? tr('Task failed'))
                              : cancelled
                              ? tr('Cancelled')
                              : running
                              ? (task.message.isEmpty
                                    ? tr('Working…')
                                    : task.message)
                              : tr('Completed'),
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: theme.typography.caption?.copyWith(
                            color: failed
                                ? Colors.red.normal
                                : theme.resources.textFillColorSecondary,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (running)
                    IconButton(
                      onPressed: onCancel,
                      icon: Icon(Symbols.stop_circle, size: 16, color: tint),
                    )
                  else
                    Icon(
                      cancelled
                          ? Symbols.cancel
                          : failed
                          ? Symbols.error
                          : Symbols.check_circle,
                      size: 17,
                      color: tint,
                    ),
                ],
              ),
              if (running) ...[
                const SizedBox(height: 10),
                SizedBox(
                  width: double.infinity,
                  child: ProgressBar(
                    value: task.progress == null ? null : task.progress! * 100,
                    strokeWidth: 3,
                  ),
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    Text(
                      task.total > 0
                          ? '${formatBytes(task.current)} / ${formatBytes(task.total)}'
                          : formatBytes(task.current),
                      style: theme.typography.caption?.copyWith(
                        fontSize: 10.5,
                        color: theme.resources.textFillColorSecondary,
                      ),
                    ),
                    if (task.speed > 0) ...[
                      const SizedBox(width: 9),
                      const Icon(Symbols.speed, size: 12),
                      const SizedBox(width: 2),
                      Text(
                        formatSpeed(task.speed),
                        style: theme.typography.caption?.copyWith(
                          fontSize: 10.5,
                          fontWeight: FontWeight.w600,
                          color: theme.accentColor.normal,
                        ),
                      ),
                    ],
                    const Spacer(),
                    Text(
                      formatRelativeTime(task.startedAt),
                      style: theme.typography.caption?.copyWith(
                        fontSize: 10.5,
                        color: theme.resources.textFillColorTertiary,
                      ),
                    ),
                  ],
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
