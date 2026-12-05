import 'package:m3e_core/m3e_core.dart';
import 'package:material_ui/material_ui.dart';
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
        return CustomScrollView(
          slivers: [
            SliverPadding(
              padding: kPagePadding,
              sliver: SliverToBoxAdapter(
                child: Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 980),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        PageHeader(
                          title: '任务',
                          subtitle: '下载、安装、校验与启动任务的实时进度',
                          trailing: [
                            if (tasks.any((task) => task.status == 'running'))
                              TextButton.icon(
                                onPressed: () {
                                  for (final task in tasks.where(
                                    (task) => task.status == 'running',
                                  )) {
                                    controller.cancelTask(task.id);
                                  }
                                },
                                icon: const Icon(Symbols.stop_circle, size: 18),
                                label: const Text('取消全部'),
                              ),
                            const SizedBox(width: 8),
                            IconButton.filledTonal(
                              tooltip: '刷新',
                              onPressed: controller.refresh,
                              icon: const Icon(Symbols.refresh),
                            ),
                          ],
                        ),
                        if (tasks.isEmpty)
                          const SizedBox(
                            height: 380,
                            child: EmptyState(
                              icon: Symbols.task_alt,
                              title: '没有任务',
                              message: '安装游戏或下载内容时，任务会显示在这里。',
                            ),
                          )
                        else
                          ...tasks.map(
                            (task) => _TaskCard(
                              task: task,
                              onCancel: () => controller.cancelTask(task.id),
                            ),
                          ),
                        const SizedBox(height: 32),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ],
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
    final colors = Theme.of(context).colorScheme;
    final failed = task.status == 'failed';
    final done = task.status == 'done';
    final cancelled = task.status == 'cancelled';
    final running = task.status == 'running';
    final tint = failed
        ? colors.error
        : cancelled
        ? colors.outline
        : done
        ? colors.tertiary
        : colors.primary;
    final icon = switch (task.kind) {
      'install' => Symbols.download_for_offline,
      'modpack' => Symbols.inventory_2,
      'launch' => Symbols.rocket_launch,
      'java' => Symbols.coffee,
      _ => Symbols.sync,
    };
    return Container(
      margin: const EdgeInsets.only(bottom: 12),
      padding: const EdgeInsets.all(18),
      decoration: BoxDecoration(
        color: colors.surfaceContainerLow,
        borderRadius: BorderRadius.circular(20),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 42,
                height: 42,
                decoration: BoxDecoration(
                  color: tint.withValues(alpha: 0.12),
                  borderRadius: BorderRadius.circular(12),
                ),
                child: Icon(icon, color: tint, size: 22),
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      task.title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(context).textTheme.titleMedium?.copyWith(
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const SizedBox(height: 3),
                    Text(
                      failed
                          ? (task.error ?? '任务失败')
                          : cancelled
                          ? '已取消'
                          : done
                          ? '已完成'
                          : (task.message.isEmpty ? '正在进行…' : task.message),
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        color: failed ? colors.error : colors.onSurfaceVariant,
                        fontSize: 12,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 12),
              if (running)
                SizedBox(
                  width: 24,
                  height: 24,
                  child: M3ECircularWavyProgressIndicator(
                    value: task.progress,
                    strokeWidth: 2.6,
                  ),
                ),
              if (running)
                IconButton(
                  tooltip: '取消任务',
                  visualDensity: VisualDensity.compact,
                  onPressed: onCancel,
                  icon: Icon(Symbols.stop_circle, color: colors.error),
                )
              else
                Icon(
                  cancelled
                      ? Symbols.cancel
                      : done
                      ? Symbols.check_circle
                      : Symbols.error,
                  color: tint,
                ),
            ],
          ),
          if (running && task.total > 0) ...[
            const SizedBox(height: 14),
            M3ELinearWavyProgressIndicator(
              value: task.progress,
              height: 8,
            ),
            const SizedBox(height: 8),
            Row(
              children: [
                Text(
                  task.total > 0
                      ? '${formatBytes(task.current)} / ${formatBytes(task.total)}'
                      : formatBytes(task.current),
                  style: TextStyle(
                    color: colors.onSurfaceVariant,
                    fontSize: 11,
                  ),
                ),
                const Spacer(),
                Text(
                  formatRelativeTime(task.startedAt),
                  style: TextStyle(
                    color: colors.onSurfaceVariant,
                    fontSize: 11,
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
