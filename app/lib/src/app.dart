import 'dart:async';
import 'package:flutter_localizations/flutter_localizations.dart' as l10n;
import 'package:material_3_expressive/material_3_expressive.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:material_ui/material_ui.dart';
import 'package:window_manager/legacy.dart';

import 'controller.dart';
import 'pages/accounts_page.dart';
import 'pages/browse_page.dart';
import 'pages/instances_page.dart';
import 'pages/settings_page.dart';
import 'pages/tasks_page.dart';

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
            behavior: SnackBarBehavior.floating,
            showCloseIcon: true,
            width: 520,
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
        final platformBrightness =
            WidgetsBinding.instance.platformDispatcher.platformBrightness;
        final dark = switch (settings.themeMode) {
          'dark' => true,
          'light' => false,
          _ => platformBrightness == Brightness.dark,
        };
        final data = dark
            ? M3EThemeData.dark(seedColor: seed)
            : M3EThemeData.light(seedColor: seed);
        return M3EMaterialApp(
          key: ValueKey(dark),
          title: 'Qelvo',
          debugShowCheckedModeBanner: false,
          scaffoldMessengerKey: _messengerKey,
          data: data,
          initialTheme: dark ? Brightness.dark : Brightness.light,
          autoTheming: false,
          locale: const Locale('zh', 'CN'),
          supportedLocales: const [Locale('zh', 'CN'), Locale('en', 'US')],
          localizationsDelegates: const [
            l10n.GlobalMaterialLocalizations.delegate,
            l10n.GlobalWidgetsLocalizations.delegate,
            l10n.GlobalCupertinoLocalizations.delegate,
          ],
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
    final colors = M3ETheme.of(context).colorScheme;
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
              const SizedBox(height: 8),
              if (error == null) ...[
                const CircularProgressIndicator(),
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

class QelvoShell extends StatefulWidget {
  const QelvoShell({super.key, required this.controller});

  final AppController controller;

  @override
  State<QelvoShell> createState() => _QelvoShellState();
}

class _QelvoShellState extends State<QelvoShell> {
  int _index = 0;
  bool _extended = true;

  @override
  void initState() {
    super.initState();
    widget.controller.requestNavigation = (index) {
      if (mounted && index >= 0 && index < 5) {
        setState(() => _index = index);
      }
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final runningTasks =
        widget.controller.tasks.where((task) => task.status == 'running').length;
    return Scaffold(
      body: Row(
        children: [
          LayoutBuilder(
            builder: (context, constraints) {
              final extended = constraints.maxWidth >= 1060;
              if (extended != _extended) {
                WidgetsBinding.instance.addPostFrameCallback((_) {
                  if (mounted) setState(() => _extended = extended);
                });
              }
              return NavigationRail(
                extended: extended,
                minExtendedWidth: 232,
                selectedIndex: _index,
                onDestinationSelected: (index) =>
                    setState(() => _index = index),
                backgroundColor: colors.surfaceContainerLow,
                leading: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 18),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Container(
                        width: 42,
                        height: 42,
                        decoration: BoxDecoration(
                          gradient: LinearGradient(
                            colors: [colors.primary, colors.tertiary],
                          ),
                          borderRadius: BorderRadius.circular(14),
                        ),
                        child: const Icon(
                          Symbols.rocket_launch,
                          color: Colors.white,
                          size: 22,
                        ),
                      ),
                      if (extended) ...[
                        const SizedBox(width: 12),
                        Text(
                          'Qelvo',
                          style: Theme.of(context).textTheme.titleLarge
                              ?.copyWith(
                                fontWeight: FontWeight.w800,
                                letterSpacing: -0.3,
                              ),
                        ),
                      ],
                    ],
                  ),
                ),
                destinations: [
                  const NavigationRailDestination(
                    icon: Icon(Symbols.grid_view),
                    selectedIcon: Icon(Symbols.grid_view),
                    label: Text('实例'),
                  ),
                  const NavigationRailDestination(
                    icon: Icon(Symbols.explore),
                    selectedIcon: Icon(Symbols.explore),
                    label: Text('内容'),
                  ),
                  const NavigationRailDestination(
                    icon: Icon(Symbols.person),
                    selectedIcon: Icon(Symbols.person),
                    label: Text('账户'),
                  ),
                  NavigationRailDestination(
                    icon: Badge(
                      isLabelVisible: runningTasks > 0,
                      label: Text('$runningTasks'),
                      child: const Icon(Symbols.sync),
                    ),
                    selectedIcon: const Icon(Symbols.sync),
                    label: const Text('任务'),
                  ),
                  const NavigationRailDestination(
                    icon: Icon(Symbols.settings),
                    selectedIcon: Icon(Symbols.settings),
                    label: Text('设置'),
                  ),
                ],
              );
            },
          ),
          VerticalDivider(
            width: 1,
            thickness: 1,
            color: colors.outlineVariant.withValues(alpha: 0.4),
          ),
          Expanded(
            child: IndexedStack(
              index: _index,
              children: [
                InstancesPage(controller: widget.controller),
                BrowsePage(controller: widget.controller),
                AccountsPage(controller: widget.controller),
                TasksPage(controller: widget.controller),
                SettingsPage(controller: widget.controller),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
