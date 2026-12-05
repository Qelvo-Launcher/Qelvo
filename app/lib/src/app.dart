import 'dart:async';
import 'dart:io';
import 'dart:ui' show ImageFilter;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/gestures.dart' show PointerScrollEvent;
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
import 'pages/instances_page.dart';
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
    titleBarStyle: TitleBarStyle.hidden,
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
          SnackBar(content: Text(toast.message), showCloseIcon: true),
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
          themeAnimationDuration: const Duration(milliseconds: 300),
          themeAnimationCurve: Curves.easeOutCubic,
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

enum AppPage {
  home,
  instances,
  manage,
  download,
  settings,
  accounts,
  tasks,
  install,
}

class _Route {
  const _Route(this.page, {this.instanceId, this.installVersion});

  final AppPage page;
  final String? instanceId;
  final String? installVersion;
}

class QelvoShell extends StatefulWidget {
  const QelvoShell({super.key, required this.controller});

  final AppController controller;

  @override
  State<QelvoShell> createState() => _QelvoShellState();
}

class _QelvoShellState extends State<QelvoShell> {
  final List<_Route> _stack = const [
    _Route(AppPage.home),
  ].toList();
  String? _selectedId;
  bool _maximized = false;
  int _direction = 1;

  @override
  void initState() {
    super.initState();
    widget.controller.requestNavigation = (index) {
      if (!mounted) return;
      if (index == 1) _push(const _Route(AppPage.download));
    };
    _refreshMaximized();
    // Development aid: QELVO_START=... opens a page directly.
    final initial = Platform.environment['QELVO_START'];
    if (initial != null) {
      switch (initial) {
        case 'instances':
          _stack.add(const _Route(AppPage.instances));
          break;
        case 'manage':
          _selectedId = widget.controller.instances.firstOrNull?.id;
          _stack.add(
            _Route(AppPage.manage, instanceId: _selectedId),
          );
          break;
        case 'download':
          _stack.add(const _Route(AppPage.download));
          break;
        case 'settings':
          _stack.add(const _Route(AppPage.settings));
          break;
        case 'accounts':
          _stack.add(const _Route(AppPage.accounts));
          break;
        case 'tasks':
          _stack.add(const _Route(AppPage.tasks));
          break;
        case 'install':
          _stack.add(
            const _Route(AppPage.install, installVersion: '1.21.1'),
          );
          break;
      }
    }
  }

  Future<void> _refreshMaximized() async {
    try {
      final value = await windowManager.isMaximized();
      if (mounted) setState(() => _maximized = value);
    } catch (_) {}
  }

  void _push(_Route route) => setState(() {
    _direction = 1;
    _stack.add(route);
  });

  void _back() {
    if (_stack.length <= 1) return;
    setState(() {
      _direction = -1;
      _stack.removeLast();
    });
  }

  _Route get _route => _stack.last;

  List<InstanceVm> get _instances => widget.controller.instances;

  InstanceVm? get _selected {
    final instances = _instances;
    if (instances.isEmpty) return null;
    for (final instance in instances) {
      if (instance.id == _selectedId) return instance;
    }
    return instances.first;
  }

  void _selectInstance(InstanceVm instance) {
    setState(() => _selectedId = instance.id);
  }

  void _cycleInstance(int delta) {
    final instances = _instances;
    if (instances.length < 2) return;
    var index = instances.indexWhere((item) => item.id == _selected?.id);
    if (index < 0) index = 0;
    index = (index + delta) % instances.length;
    if (index < 0) index += instances.length;
    setState(() => _selectedId = instances[index].id);
  }

  Future<void> _cycleAccount(int delta) async {
    final accounts = widget.controller.accounts;
    if (accounts.length < 2) return;
    var index = accounts.indexWhere((item) => item.active);
    if (index < 0) index = 0;
    index = (index + delta) % accounts.length;
    if (index < 0) index += accounts.length;
    await widget.controller.setActiveAccount(accounts[index].id);
  }

  Future<void> _importPack() async {
    const group = XTypeGroup(label: '整合包', extensions: ['mrpack', 'zip']);
    final file = await openFile(acceptedTypeGroups: const [group]);
    if (file == null || !mounted) return;
    try {
      final result = await widget.controller.importModpack(file.path);
      if (!mounted) return;
      setState(() => _selectedId = result.instanceId);
      _push(
        _Route(AppPage.manage, instanceId: result.instanceId),
      );
      showToast(context, '正在导入「${result.name}」');
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    }
  }

  Future<void> _launch(InstanceVm instance) async {
    if (instance.running) {
      await widget.controller.stop(instance.id);
    } else {
      await widget.controller.launch(instance.id);
    }
  }

  String _title() {
    switch (_route.page) {
      case AppPage.home:
        return 'Qelvo ${widget.controller.version}';
      case AppPage.instances:
        return '实例列表';
      case AppPage.manage:
        return '实例管理';
      case AppPage.download:
        return '下载';
      case AppPage.settings:
        return '设置';
      case AppPage.accounts:
        return '账户';
      case AppPage.tasks:
        return '任务';
      case AppPage.install:
        return '安装新游戏 - ${_route.installVersion ?? ''}';
    }
  }

  Widget _content() {
    final controller = widget.controller;
    switch (_route.page) {
      case AppPage.home:
        return _HomePage(
          controller: controller,
          selected: _selected,
          onOpenAccounts: () => _push(const _Route(AppPage.accounts)),
          onManagedInstance: () {
            final instance = _selected;
            if (instance != null) {
              _push(
                _Route(AppPage.manage, instanceId: instance.id),
              );
            } else {
              _push(const _Route(AppPage.instances));
            }
          },
          onOpenInstances: () => _push(const _Route(AppPage.instances)),
          onOpenDownload: () => _push(const _Route(AppPage.download)),
          onOpenSettings: () => _push(const _Route(AppPage.settings)),
          onOpenTasks: () => _push(const _Route(AppPage.tasks)),
          onLaunch: _launch,
          onSelect: _selectInstance,
          onCycleInstance: _cycleInstance,
          onCycleAccount: _cycleAccount,
        );
      case AppPage.instances:
        return InstancesPage(
          controller: controller,
          selectedId: _selected?.id,
          onOpen: (instance) {
            setState(() => _selectedId = instance.id);
            _push(
              _Route(AppPage.manage, instanceId: instance.id),
            );
          },
          onLaunch: _launch,
          onInstall: () => _push(const _Route(AppPage.download)),
          onImport: _importPack,
        );
      case AppPage.manage:
        final instance = controller.instances
            .where((item) => item.id == _route.instanceId)
            .firstOrNull;
        if (instance == null) {
          return const Center(child: Text('实例不存在'));
        }
        return InstanceDetailPage(
          key: ValueKey(instance.id),
          controller: controller,
          instanceId: instance.id,
          initialName: instance.name,
        );
      case AppPage.download:
        return BrowsePage(
          controller: controller,
          onInstallGame: (version) =>
              _push(_Route(AppPage.install, installVersion: version)),
        );
      case AppPage.settings:
        return SettingsPage(controller: controller);
      case AppPage.accounts:
        return AccountsPage(controller: controller);
      case AppPage.tasks:
        return TasksPage(controller: controller);
      case AppPage.install:
        return CreateInstancePage(
          controller: controller,
          initialVersion: _route.installVersion,
          onCancel: _back,
          onCreated: (instance) {
            setState(() => _selectedId = instance.id);
            _stack
              ..removeLast()
              ..add(_Route(AppPage.manage, instanceId: instance.id));
            setState(() {});
            showToast(context, '已开始安装「${instance.name}」');
          },
        );
    }
  }

  @override
  Widget build(BuildContext context) {
    final runningTasks = widget.controller.tasks
        .where((task) => task.status == 'running')
        .length;
    return Scaffold(
      body: Column(
        children: [
          _TopBar(
            title: _title(),
            canGoBack: _stack.length > 1,
            onBack: _back,
            runningTasks: runningTasks,
            onTasks: () => _push(const _Route(AppPage.tasks)),
            onHelp: () => _push(const _Route(AppPage.settings)),
            onMinimize: () => windowManager.minimize(),
            onMaximize: () async {
              if (await windowManager.isMaximized()) {
                await windowManager.unmaximize();
              } else {
                await windowManager.maximize();
              }
              await _refreshMaximized();
            },
            onClose: () => windowManager.close(),
            maximized: _maximized,
          ),
          Expanded(
            child: ListenableBuilder(
              listenable: widget.controller,
              builder: (context, _) {
                final route = _route;
                return AnimatedSwitcher(
                  duration: const Duration(milliseconds: 280),
                  switchInCurve: Curves.easeOutCubic,
                  switchOutCurve: Curves.easeInCubic,
                  transitionBuilder: (child, animation) {
                    final offset = Tween<Offset>(
                      begin: Offset(0.035 * _direction, 0),
                      end: Offset.zero,
                    ).animate(animation);
                    return FadeTransition(
                      opacity: animation,
                      child: SlideTransition(
                        position: offset,
                        child: child,
                      ),
                    );
                  },
                  layoutBuilder: (currentChild, previousChildren) => Stack(
                    fit: StackFit.expand,
                    children: [
                      ...previousChildren,
                      if (currentChild != null) currentChild,
                    ],
                  ),
                  child: KeyedSubtree(
                    key: ValueKey(
                      '${route.page}-${route.instanceId}-${route.installVersion}',
                    ),
                    child: _content(),
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}

class _TopBar extends StatelessWidget {
  const _TopBar({
    required this.title,
    required this.canGoBack,
    required this.onBack,
    required this.runningTasks,
    required this.onTasks,
    required this.onHelp,
    required this.onMinimize,
    required this.onMaximize,
    required this.onClose,
    required this.maximized,
  });

  final String title;
  final bool canGoBack;
  final VoidCallback onBack;
  final int runningTasks;
  final VoidCallback onTasks;
  final VoidCallback onHelp;
  final VoidCallback onMinimize;
  final VoidCallback onMaximize;
  final VoidCallback onClose;
  final bool maximized;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Material(
      color: colors.surface,
      child: SizedBox(
        height: 52,
        child: Row(
          children: [
            const SizedBox(width: 6),
            if (canGoBack)
              IconButton(
                tooltip: '返回',
                onPressed: onBack,
                icon: const Icon(Symbols.arrow_back),
              )
            else
              const SizedBox(width: 10),
            Expanded(
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onPanStart: (_) => windowManager.startDragging(),
                onDoubleTap: onMaximize,
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: Padding(
                    padding: const EdgeInsets.only(left: 8),
                    child: Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(context).textTheme.titleSmall?.copyWith(
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ),
              ),
            ),
            if (runningTasks > 0)
              TextButton.icon(
                onPressed: onTasks,
                icon: const SizedBox(
                  width: 16,
                  height: 16,
                  child: M3ECircularWavyProgressIndicator(strokeWidth: 2),
                ),
                label: Text('$runningTasks 个任务'),
              ),
            IconButton(
              tooltip: '帮助',
              onPressed: onHelp,
              icon: const Icon(Symbols.help, size: 20),
            ),
            IconButton(
              tooltip: '最小化',
              onPressed: onMinimize,
              icon: const Icon(Symbols.remove, size: 20),
            ),
            IconButton(
              tooltip: maximized ? '还原' : '最大化',
              onPressed: onMaximize,
              icon: Icon(
                maximized ? Symbols.filter_none : Symbols.crop_square,
                size: 18,
              ),
            ),
            IconButton(
              tooltip: '关闭',
              onPressed: onClose,
              icon: const Icon(Symbols.close, size: 20),
            ),
            const SizedBox(width: 4),
          ],
        ),
      ),
    );
  }
}

class _HomePage extends StatelessWidget {
  const _HomePage({
    required this.controller,
    required this.selected,
    required this.onOpenAccounts,
    required this.onManagedInstance,
    required this.onOpenInstances,
    required this.onOpenDownload,
    required this.onOpenSettings,
    required this.onOpenTasks,
    required this.onLaunch,
    required this.onSelect,
    required this.onCycleInstance,
    required this.onCycleAccount,
  });

  final AppController controller;
  final InstanceVm? selected;
  final VoidCallback onOpenAccounts;
  final VoidCallback onManagedInstance;
  final VoidCallback onOpenInstances;
  final VoidCallback onOpenDownload;
  final VoidCallback onOpenSettings;
  final VoidCallback onOpenTasks;
  final Future<void> Function(InstanceVm) onLaunch;
  final ValueChanged<InstanceVm> onSelect;
  final ValueChanged<int> onCycleInstance;
  final ValueChanged<int> onCycleAccount;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final account = controller.accounts
        .where((item) => item.active)
        .firstOrNull;
    final running = controller.tasks
        .where((task) => task.status == 'running')
        .length;
    return Stack(
      fit: StackFit.expand,
      children: [
        const _HomeBackground(),
        Align(
          alignment: Alignment.centerLeft,
          child: _HomeSidebar(
            account: account,
            selected: selected,
            runningTasks: running,
            onOpenAccounts: onOpenAccounts,
            onManagedInstance: onManagedInstance,
            onOpenInstances: onOpenInstances,
            onOpenDownload: onOpenDownload,
            onOpenSettings: onOpenSettings,
            onOpenTasks: onOpenTasks,
            onCycleInstance: onCycleInstance,
            onCycleAccount: onCycleAccount,
          ),
        ),
        Positioned(
          right: 30,
          bottom: 28,
          child: _LaunchPanel(
            instances: controller.instances,
            selected: selected,
            onLaunch: onLaunch,
            onSelect: onSelect,
            onOpenDownload: onOpenDownload,
            onOpenInstances: onOpenInstances,
          ),
        ),
        Positioned(
          left: 284,
          top: 24,
          child: Text(
            controller.instances.isEmpty ? '欢迎使用 Qelvo' : '准备开始游戏',
            style: Theme.of(context).textTheme.headlineMedium?.copyWith(
              color: colors.onSurface.withValues(alpha: 0.75),
              fontWeight: FontWeight.w800,
              letterSpacing: -0.6,
            ),
          ),
        ),
      ],
    );
  }
}

class _HomeBackground extends StatelessWidget {
  const _HomeBackground();

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final dark = Theme.of(context).brightness == Brightness.dark;
    return DecoratedBox(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: dark
              ? [
                  colors.surface,
                  Color.alphaBlend(
                    colors.primary.withValues(alpha: 0.18),
                    colors.surface,
                  ),
                  Color.alphaBlend(
                    colors.tertiary.withValues(alpha: 0.12),
                    colors.surface,
                  ),
                ]
              : [
                  colors.surface,
                  Color.alphaBlend(
                    colors.primary.withValues(alpha: 0.16),
                    colors.surface,
                  ),
                  Color.alphaBlend(
                    colors.tertiary.withValues(alpha: 0.18),
                    colors.surface,
                  ),
                ],
        ),
      ),
      child: Stack(
        children: [
          Positioned(
            right: -120,
            top: -140,
            child: _Blob(
              size: 460,
              color: colors.primary.withValues(alpha: dark ? 0.22 : 0.16),
            ),
          ),
          Positioned(
            right: 180,
            bottom: -180,
            child: _Blob(
              size: 520,
              color: colors.tertiary.withValues(alpha: dark ? 0.18 : 0.14),
            ),
          ),
          Positioned(
            left: 330,
            bottom: 140,
            child: _Blob(
              size: 240,
              color: colors.secondary.withValues(alpha: dark ? 0.12 : 0.08),
            ),
          ),
        ],
      ),
    );
  }
}

class _Blob extends StatelessWidget {
  const _Blob({required this.size, required this.color});

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        gradient: RadialGradient(
          colors: [color, color.withValues(alpha: 0)],
        ),
      ),
    );
  }
}

class _HomeSidebar extends StatelessWidget {
  const _HomeSidebar({
    required this.account,
    required this.selected,
    required this.runningTasks,
    required this.onOpenAccounts,
    required this.onManagedInstance,
    required this.onOpenInstances,
    required this.onOpenDownload,
    required this.onOpenSettings,
    required this.onOpenTasks,
    required this.onCycleInstance,
    required this.onCycleAccount,
  });

  final AccountVm? account;
  final InstanceVm? selected;
  final int runningTasks;
  final VoidCallback onOpenAccounts;
  final VoidCallback onManagedInstance;
  final VoidCallback onOpenInstances;
  final VoidCallback onOpenDownload;
  final VoidCallback onOpenSettings;
  final VoidCallback onOpenTasks;
  final ValueChanged<int> onCycleInstance;
  final ValueChanged<int> onCycleAccount;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return SizedBox(
      width: 264,
      child: ClipRect(
        child: BackdropFilter(
          filter: ImageFilter.blur(sigmaX: 26, sigmaY: 26),
          child: Container(
            color: colors.surface.withValues(alpha: 0.78),
            padding: const EdgeInsets.fromLTRB(16, 16, 16, 14),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                _GroupLabel('账户'),
                AnimatedSwitcher(
                  duration: const Duration(milliseconds: 220),
                  transitionBuilder: (child, animation) => FadeTransition(
                    opacity: animation,
                    child: SizeTransition(
                      sizeFactor: animation,
                      axisAlignment: -1,
                      child: child,
                    ),
                  ),
                  child: KeyedSubtree(
                    key: ValueKey(account?.id ?? 'none'),
                    child: _AccountItem(
                      account: account,
                      onTap: onOpenAccounts,
                      onScroll: onCycleAccount,
                    ),
                  ),
                ),
                const SizedBox(height: 10),
                _GroupLabel('游戏'),
                AnimatedSwitcher(
                  duration: const Duration(milliseconds: 220),
                  transitionBuilder: (child, animation) => FadeTransition(
                    opacity: animation,
                    child: SlideTransition(
                      position: Tween<Offset>(
                        begin: const Offset(0.03, 0),
                        end: Offset.zero,
                      ).animate(animation),
                      child: child,
                    ),
                  ),
                  child: KeyedSubtree(
                    key: ValueKey(selected?.id ?? 'none'),
                    child: _NavItem(
                  icon: Symbols.sports_esports,
                  title: '实例管理',
                  subtitle: selected == null
                      ? '未选择实例'
                      : selected!.version +
                            (selected!.loaderKind.isEmpty
                                ? ''
                                : ' · ${selected!.loaderKind.toUpperCase()}'),
                  leading: selected == null
                      ? null
                      : _InstanceIcon(instance: selected!, size: 34),
                  onTap: onManagedInstance,
                  onScroll: onCycleInstance,
                ),
                  ),
                ),
                _NavItem(
                  icon: Symbols.list,
                  title: '实例列表',
                  onTap: onOpenInstances,
                ),
                _NavItem(
                  icon: Symbols.download,
                  title: '下载',
                  onTap: onOpenDownload,
                ),
                const SizedBox(height: 10),
                _GroupLabel('通用'),
                _NavItem(
                  icon: Symbols.settings,
                  title: '设置',
                  onTap: onOpenSettings,
                ),
                _NavItem(
                  icon: Symbols.sync,
                  title: '任务',
                  badge: runningTasks > 0 ? '$runningTasks' : null,
                  onTap: onOpenTasks,
                ),
                const Spacer(),
                Text(
                  'Qelvo',
                  textAlign: TextAlign.center,
                  style: TextStyle(
                    fontSize: 11,
                    color: colors.onSurfaceVariant.withValues(alpha: 0.6),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _GroupLabel extends StatelessWidget {
  const _GroupLabel(this.label);

  final String label;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.only(top: 6, bottom: 2, left: 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            label,
            style: TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.w600,
              color: colors.onSurfaceVariant,
            ),
          ),
          const SizedBox(height: 4),
          Divider(
            height: 1,
            color: colors.outlineVariant.withValues(alpha: 0.4),
          ),
        ],
      ),
    );
  }
}

class _AccountItem extends StatelessWidget {
  const _AccountItem({
    required this.account,
    required this.onTap,
    required this.onScroll,
  });

  final AccountVm? account;
  final VoidCallback onTap;
  final ValueChanged<int> onScroll;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final uuid = account?.uuid.replaceAll('-', '');
    final skin = account?.skinUrl ??
        (uuid != null && uuid.length == 32
            ? 'https://crafatar.com/avatars/$uuid?size=96&overlay'
            : null);
    return Listener(
      onPointerSignal: (event) {
        if (event is PointerScrollEvent) {
          onScroll(event.scrollDelta.dy > 0 ? 1 : -1);
        }
      },
      child: InkWell(
      borderRadius: BorderRadius.circular(14),
      hoverColor: colors.surfaceContainerHighest.withValues(alpha: 0.6),
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 9),
        child: Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(11),
              child: SizedBox(
                width: 38,
                height: 38,
                child: skin == null
                    ? Container(
                        color: colors.secondaryContainer,
                        child: Icon(
                          Symbols.person,
                          size: 22,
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
                            size: 22,
                            color: colors.onSecondaryContainer,
                          ),
                        ),
                      ),
              ),
            ),
            const SizedBox(width: 11),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    account?.name ?? '添加账户',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      fontWeight: FontWeight.w600,
                      fontSize: 13.5,
                    ),
                  ),
                  Text(
                    account == null ? '离线 / 微软 / 外置登录' : account!.kindLabel,
                    style: TextStyle(
                      fontSize: 11,
                      color: colors.onSurfaceVariant,
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
      ),
    );
  }
}

class _NavItem extends StatelessWidget {
  const _NavItem({
    required this.icon,
    required this.title,
    this.subtitle,
    this.leading,
    this.badge,
    this.onScroll,
    required this.onTap,
  });

  final IconData icon;
  final String title;
  final String? subtitle;
  final Widget? leading;
  final String? badge;
  final ValueChanged<int>? onScroll;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Listener(
      onPointerSignal: onScroll == null
          ? null
          : (event) {
              if (event is PointerScrollEvent) {
                onScroll!(event.scrollDelta.dy > 0 ? 1 : -1);
              }
            },
      child: InkWell(
      borderRadius: BorderRadius.circular(14),
      hoverColor: colors.surfaceContainerHighest.withValues(alpha: 0.6),
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 9),
        child: Row(
          children: [
            SizedBox(
              width: 34,
              height: 34,
              child: Center(
                child: leading ??
                    Icon(
                      icon,
                      size: 22,
                      color: colors.onSurfaceVariant,
                    ),
              ),
            ),
            const SizedBox(width: 11),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    title,
                    style: const TextStyle(
                      fontWeight: FontWeight.w600,
                      fontSize: 13.5,
                    ),
                  ),
                  if (subtitle != null)
                    Text(
                      subtitle!,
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

class _LaunchPanel extends StatefulWidget {
  const _LaunchPanel({
    required this.instances,
    required this.selected,
    required this.onLaunch,
    required this.onSelect,
    required this.onOpenDownload,
    required this.onOpenInstances,
  });

  final List<InstanceVm> instances;
  final InstanceVm? selected;
  final Future<void> Function(InstanceVm) onLaunch;
  final ValueChanged<InstanceVm> onSelect;
  final VoidCallback onOpenDownload;
  final VoidCallback onOpenInstances;

  @override
  State<_LaunchPanel> createState() => _LaunchPanelState();
}

class _LaunchPanelState extends State<_LaunchPanel> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final instance = widget.selected;
    if (instance == null) {
      return SizedBox(
        width: 340,
        height: 68,
        child: FilledButton.icon(
          onPressed: widget.onOpenDownload,
          icon: const Icon(Symbols.download),
          label: const Text('下载游戏'),
          style: FilledButton.styleFrom(
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(20),
            ),
          ),
        ),
      );
    }
    final running = instance.running;
    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: AnimatedScale(
        scale: _hover ? 1.012 : 1,
        duration: const Duration(milliseconds: 170),
        curve: Curves.easeOutCubic,
        child: SizedBox(
      width: 360,
      height: 68,
      child: Material(
        color: colors.primary,
        borderRadius: BorderRadius.circular(20),
        clipBehavior: Clip.antiAlias,
        child: Row(
          children: [
            Expanded(
              child: InkWell(
                onTap: () => widget.onLaunch(instance),
                hoverColor: colors.onPrimary.withValues(alpha: 0.08),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 22),
                  child: AnimatedSwitcher(
                    duration: const Duration(milliseconds: 220),
                    transitionBuilder: (child, animation) => FadeTransition(
                      opacity: animation,
                      child: SlideTransition(
                        position: Tween<Offset>(
                          begin: const Offset(0, 0.2),
                          end: Offset.zero,
                        ).animate(animation),
                        child: child,
                      ),
                    ),
                    child: Column(
                      key: ValueKey('${instance.id}-$running'),
                      mainAxisAlignment: MainAxisAlignment.center,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          running ? '停止游戏' : '启动游戏',
                          style: TextStyle(
                            color: colors.onPrimary,
                            fontSize: 18,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        Text(
                          running
                              ? '${instance.name} · 运行中'
                              : 'Minecraft ${instance.version}${instance.loaderKind.isEmpty ? '' : ' · ${instance.loaderKind.toUpperCase()}'}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: colors.onPrimary.withValues(alpha: 0.75),
                            fontSize: 11.5,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
            Container(
              width: 1,
              height: 34,
              color: colors.onPrimary.withValues(alpha: 0.25),
            ),
            PopupMenuButton<String>(
              tooltip: '切换实例',
              icon: Icon(Symbols.expand_more, color: colors.onPrimary),
              onSelected: (value) {
                if (value == '__list__') {
                  widget.onOpenInstances();
                  return;
                }
                final target = widget.instances
                    .where((item) => item.id == value)
                    .firstOrNull;
                if (target != null) widget.onSelect(target);
              },
              itemBuilder: (context) => [
                for (final item in widget.instances)
                  PopupMenuItem(
                    value: item.id,
                    child: Row(
                      children: [
                        _InstanceIcon(instance: item, size: 22),
                        const SizedBox(width: 10),
                        Expanded(
                          child: Text(
                            '${item.name} · ${item.version}',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        if (item.id == instance.id)
                          const Icon(Symbols.check, size: 16),
                      ],
                    ),
                  ),
                const PopupMenuDivider(),
                const PopupMenuItem(
                  value: '__list__',
                  child: Row(
                    children: [
                      Icon(Symbols.list, size: 20),
                      SizedBox(width: 10),
                      Text('管理实例列表'),
                    ],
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
