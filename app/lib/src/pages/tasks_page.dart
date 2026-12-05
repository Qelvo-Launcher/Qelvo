import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../model.dart';
import '../ui/widgets.dart';

class TasksPage extends StatelessWidget {
  const TasksPage({super.key, required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: controller,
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
                    '${tasks.length} tasks',
                    style: FluentTheme.of(context).typography.caption?.copyWith(
                      color: FluentTheme.of(
                        context,
                      ).resources.textFillColorSecondary,
                    ),
                  ),
                  const Spacer(),
                  if (running > 0)
                    Button(
                      onPressed: () {
                        for (final task in tasks.where(
                          (task) => task.status == 'running',
                        )) {
                          controller.cancelTask(task.id);
                        }
                      },
                      child: const Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(Symbols.stop_circle, size: 15),
                          SizedBox(width: 6),
                          Text('CancelAll'),
                        ],
                      ),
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
                    ? const EmptyState(
                        icon: Symbols.task_alt,
                        title: 'No tasks',
                        message: 'Tasks appear here while installing games or downloading content.',
                      )
                    : ListView.separated(
                        itemCount: tasks.length,
                        separatorBuilder: (_, __) => const SizedBox(height: 8),
                        itemBuilder: (context, index) {
                          final task = tasks[index];
                          return _TaskCard(
                            task: task,
                            onCancel: () => controller.cancelTask(task.id),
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

class _TaskCard extends StatelessWidget {
  const _TaskCard({required this.task, required this.onCancel});

  final TaskVm task;
  final VoidCallback onCancel;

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
    return Card(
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
                      task.title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: theme.typography.body?.copyWith(
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      failed
                          ? (task.error ?? 'Task failed')
                          : cancelled
                          ? 'Cancelled'
                          : running
                          ? (task.message.isEmpty ? 'Working…' : task.message)
                          : 'Completed',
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
    );
  }
}
