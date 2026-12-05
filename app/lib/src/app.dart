import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:m3e_core/m3e_core.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:material_ui/material_ui.dart';
import 'package:window_manager/legacy.dart';

import 'controller.dart';
import 'model.dart';
import 'pages/accounts_page.dart';
import 'pages/browse_page.dart';
import 'pages/create_instance_page.dart';
import 'pages/instance_detail_page.dart';
import 'pages/settings_page.dart';
import 'pages/tasks_page.dart';
import 'ui/widgets.dart';

Future<void> runQelvo() async {
  WidgetsFlutterBinding.ensureInitialized();
  await windowManager.ensureInitialized();
  const windowOptions = WindowOptions(
    size: Size(1360, 880),
    minimumSize: Size(980, 640),
    center: true,
    title: 'Qelvo',
    titleBarStyle: TitleBarStyle.normal,
    backgroundColor: Colors.transparent,
  );
  await windowManager.waitUntilReadyToShow(windowOptions, () async {
    await windowManager.show();
    await windowManager.focus();
  });
  runApp(const QelvoApp());
}

ThemeData _buildTheme(Color seed, Brightness brightness) {
  final scheme = ColorScheme.fromSeed(
    seedColor: seed,
    brightness: brightness,
  );
  final base = ThemeData(
    useMaterial3: true,
    colorScheme: scheme,
    brightness: brightness,
    visualDensity: VisualDensity.standard,
  );
  return base.copyWith(
    scaffoldBackgroundColor: scheme.surface,
    splashFactory: InkSparkle.splashFactory,
    dividerTheme: DividerThemeData(
      color: scheme.outlineVariant.withValues(alpha: 0.45),
      thickness: 1,
      space: 1,
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        minimumSize: const Size(0, 46),
        padding: const EdgeInsets.symmetric(horizontal: 20),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        minimumSize: const Size(0, 46),
        padding: const EdgeInsets.symmetric(horizontal: 18),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
        side: BorderSide(color: scheme.outlineVariant),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: scheme.surfaceContainerHighest.withValues(alpha: 0.55),
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(14),
        borderSide: BorderSide.none,
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(14),
        borderSide: BorderSide.none,
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(14),
        borderSide: BorderSide(color: scheme.primary, width: 1.6),
      ),
      contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
    ),
    cardTheme: CardThemeData(
      elevation: 0,
      color: scheme.surfaceContainerLow,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(20)),
      margin: EdgeInsets.zero,
    ),
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14)),
    ),
  );
}

class QelvoApp extends StatefulWidget {
  const QelvoApp({super.key});

  @override
  State<QelvoApp> createState() => _QelvoAppState();
}

class _QelvoAppState extends State<QelvoApp> {
  final _controller = AppController();
  final _messengerKey = GlobalKey<ScaffoldMessengerState>();
  StreamSubscription<ToastMessage>? _toastSub;
  Timer? _poll;

  @override
  void initState() {
    super.initState();
    _toastSub = _controller.toasts.listen((toast) {
      final messenger = _messengerKey.currentState;
      if (messenger == null) return;
      messenger
        ..clearSnackBars()
        ..showSnackBar(
          SnackBar(
            content: Text(toast.message),
            showCloseIcon: true,
          ),
        );
    });
    _controller.init();
    _poll = Timer.periodic(const Duration(seconds: 15), (_) {
      _controller.refresh();
    });
  }

  @override
  void dispose() {
    _toastSub?.cancel();
    _poll?.cancel();
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: _controller,
      builder: (context, _) {
        final settings = _controller.settings;
        final seed = Color(settings.seedColor ?? 0xFF6750A4);
        final themeMode = switch (settings.themeMode) {
          'dark' => ThemeMode.dark,
          'light' => ThemeMode.light,
          _ => ThemeMode.system,
        };
        return MaterialApp(
          title: 'Qelvo',
          debugShowCheckedModeBanner: false,
          scaffoldMessengerKey: _messengerKey,
          theme: _buildTheme(seed, Brightness.light),
          darkTheme: _buildTheme(seed, Brightness.dark),
          themeMode: themeMode,
          locale: const Locale('zh', 'CN'),
          supportedLocales: const [Locale('zh', 'CN'), Locale('en', 'US')],
          localizationsDelegates: GlobalMaterialLocalizations.delegates,
          home: _controller.initialized
              ? QelvoShell(controller: _controller)
              : _BootScreen(
                  error: _controller.error,
                  onRetry: () {
                    _controller.error = null;
                    _controller.init();
                  },
                ),
        );
      },
    );
  }
}

class _BootScreen extends StatelessWidget {
  const _BootScreen({required this.error, required this.onRetry});

  final String? error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Scaffold(
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 460),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 96,
                height: 96,
                decoration: BoxDecoration(
                  gradient: LinearGradient(
                    colors: [colors.primary, colors.tertiary],
                    begin: Alignment.topLeft,
                    end: Alignment.bottomRight,
                  ),
                  borderRadius: BorderRadius.circular(30),
                ),
                child: const Icon(
                  Symbols.rocket_launch,
                  color: Colors.white,
                  size: 48,
                ),
              ),
              const SizedBox(height: 24),
              Text(
                'Qelvo',
                style: Theme.of(context).textTheme.headlineMedium?.copyWith(
                  fontWeight: FontWeight.w800,
                  letterSpacing: 1,
                ),
              ),
              const SizedBox(height: 12),
              if (error == null) ...[
                const M3ECircularWavyProgressIndicator(),
                const SizedBox(height: 18),
                Text(
                  '正在初始化核心…',
                  style: TextStyle(color: colors.onSurfaceVariant),
                ),
              ] else ...[
                Text(
                  error!,
                  textAlign: TextAlign.center,
                  style: TextStyle(color: colors.error),
                ),
                const SizedBox(height: 18),
                FilledButton.icon(
                  onPressed: onRetry,
                  icon: const Icon(Symbols.refresh),
                  label: const Text('重试'),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

enum ShellSection { games, create, browse, tasks, settings, accounts }

class QelvoShell extends StatefulWidget {
  const QelvoShell({super.key, required this.controller});

  final AppController controller;

  @override
  State<QelvoShell> createState() => _QelvoShellState();
}

class _QelvoShellState extends State<QelvoShell> {
  ShellSection _section = ShellSection.games;
  String? _selectedId;

  @override
  void initState() {
    super.initState();
    // Development aid: QELVO_START=settings|create|browse|tasks|accounts
    // opens a section directly for screenshots and manual checks.
    final initial = Platform.environment['QELVO_START'];
    _section = switch (initial) {
      'settings' => ShellSection.settings,
      'create' => ShellSection.create,
      'browse' => ShellSection.browse,
      'tasks' => ShellSection.tasks,
      'accounts' => ShellSection.accounts,
      _ => ShellSection.games,
    };
    widget.controller.requestNavigation = (index) {
      // 1 = content browser in the old navigation order.
      if (mounted && index == 1) {
        setState(() => _section = ShellSection.browse);
      }
    };
  }

  List<InstanceVm> get _instances => widget.controller.instances;

  InstanceVm? get _selected {
    final instances = _instances;
    if (instances.isEmpty) return null;
    for (final instance in instances) {
      if (instance.id == _selectedId) return instance;
    }
    return instances.first;
  }

  void _addInstance() {
    setState(() => _section = ShellSection.create);
  }

  Future<void> _importPack() async {
    const group = XTypeGroup(
      label: '整合包',
      extensions: ['mrpack', 'zip'],
    );
    final file = await openFile(acceptedTypeGroups: const [group]);
    if (file == null || !mounted) return;
    try {
      final result = await widget.controller.importModpack(file.path);
      if (!mounted) return;
      setState(() {
        _selectedId = result.instanceId;
        _section = ShellSection.games;
      });
      showToast(context, '正在导入「${result.name}」');
    } catch (exception) {
      if (mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  void _selectInstance(InstanceVm instance) {
    setState(() {
      _selectedId = instance.id;
      _section = ShellSection.games;
    });
  }

  Widget _content() {
    switch (_section) {
      case ShellSection.games:
        final instance = _selected;
        if (instance == null) {
          return _EmptyGames(
            onAdd: _addInstance,
            onImport: _importPack,
            onBrowse: () => setState(() => _section = ShellSection.browse),
          );
        }
        return InstanceDetailPage(
          key: ValueKey(instance.id),
          controller: widget.controller,
          instanceId: instance.id,
          initialName: instance.name,
          embedded: true,
        );
      case ShellSection.create:
        return CreateInstancePage(
          controller: widget.controller,
          onCancel: () => setState(() => _section = ShellSection.games),
          onCreated: (instance) {
            setState(() {
              _selectedId = instance.id;
              _section = ShellSection.games;
            });
            showToast(context, '已开始安装「${instance.name}」');
          },
        );
      case ShellSection.browse:
        return BrowsePage(controller: widget.controller);
      case ShellSection.tasks:
        return TasksPage(controller: widget.controller);
      case ShellSection.settings:
        return SettingsPage(controller: widget.controller);
      case ShellSection.accounts:
        return AccountsPage(controller: widget.controller);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Scaffold(
      body: ListenableBuilder(
        listenable: widget.controller,
        builder: (context, _) => Row(
          children: [
            _Sidebar(
              controller: widget.controller,
              section: _section,
              selectedId: _selected?.id,
              onSection: (section) => setState(() => _section = section),
              onSelect: _selectInstance,
              onAdd: _addInstance,
              onImport: _importPack,
            ),
            VerticalDivider(
              width: 1,
              thickness: 1,
              color: colors.outlineVariant.withValues(alpha: 0.35),
            ),
            Expanded(child: _content()),
          ],
        ),
      ),
    );
  }
}

class _Sidebar extends StatelessWidget {
  const _Sidebar({
    required this.controller,
    required this.section,
    required this.selectedId,
    required this.onSection,
    required this.onSelect,
    required this.onAdd,
    required this.onImport,
  });

  final AppController controller;
  final ShellSection section;
  final String? selectedId;
  final ValueChanged<ShellSection> onSection;
  final ValueChanged<InstanceVm> onSelect;
  final VoidCallback onAdd;
  final VoidCallback onImport;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final instances = controller.instances;
    final running = controller.tasks
        .where((task) => task.status == 'running')
        .length;
    final account = controller.accounts
        .where((account) => account.active)
        .firstOrNull;
    return Material(
      color: colors.surfaceContainerLow,
      child: SizedBox(
        width: 252,
        child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 18, 12, 10),
            child: Row(
              children: [
                Container(
                  width: 38,
                  height: 38,
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      colors: [colors.primary, colors.tertiary],
                    ),
                    borderRadius: BorderRadius.circular(13),
                  ),
                  child: const Icon(
                    Symbols.rocket_launch,
                    color: Colors.white,
                    size: 21,
                  ),
                ),
                const SizedBox(width: 11),
                Text(
                  'Qelvo',
                  style: Theme.of(context).textTheme.titleLarge?.copyWith(
                    fontWeight: FontWeight.w800,
                    letterSpacing: -0.2,
                  ),
                ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 8, 8, 6),
            child: Row(
              children: [
                Text(
                  '游戏',
                  style: Theme.of(context).textTheme.labelLarge?.copyWith(
                    color: colors.onSurfaceVariant,
                    fontWeight: FontWeight.w700,
                  ),
                ),
                const Spacer(),
                IconButton(
                  tooltip: '导入整合包',
                  visualDensity: VisualDensity.compact,
                  onPressed: onImport,
                  icon: const Icon(Symbols.unarchive, size: 20),
                ),
                IconButton(
                  tooltip: '添加游戏',
                  visualDensity: VisualDensity.compact,
                  onPressed: onAdd,
                  icon: const Icon(Symbols.add, size: 21),
                ),
              ],
            ),
          ),
          Expanded(
            child: instances.isEmpty
                ? Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 20),
                    child: Text(
                      '还没有游戏，点击右上角 + 添加。',
                      style: TextStyle(
                        color: colors.onSurfaceVariant,
                        height: 1.5,
                      ),
                    ),
                  )
                : M3ESegmentedList.builder(
                    itemCount: instances.length,
                    margin: const EdgeInsets.symmetric(horizontal: 10),
                    padding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 9,
                    ),
                    outerRadius: 16,
                    innerRadius: 6,
                    gap: 2,
                    color: Colors.transparent,
                    selectedColor: colors.secondaryContainer,
                    isSelected: (index) => instances[index].id == selectedId,
                    onTap: (index) => onSelect(instances[index]),
                    itemBuilder: (context, index) {
                      final instance = instances[index];
                      return _SidebarInstance(instance: instance);
                    },
                  ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 6, 10, 8),
            child: Column(
              children: [
                _SidebarNavTile(
                  icon: Symbols.download,
                  label: '下载',
                  selected: section == ShellSection.browse,
                  onTap: () => onSection(ShellSection.browse),
                ),
                _SidebarNavTile(
                  icon: Symbols.sync,
                  label: '任务',
                  selected: section == ShellSection.tasks,
                  badge: running > 0 ? '$running' : null,
                  onTap: () => onSection(ShellSection.tasks),
                ),
              ],
            ),
          ),
          const Divider(),
          InkWell(
            onTap: () => onSection(ShellSection.accounts),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
              child: Row(
                children: [
                  _AccountAvatar(account: account, size: 36),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          account?.name ?? '添加账户',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontWeight: FontWeight.w600),
                        ),
                        Text(
                          account == null
                              ? '离线 / 微软 / 外置登录'
                              : account.kindLabel,
                          style: TextStyle(
                            fontSize: 11,
                            color: colors.onSurfaceVariant,
                          ),
                        ),
                      ],
                    ),
                  ),
                  Icon(
                    Symbols.chevron_right,
                    size: 20,
                    color: colors.onSurfaceVariant,
                  ),
                ],
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 0, 10, 10),
            child: _SidebarNavTile(
              icon: Symbols.settings,
              label: '设置',
              selected: section == ShellSection.settings,
              onTap: () => onSection(ShellSection.settings),
            ),
          ),
          ],
        ),
      ),
    );
  }
}

class _SidebarInstance extends StatelessWidget {
  const _SidebarInstance({required this.instance});

  final InstanceVm instance;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Row(
      children: [
        _InstanceIcon(instance: instance, size: 34),
        const SizedBox(width: 10),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                instance.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                  fontWeight: FontWeight.w600,
                  fontSize: 13.5,
                ),
              ),
              const SizedBox(height: 1),
              Text(
                [
                  instance.version,
                  if (instance.loaderKind.isNotEmpty)
                    instance.loaderKind.toUpperCase(),
                ].join(' · '),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11,
                  color: colors.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
        if (instance.running)
          Padding(
            padding: const EdgeInsets.only(left: 4),
            child: Icon(Symbols.play_circle, size: 16, color: colors.tertiary),
          ),
      ],
    );
  }
}

class _SidebarNavTile extends StatelessWidget {
  const _SidebarNavTile({
    required this.icon,
    required this.label,
    required this.selected,
    required this.onTap,
    this.badge,
  });

  final IconData icon;
  final String label;
  final bool selected;
  final VoidCallback onTap;
  final String? badge;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Material(
      type: MaterialType.transparency,
      child: InkWell(
        borderRadius: BorderRadius.circular(14),
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOutCubic,
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 11),
          decoration: BoxDecoration(
            color: selected ? colors.secondaryContainer : Colors.transparent,
            borderRadius: BorderRadius.circular(14),
          ),
          child: Row(
            children: [
              Icon(
                icon,
                size: 21,
                color: selected
                    ? colors.onSecondaryContainer
                    : colors.onSurfaceVariant,
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Text(
                  label,
                  style: TextStyle(
                    fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                    color: selected
                        ? colors.onSecondaryContainer
                        : colors.onSurface,
                  ),
                ),
              ),
              if (badge != null)
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 7,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: colors.primary,
                    borderRadius: BorderRadius.circular(999),
                  ),
                  child: Text(
                    badge!,
                    style: TextStyle(
                      color: colors.onPrimary,
                      fontSize: 10,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _InstanceIcon extends StatelessWidget {
  const _InstanceIcon({required this.instance, this.size = 40});

  final InstanceVm instance;
  final double size;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final icon = instance.icon;
    return ClipRRect(
      borderRadius: BorderRadius.circular(size * 0.3),
      child: SizedBox(
        width: size,
        height: size,
        child: icon == null
            ? Container(
                color: colors.primaryContainer,
                child: Icon(
                  Symbols.terrain,
                  size: size * 0.55,
                  color: colors.onPrimaryContainer,
                ),
              )
            : Image.file(
                File(icon),
                fit: BoxFit.cover,
                errorBuilder: (_, __, ___) => Container(
                  color: colors.primaryContainer,
                  child: Icon(
                    Symbols.terrain,
                    size: size * 0.55,
                    color: colors.onPrimaryContainer,
                  ),
                ),
              ),
      ),
    );
  }
}

class _AccountAvatar extends StatelessWidget {
  const _AccountAvatar({required this.account, this.size = 32});

  final AccountVm? account;
  final double size;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final uuid = account?.uuid.replaceAll('-', '');
    final skin = account?.skinUrl ??
        (uuid != null && uuid.length == 32
            ? 'https://crafatar.com/avatars/$uuid?size=96&overlay'
            : null);
    return ClipRRect(
      borderRadius: BorderRadius.circular(size * 0.32),
      child: SizedBox(
        width: size,
        height: size,
        child: skin == null
            ? Container(
                color: colors.secondaryContainer,
                child: Icon(
                  Symbols.person,
                  size: size * 0.6,
                  color: colors.onSecondaryContainer,
                ),
              )
            : Image.network(
                skin,
                fit: BoxFit.cover,
                errorBuilder: (_, __, ___) => Container(
                  color: colors.secondaryContainer,
                  child: Icon(
                    Symbols.person,
                    size: size * 0.6,
                    color: colors.onSecondaryContainer,
                  ),
                ),
              ),
      ),
    );
  }
}

class _EmptyGames extends StatelessWidget {
  const _EmptyGames({
    required this.onAdd,
    required this.onImport,
    required this.onBrowse,
  });

  final VoidCallback onAdd;
  final VoidCallback onImport;
  final VoidCallback onBrowse;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 520),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 92,
              height: 92,
              decoration: BoxDecoration(
                color: colors.primaryContainer,
                borderRadius: BorderRadius.circular(30),
              ),
              child: Icon(
                Symbols.sports_esports,
                size: 46,
                color: colors.onPrimaryContainer,
              ),
            ),
            const SizedBox(height: 22),
            Text(
              '开始游戏',
              style: Theme.of(context).textTheme.headlineSmall?.copyWith(
                fontWeight: FontWeight.w800,
              ),
            ),
            const SizedBox(height: 8),
            Text(
              '选择要安装的 Minecraft 版本，Qelvo 会自动准备游戏文件、Java 与模组加载器。',
              textAlign: TextAlign.center,
              style: TextStyle(color: colors.onSurfaceVariant, height: 1.55),
            ),
            const SizedBox(height: 24),
            M3EButton.icon(
              onPressed: onAdd,
              size: M3EButtonSize.md,
              icon: const Icon(Symbols.add),
              label: const Text('安装游戏'),
            ),
            const SizedBox(height: 10),
            Wrap(
              spacing: 8,
              children: [
                TextButton.icon(
                  onPressed: onImport,
                  icon: const Icon(Symbols.unarchive, size: 18),
                  label: const Text('导入整合包'),
                ),
                TextButton.icon(
                  onPressed: onBrowse,
                  icon: const Icon(Symbols.download, size: 18),
                  label: const Text('从下载页浏览'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
