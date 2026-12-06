import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:window_manager/legacy.dart';

import 'controller.dart';
import 'l10n.dart';
import 'model.dart';
import 'pages/accounts_page.dart';
import 'pages/about_page.dart';
import 'pages/browse_page.dart';
import 'pages/create_instance_page.dart';
import 'pages/instance_detail_page.dart';
import 'pages/instances_page.dart';
import 'pages/multiplayer_page.dart';
import 'pages/settings_page.dart';
import 'pages/tasks_page.dart';
import 'ui/brand_icons.dart';
import 'ui/widgets.dart';

Future<void> runQelvo() async {
  WidgetsFlutterBinding.ensureInitialized();
  await windowManager.ensureInitialized();
  const windowOptions = WindowOptions(
    size: Size(1320, 840),
    minimumSize: Size(960, 600),
    center: true,
    title: 'Qelvo',
    titleBarStyle: TitleBarStyle.hidden,
  );
  await windowManager.waitUntilReadyToShow(windowOptions, () async {
    await windowManager.setSize(const Size(1320, 840));
    await windowManager.center();
    await windowManager.show();
    await windowManager.focus();
  });
  runApp(const QelvoApp());
}

AccentColor _accentFor(int? seed) {
  if (seed == null) return Colors.purple;
  return switch (seed) {
    0xFF2E6A3A => Colors.green,
    0xFFB3261E => Colors.red,
    0xFF8B5000 => Colors.orange,
    0xFF006A6A => Colors.teal,
    0xFF4A5C92 => Colors.blue,
    0xFF7A4E7E => Colors.magenta,
    _ => Colors.purple,
  };
}

FluentThemeData _buildTheme(AccentColor accent, Brightness brightness) {
  final light = brightness == Brightness.light;
  return FluentThemeData(
    brightness: brightness,
    accentColor: accent,
    visualDensity: VisualDensity.compact,
    scaffoldBackgroundColor: light
        ? const Color(0xFFF3F3F3)
        : const Color(0xFF202020),
    cardColor: light ? const Color(0xFFFBFBFB) : const Color(0xFF2B2B2B),
    micaBackgroundColor: light
        ? const Color(0xFFF3F3F3)
        : const Color(0xFF202020),
    acrylicBackgroundColor: light
        ? const Color(0xFFF9F9F9)
        : const Color(0xFF2C2C2C),
    acrylicTintOpacity: 0.5,
    acrylicLuminosityOpacity: 0.85,
  );
}

class QelvoApp extends StatefulWidget {
  const QelvoApp({super.key});

  @override
  State<QelvoApp> createState() => _QelvoAppState();
}

class _QelvoAppState extends State<QelvoApp> {
  final _controller = AppController();
  Timer? _poll;

  @override
  void initState() {
    super.initState();
    _controller.init();
    _poll = Timer.periodic(const Duration(seconds: 15), (_) {
      _controller.refresh();
    });
  }

  @override
  void dispose() {
    _poll?.cancel();
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    // Only rebuild the app shell when appearance or boot state changes. Task
    // progress and log lines use their own signals so they never force a full
    // FluentApp rebuild.
    return ListenableBuilder(
      listenable: _controller.appearanceListenable,
      builder: (context, _) {
        final settings = _controller.settings;
        final accent = _accentFor(settings.seedColor);
        final themeMode = switch (settings.themeMode) {
          'dark' => ThemeMode.dark,
          'light' => ThemeMode.light,
          _ => ThemeMode.system,
        };
        final locale = QelvoLocalizations.localeFor(settings.language);
        QelvoLocalizations.current = QelvoLocalizations(locale);
        return FluentApp(
          title: 'Qelvo',
          debugShowCheckedModeBanner: false,
          theme: _buildTheme(accent, Brightness.light),
          darkTheme: _buildTheme(accent, Brightness.dark),
          themeMode: themeMode,
          locale: locale,
          supportedLocales: QelvoLocalizations.supportedLocales,
          localizationsDelegates: const [
            ...FluentLocalizations.localizationsDelegates,
            qelvoLocalizationsDelegate,
          ],
          home: _controller.initialized
              ? QelvoShell(controller: _controller)
              : _BootScreen(
                  error: _controller.error,
                  onRetry: () => _controller.retryInit(),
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
    final theme = FluentTheme.of(context);
    return ColoredBox(
      color: theme.scaffoldBackgroundColor,
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const BrandIcon('qelvo', size: 76, radius: 14),
            const SizedBox(height: 18),
            Text(
              'Qelvo',
              style: theme.typography.title?.copyWith(
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(height: 14),
            if (error == null) ...[
              const SizedBox(
                width: 20,
                height: 20,
                child: ProgressRing(strokeWidth: 2.5),
              ),
              const SizedBox(height: 12),
              Text(
                tr('Initializing…'),
                style: theme.typography.caption?.copyWith(
                  color: theme.resources.textFillColorSecondary,
                ),
              ),
            ] else ...[
              SizedBox(
                width: 420,
                child: Text(
                  error!,
                  textAlign: TextAlign.center,
                  style: theme.typography.caption?.copyWith(
                    color: Colors.red.normal,
                  ),
                ),
              ),
              const SizedBox(height: 16),
              FilledButton(onPressed: onRetry, child: Text(tr('Retry'))),
            ],
          ],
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
  multiplayer,
  settings,
  accounts,
  tasks,
  install,
  about,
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
  final List<_Route> _stack = [_Route(AppPage.home)];
  String? _selectedId;
  StreamSubscription<ToastMessage>? _toastSub;
  bool _maximized = false;
  bool _importingPack = false;
  int _transitionDirection = 1;

  @override
  void initState() {
    super.initState();
    _toastSub = widget.controller.toasts.listen((toast) {
      if (mounted) showToast(context, toast.message, error: toast.error);
    });
    _refreshMaximized();
    widget.controller.requestNavigation = (index) {
      if (index == 1 && mounted) _push(const _Route(AppPage.download));
    };
    final initial = Platform.environment['QELVO_START'];
    if (initial != null && initial.isNotEmpty) {
      switch (initial) {
        case 'instances':
          _stack.add(const _Route(AppPage.instances));
          break;
        case 'manage':
          _selectedId = widget.controller.instances.firstOrNull?.id;
          _stack.add(_Route(AppPage.manage, instanceId: _selectedId));
          break;
        case 'download':
          _stack.add(const _Route(AppPage.download));
          break;
        case 'multiplayer':
          _stack.add(const _Route(AppPage.multiplayer));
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
          _stack.add(const _Route(AppPage.install, installVersion: '1.21.1'));
          break;
      }
    }
  }

  @override
  void dispose() {
    _toastSub?.cancel();
    super.dispose();
  }

  Future<void> _refreshMaximized() async {
    try {
      final value = await windowManager.isMaximized();
      if (mounted) setState(() => _maximized = value);
    } catch (_) {}
  }

  void _push(_Route route) {
    setState(() {
      _transitionDirection = 1;
      _stack.add(route);
    });
  }

  void _back() {
    if (_stack.length <= 1) return;
    setState(() {
      _transitionDirection = -1;
      _stack.removeLast();
    });
  }

  _Route get _route => _stack.last;

  String get _routeKey =>
      '${_route.page.name}:'
      '${_route.instanceId ?? ''}:${_route.installVersion ?? ''}';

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

  Future<void> _importPack() async {
    final group = XTypeGroup(
      label: tr('Modpack'),
      extensions: const ['mrpack', 'zip'],
    );
    final file = await openFile(acceptedTypeGroups: [group]);
    if (file == null || !mounted) return;
    setState(() => _importingPack = true);
    try {
      final result = await widget.controller.importModpack(file.path);
      if (!mounted) return;
      setState(() {
        _selectedId = result.instanceId;
        _importingPack = false;
      });
      _push(_Route(AppPage.manage, instanceId: result.instanceId));
      showToast(context, tr('Importing {name}', {'name': result.name}));
    } catch (exception) {
      if (mounted) {
        setState(() => _importingPack = false);
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  Future<void> _launch(InstanceVm instance, {bool keepWindow = false}) async {
    final live =
        widget.controller.instances
            .where((item) => item.id == instance.id)
            .firstOrNull ??
        instance;
    if (live.running) {
      await widget.controller.stop(live.id);
    } else {
      await widget.controller.launch(live.id, keepWindow: keepWindow);
    }
  }

  Future<void> _openFolder(InstanceVm instance) async {
    await widget.controller.openInstanceDir(instance.id);
  }

  String _title(BuildContext context) {
    final l = QelvoLocalizations.of(context);
    return switch (_route.page) {
      AppPage.home => l.home,
      AppPage.instances => l.versions,
      AppPage.manage => l.instanceSettings,
      AppPage.download => l.downloads,
      AppPage.multiplayer => l.multiplayer,
      AppPage.settings => l.settings,
      AppPage.accounts => l.accounts,
      AppPage.tasks => l.tasks,
      AppPage.install => l.installGame,
      AppPage.about => l.about,
    };
  }

  Widget _content() {
    final controller = widget.controller;
    switch (_route.page) {
      case AppPage.home:
        return _HomePage(
          controller: controller,
          selected: _selected,
          onManage: (instance) {
            setState(() => _selectedId = instance.id);
            _push(_Route(AppPage.manage, instanceId: instance.id));
          },
          onOpenInstances: () => _push(const _Route(AppPage.instances)),
          onOpenDownload: () => _push(const _Route(AppPage.download)),
          onOpenAccounts: () => _push(const _Route(AppPage.accounts)),
          onLaunch: _launch,
          onSelect: _selectInstance,
          onOpenFolder: _openFolder,
        );
      case AppPage.instances:
        return InstancesPage(
          controller: controller,
          selectedId: _selected?.id,
          onOpen: (instance) {
            setState(() => _selectedId = instance.id);
            _push(_Route(AppPage.manage, instanceId: instance.id));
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
          return Center(child: Text(tr('Instance not found')));
        }
        return InstanceDetailPage(
          key: ValueKey(instance.id),
          controller: controller,
          instanceId: instance.id,
          initialName: instance.name,
          onOpenTasks: () => _push(const _Route(AppPage.tasks)),
        );
      case AppPage.download:
        return BrowsePage(
          controller: controller,
          onInstallGame: (version) =>
              _push(_Route(AppPage.install, installVersion: version)),
        );
      case AppPage.multiplayer:
        return MultiplayerPage(
          controller: controller,
          onOpenAccounts: () => _push(const _Route(AppPage.accounts)),
        );
      case AppPage.settings:
        return SettingsPage(controller: controller);
      case AppPage.accounts:
        return AccountsPage(controller: controller);
      case AppPage.tasks:
        return TasksPage(controller: controller);
      case AppPage.about:
        return AboutPage(controller: controller);
      case AppPage.install:
        return CreateInstancePage(
          controller: controller,
          initialVersion: _route.installVersion,
          onCancel: _back,
          onCreated: (instance) {
            setState(() {
              _selectedId = instance.id;
              _transitionDirection = 1;
              _stack
                ..removeLast()
                ..add(_Route(AppPage.manage, instanceId: instance.id));
            });
            showToast(
              context,
              tr('Installing {name}', {'name': instance.name}),
            );
          },
        );
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final reduceMotion =
        MediaQuery.maybeOf(context)?.disableAnimations ?? false;
    return DragToResizeArea(
      resizeEdgeSize: 6,
      child: Container(
        decoration: BoxDecoration(
          color: theme.scaffoldBackgroundColor,
          border: Border.all(
            color: theme.resources.controlStrokeColorDefault,
            width: 1,
          ),
        ),
        child: Column(
          children: [
            _WindowTitleBar(
              controller: widget.controller,
              title: _title(context),
              canGoBack: _stack.length > 1,
              onBack: _back,
              onTasks: () => _push(const _Route(AppPage.tasks)),
              maximized: _maximized,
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
            ),
            Expanded(
              child: Row(
                children: [
                  _Sidebar(
                    controller: widget.controller,
                    page: _route.page,
                    selectedId: _selected?.id,
                    onLaunch: (instance) {
                      unawaited(
                        _launch(
                          instance,
                          keepWindow: _route.page == AppPage.multiplayer,
                        ),
                      );
                    },
                    onNavigate: (page) {
                      switch (page) {
                        case AppPage.instances:
                          _push(const _Route(AppPage.instances));
                          break;
                        case AppPage.download:
                          _push(const _Route(AppPage.download));
                          break;
                        case AppPage.multiplayer:
                          _push(const _Route(AppPage.multiplayer));
                          break;
                        case AppPage.tasks:
                          _push(const _Route(AppPage.tasks));
                          break;
                        case AppPage.accounts:
                          _push(const _Route(AppPage.accounts));
                          break;
                        case AppPage.settings:
                          _push(const _Route(AppPage.settings));
                          break;
                        case AppPage.about:
                          _push(const _Route(AppPage.about));
                          break;
                        default:
                          break;
                      }
                    },
                    onHome: () => setState(() {
                      _transitionDirection = -1;
                      _stack
                        ..clear()
                        ..add(_Route(AppPage.home));
                    }),
                  ),
                  Container(
                    width: 1,
                    color: theme.resources.dividerStrokeColorDefault,
                  ),
                  Expanded(
                    child: Stack(
                      children: [
                        Positioned.fill(
                          child: ListenableBuilder(
                            listenable: widget.controller,
                            builder: (context, _) => QTransitionSwitcher(
                              direction: _transitionDirection,
                              child: KeyedSubtree(
                                key: ValueKey(_routeKey),
                                child: _content(),
                              ),
                            ),
                          ),
                        ),
                        Positioned(
                          left: 24,
                          bottom: 24,
                          child: AnimatedSwitcher(
                            duration: reduceMotion
                                ? Duration.zero
                                : const Duration(milliseconds: 180),
                            switchInCurve: Curves.easeOutCubic,
                            switchOutCurve: Curves.easeInCubic,
                            transitionBuilder: (child, animation) =>
                                FadeTransition(
                                  opacity: animation,
                                  child: SlideTransition(
                                    position: Tween<Offset>(
                                      begin: const Offset(0, 0.12),
                                      end: Offset.zero,
                                    ).animate(animation),
                                    child: child,
                                  ),
                                ),
                            child: _importingPack
                                ? _BusyPill(
                                    key: const ValueKey('importing'),
                                    label: tr('Reading modpack…'),
                                  )
                                : const SizedBox.shrink(key: ValueKey('idle')),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _Sidebar extends StatelessWidget {
  const _Sidebar({
    required this.controller,
    required this.page,
    required this.selectedId,
    required this.onLaunch,
    required this.onNavigate,
    required this.onHome,
  });

  final AppController controller;
  final AppPage page;
  final String? selectedId;
  final ValueChanged<InstanceVm> onLaunch;
  final ValueChanged<AppPage> onNavigate;
  final VoidCallback onHome;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) => _build(context),
    );
  }

  Widget _build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final l = QelvoLocalizations.of(context);
    final account = controller.accounts
        .where((item) => item.active)
        .firstOrNull;
    final selected = selectedId == null
        ? null
        : controller.instances
              .where((item) => item.id == selectedId)
              .firstOrNull;
    final homeActive = page == AppPage.home || page == AppPage.manage;
    return Container(
      width: 200,
      color: theme.micaBackgroundColor,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(height: 6),
          Expanded(
            child: SingleChildScrollView(
              padding: const EdgeInsets.symmetric(horizontal: 6),
              child: Column(
                children: [
                  _NavTile(
                    icon: Symbols.home,
                    label: l.home,
                    selected: homeActive,
                    onTap: onHome,
                  ),
                  _NavTile(
                    icon: Symbols.view_list,
                    label: l.versions,
                    selected: page == AppPage.instances,
                    onTap: () => onNavigate(AppPage.instances),
                  ),
                  _NavTile(
                    icon: Symbols.download,
                    label: l.downloads,
                    selected: page == AppPage.download,
                    onTap: () => onNavigate(AppPage.download),
                  ),
                  _NavTile(
                    icon: Symbols.groups,
                    label: l.multiplayer,
                    selected: page == AppPage.multiplayer,
                    onTap: () => onNavigate(AppPage.multiplayer),
                  ),
                  _TasksNavTile(
                    controller: controller,
                    label: l.tasks,
                    selected: page == AppPage.tasks,
                    onTap: () => onNavigate(AppPage.tasks),
                  ),
                  _NavTile(
                    icon: Symbols.settings,
                    label: l.settings,
                    selected: page == AppPage.settings,
                    onTap: () => onNavigate(AppPage.settings),
                  ),
                  _NavTile(
                    icon: Symbols.info,
                    label: l.about,
                    selected: page == AppPage.about,
                    onTap: () => onNavigate(AppPage.about),
                  ),
                ],
              ),
            ),
          ),
          Container(
            height: 1,
            color: theme.resources.dividerStrokeColorDefault,
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(8, 8, 8, 4),
            child: selected == null
                ? SizedBox(
                    height: 42,
                    child: FilledButton(
                      onPressed: null,
                      child: Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          const Icon(Symbols.play_arrow, size: 16),
                          const SizedBox(width: 7),
                          Text(tr('Launch game')),
                        ],
                      ),
                    ),
                  )
                : InstanceLaunchButton(
                    controller: controller,
                    instance: selected,
                    expanded: true,
                    onLaunch: () => onLaunch(selected),
                    onNeedsAccount: () => onNavigate(AppPage.accounts),
                  ),
          ),
          ListTile(
            leading: _AccountAvatar(account: account, size: 28),
            title: Text(
              account?.name ?? tr('Add account'),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(fontSize: 12.5),
            ),
            subtitle: Text(
              account?.kindLabel ?? tr('Offline / Microsoft / External'),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(fontSize: 10.5),
            ),
            onPressed: () => onNavigate(AppPage.accounts),
          ),
          Padding(
            padding: const EdgeInsets.only(bottom: 10, top: 2),
            child: Text(
              'Qelvo ${controller.version}',
              textAlign: TextAlign.center,
              style: theme.typography.caption?.copyWith(
                fontSize: 10,
                color: theme.resources.textFillColorTertiary,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _NavTile extends StatelessWidget {
  const _NavTile({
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
    final theme = FluentTheme.of(context);
    final fg = selected
        ? theme.accentColor.normal
        : theme.resources.textFillColorPrimary;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 1),
      child: HoverButton(
        onPressed: onTap,
        builder: (context, states) {
          return AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            curve: Curves.easeOutCubic,
            height: 34,
            decoration: BoxDecoration(
              color: selected
                  ? theme.accentColor.lightest.withValues(
                      alpha: theme.brightness == Brightness.light ? 0.55 : 0.18,
                    )
                  : (states.isHovered
                        ? theme.resources.subtleFillColorSecondary
                        : Colors.transparent),
              borderRadius: BorderRadius.circular(4),
              border: Border(
                left: BorderSide(
                  color: selected
                      ? theme.accentColor.normal
                      : Colors.transparent,
                  width: 3,
                ),
              ),
            ),
            child: Row(
              children: [
                const SizedBox(width: 10),
                Icon(icon, size: 17, color: fg),
                const SizedBox(width: 10),
                Expanded(
                  child: AnimatedDefaultTextStyle(
                    duration: const Duration(milliseconds: 150),
                    curve: Curves.easeOutCubic,
                    style: TextStyle(
                      fontSize: 12.5,
                      color: fg,
                      fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                    ),
                    child: Text(label),
                  ),
                ),
                if (badge != null)
                  Container(
                    margin: const EdgeInsets.only(right: 8),
                    padding: const EdgeInsets.symmetric(
                      horizontal: 5,
                      vertical: 1,
                    ),
                    decoration: BoxDecoration(
                      color: theme.accentColor.normal,
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Text(
                      badge!,
                      style: const TextStyle(
                        color: Colors.white,
                        fontSize: 9.5,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
              ],
            ),
          );
        },
      ),
    );
  }
}

class _TasksNavTile extends StatelessWidget {
  const _TasksNavTile({
    required this.controller,
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final AppController controller;
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    // Only this leaf rebuilds as tasks tick, keeping the rest of the sidebar
    // (and the window shell) completely static.
    return ListenableBuilder(
      listenable: controller.tasksListenable,
      builder: (context, _) {
        final running = controller.runningTaskCount;
        return _NavTile(
          icon: Symbols.sync,
          label: label,
          selected: selected,
          badge: running > 0 ? '$running' : null,
          onTap: onTap,
        );
      },
    );
  }
}

class _WindowTitleBar extends StatelessWidget {
  const _WindowTitleBar({
    required this.controller,
    required this.title,
    required this.canGoBack,
    required this.onBack,
    required this.onTasks,
    required this.maximized,
    required this.onMinimize,
    required this.onMaximize,
    required this.onClose,
  });

  final AppController controller;
  final String title;
  final bool canGoBack;
  final VoidCallback onBack;
  final VoidCallback onTasks;
  final bool maximized;
  final VoidCallback onMinimize;
  final VoidCallback onMaximize;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    return _build(context);
  }

  Widget _build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Container(
      height: 34,
      decoration: BoxDecoration(
        color: theme.micaBackgroundColor,
        border: Border(
          bottom: BorderSide(color: theme.resources.dividerStrokeColorDefault),
        ),
      ),
      child: Row(
        children: [
          AnimatedSize(
            duration: const Duration(milliseconds: 180),
            curve: Curves.easeOutCubic,
            alignment: Alignment.centerLeft,
            child: canGoBack
                ? SizedBox(
                    width: 34,
                    height: 34,
                    child: HoverButton(
                      onPressed: onBack,
                      builder: (context, states) => Icon(
                        Symbols.arrow_back,
                        size: 15,
                        color: theme.resources.textFillColorPrimary,
                      ),
                    ),
                  )
                : const SizedBox(width: 0, height: 34),
          ),
          const SizedBox(width: 6),
          const BrandIcon('qelvo', size: 16, radius: 3),
          const SizedBox(width: 7),
          QFadeSwitcher(
            duration: const Duration(milliseconds: 160),
            offset: Offset.zero,
            child: Text(
              title,
              key: ValueKey(title),
              style: TextStyle(
                fontSize: 11.5,
                fontWeight: FontWeight.w400,
                color: theme.resources.textFillColorSecondary,
              ),
            ),
          ),
          Expanded(
            child: GestureDetector(
              behavior: HitTestBehavior.translucent,
              onPanStart: (_) => windowManager.startDragging(),
              onDoubleTap: onMaximize,
              child: const SizedBox.expand(),
            ),
          ),
          _TaskIndicator(controller: controller, onTasks: onTasks),
          _WindowButton(
            icon: Symbols.remove,
            tooltip: tr('Minimize'),
            onPressed: onMinimize,
          ),
          _WindowButton(
            icon: maximized ? Symbols.filter_none : Symbols.crop_square,
            tooltip: tr(maximized ? 'Restore' : 'Maximize'),
            onPressed: onMaximize,
          ),
          _WindowButton(
            icon: Symbols.close,
            tooltip: tr('Close'),
            onPressed: onClose,
            destructive: true,
          ),
        ],
      ),
    );
  }
}

class _TaskIndicator extends StatelessWidget {
  const _TaskIndicator({required this.controller, required this.onTasks});

  final AppController controller;
  final VoidCallback onTasks;

  @override
  Widget build(BuildContext context) {
    // Isolated leaf listener: task progress repaints only this small badge.
    return ListenableBuilder(
      listenable: controller.tasksListenable,
      builder: (context, _) {
        final running = controller.runningTaskCount;
        final progress = controller.runningTaskProgress;
        return AnimatedSize(
          duration: const Duration(milliseconds: 150),
          curve: Curves.easeOutCubic,
          child: running == 0
              ? const SizedBox.shrink()
              : Padding(
                  padding: const EdgeInsets.only(right: 4),
                  child: Tooltip(
                    message: controller.tasks
                        .where((task) => task.running)
                        .map((task) => trTaskTitle(task.title))
                        .join('\n'),
                    child: Button(
                      onPressed: onTasks,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          SizedBox(
                            width: 12,
                            height: 12,
                            child: ProgressRing(
                              value: progress == null ? null : progress * 100,
                              strokeWidth: 2,
                            ),
                          ),
                          const SizedBox(width: 6),
                          Text(
                            progress == null
                                ? tr(
                                    running == 1
                                        ? '{count} task'
                                        : '{count} tasks',
                                    {'count': running},
                                  )
                                : '$running · '
                                      '${(progress * 100).round()}%',
                            style: const TextStyle(fontSize: 11),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
        );
      },
    );
  }
}

class _WindowButton extends StatelessWidget {
  const _WindowButton({
    required this.icon,
    required this.tooltip,
    required this.onPressed,
    this.destructive = false,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback onPressed;
  final bool destructive;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Tooltip(
      message: tooltip,
      child: SizedBox(
        width: 40,
        height: 34,
        child: HoverButton(
          onPressed: onPressed,
          builder: (context, states) {
            final background = destructive && states.isHovered
                ? const Color(0xFFC42B1C)
                : (states.isHovered
                      ? theme.resources.subtleFillColorSecondary
                      : Colors.transparent);
            final foreground = destructive && states.isHovered
                ? Colors.white
                : theme.resources.textFillColorPrimary;
            return Container(
              color: background,
              alignment: Alignment.center,
              child: Icon(icon, size: 13, color: foreground),
            );
          },
        ),
      ),
    );
  }
}

class _BusyPill extends StatelessWidget {
  const _BusyPill({super.key, required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(
        color: theme.acrylicBackgroundColor,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: theme.resources.controlStrokeColorDefault),
        boxShadow: const [
          BoxShadow(
            color: Color(0x33000000),
            blurRadius: 14,
            offset: Offset(0, 4),
          ),
        ],
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          const SizedBox(
            width: 14,
            height: 14,
            child: ProgressRing(strokeWidth: 2),
          ),
          const SizedBox(width: 9),
          Text(label, style: const TextStyle(fontSize: 12)),
        ],
      ),
    );
  }
}

class _HomePage extends StatelessWidget {
  const _HomePage({
    required this.controller,
    required this.selected,
    required this.onManage,
    required this.onOpenInstances,
    required this.onOpenDownload,
    required this.onOpenAccounts,
    required this.onLaunch,
    required this.onSelect,
    required this.onOpenFolder,
  });

  final AppController controller;
  final InstanceVm? selected;
  final ValueChanged<InstanceVm> onManage;
  final VoidCallback onOpenInstances;
  final VoidCallback onOpenDownload;
  final VoidCallback onOpenAccounts;
  final Future<void> Function(InstanceVm) onLaunch;
  final ValueChanged<InstanceVm> onSelect;
  final ValueChanged<InstanceVm> onOpenFolder;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Stack(
      fit: StackFit.expand,
      children: [
        const _FlowingBackground(),
        Positioned(
          left: 26,
          top: 20,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                tr('Minecraft: Java Edition'),
                style: theme.typography.title?.copyWith(
                  color: theme.resources.textFillColorPrimary.withValues(
                    alpha: 0.78,
                  ),
                  fontWeight: FontWeight.w600,
                  fontSize: 24,
                ),
              ),
              const SizedBox(height: 2),
              Text(
                controller.instances.isEmpty
                    ? tr('Install a version to begin')
                    : tr('Ready when you are'),
                style: theme.typography.caption?.copyWith(
                  color: theme.resources.textFillColorSecondary,
                  fontSize: 12,
                ),
              ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 16, 20, 18),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                flex: 3,
                child: _CurrentInstancePanel(
                  controller: controller,
                  instance: selected,
                  onLaunch: onLaunch,
                  onManage: onManage,
                  onInstall: onOpenDownload,
                  onOpenAccounts: onOpenAccounts,
                  onOpenFolder: onOpenFolder,
                ),
              ),
              const SizedBox(width: 16),
              SizedBox(
                width: 280,
                child: _InstanceQuickList(
                  instances: controller.instances,
                  selected: selected,
                  onSelect: onSelect,
                  onOpenAll: onOpenInstances,
                  onInstall: onOpenDownload,
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _CurrentInstancePanel extends StatelessWidget {
  const _CurrentInstancePanel({
    required this.controller,
    required this.instance,
    required this.onLaunch,
    required this.onManage,
    required this.onInstall,
    required this.onOpenAccounts,
    required this.onOpenFolder,
  });

  final AppController controller;
  final InstanceVm? instance;
  final Future<void> Function(InstanceVm) onLaunch;
  final ValueChanged<InstanceVm> onManage;
  final VoidCallback onInstall;
  final VoidCallback onOpenAccounts;
  final ValueChanged<InstanceVm> onOpenFolder;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final item = instance;
    return Align(
      alignment: Alignment.bottomLeft,
      child: Container(
        constraints: const BoxConstraints(maxWidth: 500),
        padding: const EdgeInsets.all(24),
        decoration: BoxDecoration(
          color: theme.acrylicBackgroundColor.withValues(alpha: 0.84),
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: theme.resources.controlStrokeColorDefault),
        ),
        child: AnimatedSize(
          duration: const Duration(milliseconds: 200),
          curve: Curves.easeOutCubic,
          alignment: Alignment.topLeft,
          child: QFadeSwitcher(
            child: KeyedSubtree(
              key: ValueKey(item?.id ?? 'empty'),
              child: item == null
                  ? Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          tr('No games yet'),
                          style: theme.typography.title?.copyWith(
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          tr(
                            'Install a Minecraft version or import a modpack to start.',
                          ),
                          style: theme.typography.caption?.copyWith(
                            color: theme.resources.textFillColorSecondary,
                          ),
                        ),
                        const SizedBox(height: 18),
                        FilledButton(
                          onPressed: onInstall,
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              const Icon(Symbols.download, size: 16),
                              const SizedBox(width: 8),
                              Text(tr('Install game')),
                            ],
                          ),
                        ),
                      ],
                    )
                  : Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            _InstanceIcon(instance: item, size: 62),
                            const SizedBox(width: 16),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    item.name,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: theme.typography.title?.copyWith(
                                      fontWeight: FontWeight.w600,
                                      fontSize: 20,
                                    ),
                                  ),
                                  const SizedBox(height: 4),
                                  Wrap(
                                    spacing: 8,
                                    runSpacing: 4,
                                    crossAxisAlignment:
                                        WrapCrossAlignment.center,
                                    children: [
                                      Text(
                                        tr('Minecraft {version}', {
                                          'version': item.version,
                                        }),
                                        style: theme.typography.caption
                                            ?.copyWith(
                                              color: theme
                                                  .resources
                                                  .textFillColorSecondary,
                                            ),
                                      ),
                                      if (item.loaderKind.isNotEmpty)
                                        LoaderBadge(
                                          kind: item.loaderKind,
                                          buildNumber: item.loaderBuild,
                                        ),
                                      if (item.running)
                                        _Tag(
                                          tr('Running'),
                                          color: Colors.green.normal,
                                        ),
                                    ],
                                  ),
                                ],
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 20),
                        InstanceLaunchButton(
                          controller: controller,
                          instance: item,
                          expanded: true,
                          onLaunch: () => onLaunch(item),
                          onNeedsAccount: onOpenAccounts,
                        ),
                        const SizedBox(height: 10),
                        Row(
                          children: [
                            Button(
                              onPressed: () => onManage(item),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  const Icon(Symbols.tune, size: 16),
                                  const SizedBox(width: 6),
                                  Text(tr('Instance settings')),
                                ],
                              ),
                            ),
                            const SizedBox(width: 8),
                            Button(
                              onPressed: () => onOpenFolder(item),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  const Icon(Symbols.folder_open, size: 16),
                                  const SizedBox(width: 6),
                                  Text(tr('Game directory')),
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
      ),
    );
  }
}

class _InstanceQuickList extends StatelessWidget {
  const _InstanceQuickList({
    required this.instances,
    required this.selected,
    required this.onSelect,
    required this.onOpenAll,
    required this.onInstall,
  });

  final List<InstanceVm> instances;
  final InstanceVm? selected;
  final ValueChanged<InstanceVm> onSelect;
  final VoidCallback onOpenAll;
  final VoidCallback onInstall;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Container(
      decoration: BoxDecoration(
        color: theme.acrylicBackgroundColor.withValues(alpha: 0.84),
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: theme.resources.controlStrokeColorDefault),
      ),
      padding: const EdgeInsets.fromLTRB(8, 8, 8, 6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 6, bottom: 4),
            child: Row(
              children: [
                Text(
                  tr('My versions'),
                  style: theme.typography.caption?.copyWith(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w600,
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
                const Spacer(),
                IconButton(
                  onPressed: onInstall,
                  icon: const Icon(Symbols.add, size: 15),
                ),
              ],
            ),
          ),
          Expanded(
            child: instances.isEmpty
                ? Center(
                    child: Text(
                      tr('No versions'),
                      style: theme.typography.caption?.copyWith(
                        color: theme.resources.textFillColorTertiary,
                      ),
                    ),
                  )
                : ListView.builder(
                    padding: EdgeInsets.zero,
                    itemCount: instances.length,
                    itemBuilder: (context, index) {
                      final item = instances[index];
                      final active = item.id == selected?.id;
                      return Padding(
                        padding: const EdgeInsets.only(bottom: 1),
                        child: ListTile(
                          leading: _InstanceIcon(instance: item, size: 26),
                          title: Text(
                            item.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12,
                              fontWeight: active
                                  ? FontWeight.w600
                                  : FontWeight.w400,
                            ),
                          ),
                          subtitle: Text(
                            '${item.version}${item.loaderKind.isEmpty ? '' : ' · ${item.loaderKind.toUpperCase()}'}',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(fontSize: 10),
                          ),
                          tileColor: active
                              ? WidgetStateColor.resolveWith(
                                  (_) => theme.accentColor.lightest.withValues(
                                    alpha: theme.brightness == Brightness.light
                                        ? 0.55
                                        : 0.18,
                                  ),
                                )
                              : null,
                          contentPadding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 2,
                          ),
                          onPressed: () => onSelect(item),
                        ),
                      );
                    },
                  ),
          ),
          if (instances.isNotEmpty)
            Button(
              onPressed: onOpenAll,
              child: Text(tr('Manage all versions')),
            ),
        ],
      ),
    );
  }
}

class _Tag extends StatelessWidget {
  const _Tag(this.label, {this.color});

  final String label;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final tint = color ?? theme.resources.textFillColorSecondary;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(3),
      ),
      child: Text(
        label,
        style: TextStyle(
          fontSize: 9.5,
          fontWeight: FontWeight.w500,
          color: tint,
        ),
      ),
    );
  }
}

class _FlowingBackground extends StatelessWidget {
  const _FlowingBackground();

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final dark = theme.brightness == Brightness.dark;
    final base = theme.scaffoldBackgroundColor;
    final accent = theme.accentColor;
    const rose = Color(0xFF8A5A6A);
    const teal = Color(0xFF4F6D7A);
    return DecoratedBox(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            base,
            Color.alphaBlend(
              accent.normal.withValues(alpha: dark ? 0.26 : 0.30),
              base,
            ),
            Color.alphaBlend(rose.withValues(alpha: dark ? 0.16 : 0.22), base),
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
              color: accent.normal.withValues(alpha: dark ? 0.26 : 0.30),
            ),
          ),
          Positioned(
            right: 180,
            bottom: -180,
            child: _Blob(
              size: 520,
              color: rose.withValues(alpha: dark ? 0.20 : 0.24),
            ),
          ),
          Positioned(
            left: 330,
            bottom: 140,
            child: _Blob(
              size: 240,
              color: teal.withValues(alpha: dark ? 0.16 : 0.16),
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
        gradient: RadialGradient(colors: [color, color.withValues(alpha: 0)]),
      ),
    );
  }
}

class _AccountAvatar extends StatelessWidget {
  const _AccountAvatar({required this.account, this.size = 30});

  final AccountVm? account;
  final double size;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final skin = playerHeadUrl(account);
    final cacheSize = (size * MediaQuery.devicePixelRatioOf(context)).round();
    return ClipRRect(
      borderRadius: BorderRadius.circular(4),
      child: SizedBox(
        width: size,
        height: size,
        child: skin == null
            ? ColoredBox(
                color: theme.resources.subtleFillColorSecondary,
                child: Icon(
                  Symbols.person,
                  size: size * 0.6,
                  color: theme.resources.textFillColorSecondary,
                ),
              )
            : Image.network(
                skin,
                cacheWidth: cacheSize,
                cacheHeight: cacheSize,
                fit: BoxFit.cover,
                errorBuilder: (_, __, ___) => ColoredBox(
                  color: theme.resources.subtleFillColorSecondary,
                  child: Icon(
                    Symbols.person,
                    size: size * 0.6,
                    color: theme.resources.textFillColorSecondary,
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
    final icon = instance.icon;
    final cacheSize = (size * MediaQuery.devicePixelRatioOf(context)).round();
    return ClipRRect(
      borderRadius: BorderRadius.circular(6),
      child: SizedBox(
        width: size,
        height: size,
        child: icon == null
            ? BrandIcon('minecraft', size: size)
            : Image.file(
                File(icon),
                cacheWidth: cacheSize,
                cacheHeight: cacheSize,
                fit: BoxFit.cover,
                errorBuilder: (_, __, ___) =>
                    BrandIcon('minecraft', size: size),
              ),
      ),
    );
  }
}
