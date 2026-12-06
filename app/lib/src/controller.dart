import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:package_info_plus/package_info_plus.dart';
import 'package:window_manager/legacy.dart';

import 'l10n.dart';
import 'model.dart';
import 'rust/api.dart' as rust;
import 'rust/api/types.dart' as rt;
import 'rust/frb_generated.dart';
import 'terracotta.dart';

class ToastMessage {
  const ToastMessage(this.message, {this.error = false});

  final String message;
  final bool error;
}

/// A tiny [ChangeNotifier] used to publish high-frequency updates (task
/// progress, log lines) without rebuilding every page that listens to the
/// controller as a whole.
class _Signal extends ChangeNotifier {
  void ping() => notifyListeners();
}

class AppController extends ChangeNotifier {
  bool initialized = false;
  bool busy = false;
  String? error;
  String version = '0.1.0';
  String os = '';
  String arch = '';
  String dataDir = '';
  String gameRoot = '';

  List<InstanceVm> instances = const [];
  List<AccountVm> accounts = const [];
  List<TaskVm> tasks = const [];
  final TerracottaManager terracotta = TerracottaManager();
  SettingsVm settings = const SettingsVm(
    gameRoot: '',
    language: 'zh-CN',
    themeMode: 'system',
    downloadConcurrency: 16,
    defaultMemoryMb: 4096,
    defaultJvmArgs: const [],
    closeOnLaunch: false,
    showSnapshots: true,
    showOldVersions: false,
    downloadMirror: 'auto',
    maxConcurrentTasks: 4,
  );

  rt.Settings? _rawSettings;
  final Map<String, List<String>> logs = {};
  Set<String> _lastRunning = const {};
  bool _snapshotSeen = false;
  final StreamController<ToastMessage> _toasts =
      StreamController<ToastMessage>.broadcast();
  Stream<ToastMessage> get toasts => _toasts.stream;

  StreamSubscription<rt.CoreEvent>? _events;

  /// Set by the shell so pages can request a navigation change.
  void Function(int index)? requestNavigation;

  final _tasksSignal = _Signal();
  final _logSignal = _Signal();
  final _appearanceSignal = _Signal();
  String? _appearanceKey;

  /// Listen to this for task progress instead of the whole controller.
  Listenable get tasksListenable => _tasksSignal;
  Listenable get logsListenable => _logSignal;
  Listenable get appearanceListenable => _appearanceSignal;

  Timer? _refreshDebounce;
  Timer? _taskDebounce;
  Timer? _logPingTimer;
  bool _refreshing = false;
  bool _refreshPending = false;
  bool _tasksRefreshing = false;
  bool _tasksRefreshPending = false;
  bool _disposed = false;

  /// Instance ids whose launch was requested but whose task has not shown up
  /// in the task list yet.
  final Map<String, String> _pendingLaunchTasks = {};
  final Set<String> _keepWindowLaunches = {};
  final Set<String> _stopping = {};
  final Set<String> _busyInstances = {};
  final Map<String, String> _busyInstanceLabels = {};

  bool get hasAccount => accounts.isNotEmpty;

  bool isInstanceBusy(String id) => _busyInstances.contains(id);
  String? busyLabelFor(String id) => _busyInstanceLabels[id];

  bool isStopping(String id) => _stopping.contains(id);

  bool isLaunching(String id) {
    if (_pendingLaunchTasks.containsKey(id)) return true;
    final task = taskForInstance(id, kinds: const {'launch'});
    return task != null;
  }

  bool isInstalling(String id) =>
      taskForInstance(id, kinds: const {'install', 'modpack'}) != null;

  TaskVm? taskForInstance(
    String id, {
    Set<String>? kinds,
    bool includeFinished = false,
  }) {
    for (var index = tasks.length - 1; index >= 0; index--) {
      final task = tasks[index];
      if (task.instanceId != id) continue;
      if (!includeFinished && !task.running) continue;
      if (kinds != null && !kinds.contains(task.kind)) continue;
      return task;
    }
    return null;
  }

  /// Describes the operation currently blocking an instance, if any.
  InstanceOperation? operationFor(String id) {
    final busyLabel = _busyInstanceLabels[id];
    if (busyLabel != null) {
      return InstanceOperation(
        kind: InstanceOperationKind.working,
        label: busyLabel,
      );
    }
    if (_stopping.contains(id)) {
      return InstanceOperation(
        kind: InstanceOperationKind.stopping,
        label: tr('Stopping…'),
      );
    }
    final pending = _pendingLaunchTasks.containsKey(id);
    final launch = taskForInstance(id, kinds: const {'launch'});
    if (pending || launch != null) {
      final progress = launch?.progress;
      return InstanceOperation(
        kind: InstanceOperationKind.launching,
        label: progress == null
            ? tr('Launching…')
            : tr('Launching {percent}%', {'percent': (progress * 100).round()}),
        taskId: launch?.id ?? _pendingLaunchTasks[id],
        progress: progress,
        message: launch?.message,
      );
    }
    final install = taskForInstance(id, kinds: const {'install'});
    if (install != null) {
      final verifying = install.title.startsWith('Repairing');
      final progress = install.progress;
      final verb = verifying ? tr('Verifying') : tr('Installing');
      return InstanceOperation(
        kind: verifying
            ? InstanceOperationKind.verifying
            : InstanceOperationKind.installing,
        label: progress == null
            ? '$verb…'
            : '$verb ${(progress * 100).round()}%',
        taskId: install.id,
        progress: progress,
        message: install.message,
      );
    }
    final pack = taskForInstance(id, kinds: const {'modpack'});
    if (pack != null) {
      final progress = pack.progress;
      return InstanceOperation(
        kind: InstanceOperationKind.installing,
        label: progress == null
            ? tr('Installing…')
            : tr('Installing {percent}%', {
                'percent': (progress * 100).round(),
              }),
        taskId: pack.id,
        progress: progress,
        message: pack.message,
      );
    }
    final export = taskForInstance(id, kinds: const {'export'});
    if (export != null) {
      return InstanceOperation(
        kind: InstanceOperationKind.working,
        label: tr('Exporting…'),
        taskId: export.id,
        progress: export.progress,
        message: export.message,
      );
    }
    return null;
  }

  int get runningTaskCount =>
      tasks.where((task) => task.status == 'running').length;

  /// Aggregate progress across running tasks, used by the title bar.
  double? get runningTaskProgress {
    var current = 0;
    var total = 0;
    var measured = false;
    for (final task in tasks) {
      if (!task.running) continue;
      if (task.total > 0) {
        current += task.current;
        total += task.total;
        measured = true;
      }
    }
    if (!measured || total <= 0) return null;
    return (current / total).clamp(0.0, 1.0);
  }

  Future<void> init() async {
    if (initialized) return;
    try {
      // Resolve the bundle version in parallel with the heavier Rust bootstrap
      // instead of serialising two independent platform round-trips.
      final packageVersion = _platformVersion();
      await RustLib.init();
      final snapshot = await rust.bootstrap();
      _applySnapshot(snapshot);
      version = (await packageVersion) ?? snapshot.version;
      _events = rust.eventStream().listen(_onEvent);
      await terracotta.configure(snapshot.dataDir);
      initialized = true;
      _publishAppearance();
      notifyListeners();
      unawaited(_refreshTasks());
    } catch (exception) {
      error = tr('Initialization failed: {error}', {'error': exception});
      _publishAppearance();
      notifyListeners();
    }
  }

  /// Prefer the version embedded in the platform bundle (pubspec `version` or
  /// `flutter build --build-name`) so release tags control the displayed
  /// version. Falls back to the Rust core's version when platform metadata is
  /// unavailable. Returns `null` when the plugin cannot provide a version.
  Future<String?> _platformVersion() async {
    try {
      final info = await PackageInfo.fromPlatform();
      final version = info.version.trim();
      if (version.isNotEmpty) return version;
    } catch (_) {
      // The plugin is best-effort; never let it block startup.
    }
    return null;
  }

  Future<void> retryInit() async {
    error = null;
    _publishAppearance();
    notifyListeners();
    await init();
  }

  void _publishAppearance() {
    if (_disposed) return;
    final key = [
      initialized,
      error != null,
      settings.themeMode,
      settings.seedColor,
      settings.language,
    ].join('|');
    if (key == _appearanceKey) return;
    _appearanceKey = key;
    _appearanceSignal.ping();
  }

  bool _applySnapshot(rt.AppSnapshot snapshot) {
    final nextInstances = snapshot.instances
        .map(_instance)
        .toList(growable: false);
    final nextAccounts = snapshot.accounts
        .map(_account)
        .toList(growable: false);
    final nextSettings = _settings(snapshot.settings);
    final changed =
        os != snapshot.os ||
        arch != snapshot.arch ||
        dataDir != snapshot.dataDir ||
        gameRoot != snapshot.gameRoot ||
        !_sameList(instances, nextInstances, (a, b) => a.sameAs(b)) ||
        !_sameList(accounts, nextAccounts, (a, b) => a.sameAs(b)) ||
        !settings.sameAs(nextSettings);

    os = snapshot.os;
    arch = snapshot.arch;
    dataDir = snapshot.dataDir;
    gameRoot = snapshot.gameRoot;
    instances = nextInstances;
    accounts = nextAccounts;
    _rawSettings = snapshot.settings;
    settings = nextSettings;

    final running = snapshot.runningInstances.toSet();
    final startedNew = running.difference(_lastRunning);
    _lastRunning = running;
    if (startedNew.isNotEmpty) {
      final minimizeIds = startedNew.difference(_keepWindowLaunches);
      if (_snapshotSeen && settings.closeOnLaunch && minimizeIds.isNotEmpty) {
        unawaited(
          windowManager.minimize().catchError((Object _) {
            // Minimizing is best-effort and should never break launching.
          }),
        );
      }
      _keepWindowLaunches.removeAll(startedNew);
    }
    if (_stopping.isNotEmpty) {
      final stillStopping = _stopping.where(running.contains).length;
      if (stillStopping != _stopping.length) {
        _stopping.retainWhere(running.contains);
        if (!_disposed) _tasksSignal.ping();
      }
    }
    _snapshotSeen = true;
    _publishAppearance();
    return changed;
  }

  InstanceVm _instance(rt.InstanceSummary value) => InstanceVm(
    id: value.id,
    name: value.name,
    version: value.version,
    loaderKind: value.loaderKind,
    loaderBuild: value.loaderBuild,
    icon: value.icon,
    running: value.running,
    modCount: value.modCount,
    memoryMaxMb: value.memoryMaxMb,
    createdAt: value.createdAt,
    lastPlayedAt: value.lastPlayedAt,
    notes: value.notes,
  );

  InstanceDetailVm _detail(rt.InstanceDetail value) => InstanceDetailVm(
    instance: _instance(value.summary),
    gameDir: value.gameDir,
    javaPath: value.javaPath,
    memoryMinMb: value.memoryMinMb,
    memoryMaxMb: value.memoryMaxMb,
    jvmArgs: value.jvmArgs,
    gameArgs: value.gameArgs,
    notes: value.notes,
    server: value.server,
    width: value.width,
    height: value.height,
    fullscreen: value.fullscreen,
    logPath: value.logPath,
  );

  AccountVm _account(rt.AccountSummary value) => AccountVm(
    id: value.id,
    name: value.name,
    uuid: value.uuid,
    kind: value.kind,
    active: value.active,
    skinUrl: value.skinUrl,
    apiRoot: value.apiRoot,
  );

  SettingsVm _settings(rt.Settings value) => SettingsVm(
    gameRoot: value.gameRoot,
    language: value.language,
    themeMode: value.themeMode,
    seedColor: value.seedColor,
    downloadConcurrency: value.downloadConcurrency,
    defaultMemoryMb: value.defaultMemoryMb,
    defaultJava: value.defaultJava,
    defaultJvmArgs: value.defaultJvmArgs,
    closeOnLaunch: value.closeOnLaunch,
    curseforgeApiKey: value.curseforgeApiKey,
    showSnapshots: value.showSnapshots,
    showOldVersions: value.showOldVersions,
    downloadMirror: value.downloadMirror,
    maxConcurrentTasks: value.maxConcurrentTasks,
  );

  TaskVm _task(rt.TaskInfo value) => TaskVm(
    id: value.id,
    kind: value.kind,
    instanceId: value.instanceId,
    title: value.title,
    status: value.status,
    current: value.current,
    total: value.total,
    message: value.message,
    error: value.error,
    startedAt: value.startedAt,
    finishedAt: value.finishedAt,
    speed: value.speed,
    files: value.files
        .map(
          (file) => TaskFileVm(
            name: file.name,
            path: file.path,
            current: file.current,
            total: file.total,
            done: file.done,
          ),
        )
        .toList(growable: false),
  );

  void _onEvent(rt.CoreEvent event) {
    if (_disposed) return;
    switch (event.kind) {
      case 'toast':
        _toasts.add(ToastMessage(event.message, error: event.level == 'error'));
        break;
      case 'log':
        final id = event.instanceId;
        if (id != null) {
          final buffer = logs.putIfAbsent(id, () => <String>[]);
          buffer.add(event.message);
          // Trim in batches rather than shifting the whole list on every line.
          if (buffer.length > 3500) {
            buffer.removeRange(0, buffer.length - 3000);
          }
          _logRevision++;
          // Log lines can arrive hundreds of times per second. Coalesce the
          // notifications and leave the rest of the UI untouched.
          _pingLogs();
        }
        break;
      case 'task':
        _scheduleTaskRefresh();
        break;
      case 'instances':
      case 'accounts':
      case 'state':
        _scheduleRefresh();
        break;
    }
  }

  int _logRevision = 0;
  int get logRevision => _logRevision;

  /// Throttles full snapshot refreshes. Scheduling does not reset the timer,
  /// otherwise a steady stream of events could starve the UI update forever.
  void _scheduleRefresh() {
    if (_refreshDebounce?.isActive ?? false) return;
    _refreshDebounce = Timer(const Duration(milliseconds: 180), () {
      unawaited(refresh());
    });
  }

  void _scheduleTaskRefresh() {
    if (_taskDebounce?.isActive ?? false) return;
    _taskDebounce = Timer(const Duration(milliseconds: 150), () {
      unawaited(_refreshTasks());
    });
  }

  /// Coalesces high-frequency log pings into a single notification per frame
  /// budget. The first line schedules a trailing ping instead of notifying on
  /// every event.
  void _pingLogs() {
    if (_disposed || _logPingTimer != null) return;
    _logPingTimer = Timer(const Duration(milliseconds: 80), () {
      _logPingTimer = null;
      if (!_disposed) _logSignal.ping();
    });
  }

  bool _setTasks(List<TaskVm> value) {
    final next = List<TaskVm>.unmodifiable(value);
    final changed = !_sameList(tasks, next, (a, b) => a.sameAs(b));
    tasks = next;
    final runningIds = instances
        .where((instance) => instance.running)
        .map((instance) => instance.id)
        .toSet();
    final pendingBefore = _pendingLaunchTasks.length;
    _pendingLaunchTasks.removeWhere((instanceId, taskId) {
      if (runningIds.contains(instanceId)) return true;
      if (taskId.isEmpty) return false;
      final task = tasks.where((entry) => entry.id == taskId).firstOrNull;
      return task != null && !task.running;
    });
    final pendingChanged = _pendingLaunchTasks.length != pendingBefore;
    if (!_disposed && (changed || pendingChanged)) _tasksSignal.ping();
    return changed;
  }

  Future<void> refresh() async {
    if (!initialized) return;
    if (_refreshing) {
      _refreshPending = true;
      return;
    }
    _refreshing = true;
    var changed = false;
    try {
      final snapshot = await rust.getSnapshot();
      changed = _applySnapshot(snapshot);
      final errorBefore = error;
      final remoteTasks = await rust.listTasks();
      changed =
          _setTasks(remoteTasks.map(_task).toList(growable: false)) || changed;
      error = null;
      if (errorBefore != null) changed = true;
    } catch (exception) {
      final message = exception.toString();
      if (error != message) {
        error = message;
        _publishAppearance();
        changed = true;
      }
    } finally {
      _refreshing = false;
      if (_refreshPending && !_disposed) {
        _refreshPending = false;
        _scheduleRefresh();
      }
      if (!_disposed && changed) notifyListeners();
    }
  }

  Future<void> _refreshTasks() async {
    if (!initialized) return;
    if (_tasksRefreshing) {
      _tasksRefreshPending = true;
      return;
    }
    _tasksRefreshing = true;
    try {
      final remoteTasks = await rust.listTasks();
      _setTasks(remoteTasks.map(_task).toList(growable: false));
    } catch (_) {
      // A failed task poll should not interrupt the UI.
    } finally {
      _tasksRefreshing = false;
      if (_tasksRefreshPending) {
        _tasksRefreshPending = false;
        _scheduleTaskRefresh();
      }
    }
  }

  Future<void> cancelTask(String id) async {
    try {
      await rust.cancelTask(id: id);
    } catch (_) {
      // The task may have finished between the tap and the request.
    }
    await _refreshTasks();
  }

  Future<void> _guard(
    Future<void> Function() action, {
    bool refreshAfter = true,
  }) async {
    try {
      busy = true;
      notifyListeners();
      await action();
      if (refreshAfter) await refresh();
    } catch (exception) {
      _toasts.add(ToastMessage(exception.toString(), error: true));
    } finally {
      busy = false;
      notifyListeners();
    }
  }

  Future<void> launch(String id, {bool keepWindow = false}) async {
    if (operationFor(id) != null) return;
    if (instances.any((instance) => instance.id == id && instance.running)) {
      return;
    }
    if (!hasAccount) {
      _toasts.add(
        ToastMessage(
          tr('Add a Minecraft account before launching the game'),
          error: true,
        ),
      );
      return;
    }
    if (keepWindow) {
      _keepWindowLaunches.add(id);
    } else {
      _keepWindowLaunches.remove(id);
    }
    _pendingLaunchTasks[id] = '';
    _tasksSignal.ping();
    try {
      final taskId = await rust.launchInstance(id: id);
      _pendingLaunchTasks[id] = taskId;
      await _refreshTasks();
    } catch (exception) {
      _pendingLaunchTasks.remove(id);
      _keepWindowLaunches.remove(id);
      _tasksSignal.ping();
      _toasts.add(ToastMessage(exception.toString(), error: true));
    }
  }

  Future<void> stop(String id) async {
    if (_stopping.contains(id)) return;
    _stopping.add(id);
    _tasksSignal.ping();
    try {
      await rust.stopInstance(id: id);
      // `_stopping` is cleared once a snapshot reports the process as gone.
    } catch (exception) {
      _stopping.remove(id);
      _tasksSignal.ping();
      _toasts.add(ToastMessage(exception.toString(), error: true));
    }
  }

  Future<void> deleteInstance(String id) async {
    final instance = instances.where((item) => item.id == id).firstOrNull;
    if (instance != null && instance.running) {
      _toasts.add(
        ToastMessage(tr('Stop the game before deleting it'), error: true),
      );
      return;
    }
    final operation = operationFor(id);
    if (operation != null) {
      _toasts.add(
        ToastMessage(
          tr('{label} Wait for the current operation to finish.', {
            'label': operation.label,
          }),
          error: true,
        ),
      );
      return;
    }
    await _guard(() async {
      await rust.deleteInstance(id: id);
    });
  }

  Future<void> duplicateInstance(String id) async {
    if (operationFor(id) != null) return;
    await _runInstanceBusy(
      id,
      tr('Duplicating…'),
      () => rust.duplicateInstance(id: id),
      refreshAfter: true,
    );
  }

  Future<void> repairInstance(String id) async {
    if (operationFor(id) != null) return;
    await _runInstanceTask(id, () => rust.repairInstance(id: id));
  }

  Future<void> _runInstanceBusy(
    String id,
    String label,
    Future<void> Function() action, {
    bool refreshAfter = false,
  }) async {
    if (_busyInstances.contains(id)) return;
    _busyInstances.add(id);
    _busyInstanceLabels[id] = label;
    _tasksSignal.ping();
    try {
      await action();
      if (refreshAfter) await refresh();
    } catch (exception) {
      _toasts.add(ToastMessage(exception.toString(), error: true));
    } finally {
      _busyInstances.remove(id);
      _busyInstanceLabels.remove(id);
      if (!_disposed) _tasksSignal.ping();
    }
  }

  Future<void> _runInstanceTask(
    String id,
    Future<String> Function() action,
  ) async {
    try {
      final taskId = await action();
      _pendingLaunchTasks.remove(id);
      _tasksSignal.ping();
      if (taskId.isNotEmpty) {
        await _refreshTasks();
      }
    } catch (exception) {
      _toasts.add(ToastMessage(exception.toString(), error: true));
    }
  }

  Future<void> openInstanceDir(String id) => _guard(() async {
    await rust.openInstanceDir(id: id);
  }, refreshAfter: false);

  Future<InstanceDetailVm> detail(String id) async {
    return _detail(await rust.getInstance(id: id));
  }

  Future<InstanceVm> createInstance({
    required String name,
    required String version,
    required String loaderKind,
    required String loaderBuild,
    required int memoryMaxMb,
    bool install = true,
  }) async {
    final request = rt.CreateInstanceRequest(
      name: name,
      version: version,
      loaderKind: loaderKind,
      loaderBuild: loaderBuild,
      icon: null,
      memoryMaxMb: memoryMaxMb,
    );
    final summary = install
        ? await rust.installNewInstance(request: request)
        : await rust.createInstance(request: request);
    await refresh();
    // The install task starts immediately; fetch it so the instance page can
    // show progress without waiting for the next poll.
    unawaited(_refreshTasks());
    return _instance(summary);
  }

  Future<void> updateInstance(rt.UpdateInstanceRequest request) =>
      _guard(() async {
        await rust.updateInstance(request: request);
      });

  Future<List<VersionVm>> versions({
    bool snapshots = false,
    bool old = false,
  }) async {
    final values = await rust.listVersions(
      includeSnapshots: snapshots,
      includeOld: old,
    );
    return values
        .map(
          (value) => VersionVm(
            id: value.id,
            kind: value.kind,
            releaseTime: value.releaseTime,
          ),
        )
        .toList(growable: false);
  }

  Future<List<LoaderBuildVm>> loaderBuilds(String kind, String version) async {
    if (kind.isEmpty || kind == 'vanilla') return const [];
    final values = await rust.listLoaderBuilds(
      kind: kind,
      gameVersion: version,
    );
    return values
        .map(
          (value) => LoaderBuildVm(
            kind: value.kind,
            version: value.version,
            gameVersion: value.gameVersion,
            stable: value.stable,
          ),
        )
        .toList(growable: false);
  }

  Future<List<ModVm>> mods(String id) async {
    final values = await rust.listMods(id: id);
    return values
        .map(
          (value) => ModVm(
            fileName: value.fileName,
            name: value.name,
            version: value.version,
            loader: value.loader,
            description: value.description,
            enabled: value.enabled,
            size: value.size,
            authors: value.authors,
            modId: value.modId,
            iconPath: value.iconPath,
          ),
        )
        .toList(growable: false);
  }

  Future<void> setModEnabled(String id, String fileName, bool enabled) =>
      _guard(() async {
        await rust.setModEnabled(id: id, fileName: fileName, enabled: enabled);
      }, refreshAfter: false);

  Future<void> deleteMod(String id, String fileName) => _guard(() async {
    await rust.deleteMod(id: id, fileName: fileName);
  }, refreshAfter: false);

  Future<ImportedModsVm> importMods(String id, List<String> paths) async {
    final result = await rust.importMods(id: id, paths: paths);
    await refresh();
    return ImportedModsVm(count: result.count, fileNames: result.fileNames);
  }

  Future<List<DependencyGroupVm>> checkDependencies(
    String instanceId,
    List<ContentDependencyVm> dependencies, {
    String source = 'modrinth',
  }) async {
    if (dependencies.isEmpty) return const [];
    final values = await rust.checkDependencies(
      instanceId: instanceId,
      dependencies: dependencies
          .map(
            (dependency) => rt.ContentDependency(
              projectId: dependency.projectId,
              versionId: dependency.versionId,
              dependencyType: dependency.dependencyType,
            ),
          )
          .toList(growable: false),
      source: source,
    );
    return values.map(_dependencyGroup).toList(growable: false);
  }

  Future<List<DependencyGroupVm>> checkLocalModDependencies(
    String instanceId,
    List<String> fileNames,
  ) async {
    if (fileNames.isEmpty) return const [];
    final values = await rust.checkLocalModDependencies(
      instanceId: instanceId,
      fileNames: fileNames,
    );
    return values.map(_dependencyGroup).toList(growable: false);
  }

  Future<String> installDependency(
    String instanceId,
    DependencyVm dependency,
  ) async {
    final taskId = await rust.installDependency(
      instanceId: instanceId,
      dependency: _toRustDependency(dependency),
    );
    await _refreshTasks();
    return taskId;
  }

  Future<List<List<DependencyVm>>> listDependencyVersions(
    String instanceId,
    List<DependencyVm> dependencies, {
    bool includeAll = false,
  }) async {
    if (dependencies.isEmpty) return const [];
    final values = await rust.listDependencyVersions(
      instanceId: instanceId,
      dependencies: dependencies.map(_toRustDependency).toList(growable: false),
      includeAll: includeAll,
    );
    return values
        .map((versions) => versions.map(_dependency).toList(growable: false))
        .toList(growable: false);
  }

  rt.DependencyInfo _toRustDependency(DependencyVm dependency) =>
      rt.DependencyInfo(
        source: dependency.source,
        projectId: dependency.projectId,
        versionId: dependency.versionId,
        name: dependency.name,
        versionNumber: dependency.versionNumber,
        fileName: dependency.fileName,
        downloadUrl: dependency.downloadUrl,
        sha1: dependency.sha1,
        fileSize: dependency.fileSize,
        dependencyType: dependency.dependencyType,
        installed: dependency.installed,
        installedVersion: dependency.installedVersion,
        installedVersionId: dependency.installedVersionId,
        installedFileName: dependency.installedFileName,
        installable: dependency.installable,
      );

  /// Polls the task list until [taskId] is no longer running. Returns the final
  /// task, or `null` on timeout.
  Future<TaskVm?> awaitTask(
    String taskId, {
    Duration timeout = const Duration(minutes: 10),
  }) async {
    final deadline = DateTime.now().add(timeout);
    while (DateTime.now().isBefore(deadline)) {
      final values = await rust.listTasks();
      _setTasks(values.map(_task).toList(growable: false));
      final task = tasks.where((task) => task.id == taskId).firstOrNull;
      if (task != null && !task.running) return task;
      await Future<void>.delayed(const Duration(milliseconds: 300));
    }
    return null;
  }

  DependencyVm _dependency(rt.DependencyInfo value) => DependencyVm(
    source: value.source,
    projectId: value.projectId,
    versionId: value.versionId,
    name: value.name,
    versionNumber: value.versionNumber,
    fileName: value.fileName,
    downloadUrl: value.downloadUrl,
    sha1: value.sha1,
    fileSize: value.fileSize,
    dependencyType: value.dependencyType,
    installed: value.installed,
    installedVersion: value.installedVersion,
    installedVersionId: value.installedVersionId,
    installedFileName: value.installedFileName,
    installable: value.installable,
  );

  DependencyGroupVm _dependencyGroup(rt.DependencyGroup value) =>
      DependencyGroupVm(
        dependency: _dependency(value.dependency),
        versions: value.versions.map(_dependency).toList(growable: false),
      );

  Future<InstanceFilesVm> instanceFiles(String id) async {
    final value = await rust.instanceFiles(id: id);
    return InstanceFilesVm(
      mods: value.mods
          .map(
            (item) => ModVm(
              fileName: item.fileName,
              name: item.name,
              version: item.version,
              loader: item.loader,
              description: item.description,
              enabled: item.enabled,
              size: item.size,
              authors: item.authors,
              modId: item.modId,
              iconPath: item.iconPath,
            ),
          )
          .toList(growable: false),
      resourcePacks: value.resourcePacks.map(_pack).toList(growable: false),
      shaderPacks: value.shaderPacks.map(_pack).toList(growable: false),
      worlds: value.worlds
          .map(
            (item) => WorldVm(
              folder: item.folder,
              name: item.name,
              size: item.size,
              lastModified: item.lastModified,
              iconPath: item.iconPath,
            ),
          )
          .toList(growable: false),
      screenshots: value.screenshots
          .map(
            (item) => ScreenshotVm(
              fileName: item.fileName,
              path: item.path,
              size: item.size,
              lastModified: item.lastModified,
            ),
          )
          .toList(growable: false),
    );
  }

  PackVm _pack(rt.PackItem value) => PackVm(
    fileName: value.fileName,
    name: value.name,
    description: value.description,
    enabled: value.enabled,
    size: value.size,
    iconPath: value.iconPath,
  );

  Future<int> importPacks(String id, String kind, List<String> paths) async {
    final count = await rust.importPacks(id: id, kind: kind, paths: paths);
    await refresh();
    return count;
  }

  Future<void> deletePack(String id, String kind, String fileName) =>
      _guard(() async {
        await rust.deletePack(id: id, kind: kind, fileName: fileName);
      }, refreshAfter: false);

  Future<void> deleteWorld(String id, String folder) => _guard(() async {
    await rust.deleteWorld(id: id, folder: folder);
  }, refreshAfter: false);

  Future<String> backupWorld(String id, String folder) =>
      rust.backupWorld(id: id, folder: folder);

  Future<void> deleteScreenshot(String id, String fileName) => _guard(() async {
    await rust.deleteScreenshot(id: id, fileName: fileName);
  }, refreshAfter: false);

  Future<void> addOfflineAccount(String name) => _guard(() async {
    await rust.addOfflineAccount(name: name);
  });

  Future<rt.DeviceCodeInfo> startMicrosoftLogin() async {
    final info = await rust.startMicrosoftLogin();
    unawaited(Future<void>.delayed(const Duration(seconds: 2), refresh));
    return info;
  }

  Future<void> addYggdrasil(
    String apiRoot,
    String username,
    String password,
  ) async {
    busy = true;
    notifyListeners();
    try {
      await rust.addYggdrasilAccount(
        apiRoot: apiRoot,
        username: username,
        password: password,
      );
      await refresh();
    } finally {
      busy = false;
      notifyListeners();
    }
  }

  Future<void> setActiveAccount(String id) => _guard(() async {
    await rust.setActiveAccount(id: id);
  });

  Future<void> removeAccount(String id) => _guard(() async {
    await rust.removeAccount(id: id);
  });

  Future<void> saveSettings({
    required String gameRoot,
    required String themeMode,
    String? language,
    int? seedColor,
    required int downloadConcurrency,
    required int defaultMemoryMb,
    String? defaultJava,
    required List<String> defaultJvmArgs,
    required bool showSnapshots,
    required bool showOldVersions,
    required String downloadMirror,
    required bool closeOnLaunch,
    required int maxConcurrentTasks,
    String? curseforgeApiKey,
  }) async {
    final raw = _rawSettings;
    if (raw == null) return;
    final updated = rt.Settings(
      gameRoot: gameRoot,
      language: (language == null || language.trim().isEmpty)
          ? raw.language
          : language,
      themeMode: themeMode,
      seedColor: seedColor,
      downloadConcurrency: downloadConcurrency,
      defaultMemoryMb: defaultMemoryMb,
      defaultJava: defaultJava,
      defaultJvmArgs: defaultJvmArgs,
      closeOnLaunch: closeOnLaunch,
      curseforgeApiKey: curseforgeApiKey,
      modrinthToken: raw.modrinthToken,
      showSnapshots: showSnapshots,
      showOldVersions: showOldVersions,
      downloadMirror: downloadMirror,
      maxConcurrentTasks: maxConcurrentTasks,
    );
    await _guard(() async {
      final snapshot = await rust.updateSettings(settings: updated);
      _applySnapshot(snapshot);
    }, refreshAfter: false);
  }

  Future<List<JavaVm>> detectJava() async {
    final values = await rust.detectJava();
    return values
        .map(
          (value) => JavaVm(
            path: value.path,
            version: value.version,
            vendor: value.vendor,
            arch: value.arch,
            major: value.major,
          ),
        )
        .toList(growable: false);
  }

  Future<JavaVm> inspectJava(String path) async {
    final value = await rust.inspectJava(path: path);
    return JavaVm(
      path: value.path,
      version: value.version,
      vendor: value.vendor,
      arch: value.arch,
      major: value.major,
    );
  }

  Future<void> installJava(int major) => _guard(() async {
    await rust.installJava(major: major, packageType: 'jre');
  });

  Future<List<ContentHitVm>> search(
    String query, {
    String source = 'modrinth',
    String projectType = 'mod',
    String? gameVersion,
    String? loader,
    int offset = 0,
    int limit = 20,
  }) async {
    final values = source == 'curseforge'
        ? await rust.searchCurseforge(
            query: query,
            projectType: projectType,
            gameVersion: gameVersion,
            loader: loader,
            offset: offset,
          )
        : await rust.searchModrinth(
            query: query,
            projectType: projectType,
            gameVersion: gameVersion,
            loader: loader,
            offset: offset,
            limit: limit,
          );
    return values
        .map(
          (value) => ContentHitVm(
            id: value.id,
            slug: value.slug,
            title: value.title,
            description: value.description,
            author: value.author,
            downloads: value.downloads,
            categories: value.categories,
            gameVersions: value.gameVersions,
            projectType: value.projectType,
            iconUrl: value.iconUrl,
          ),
        )
        .toList(growable: false);
  }

  Future<List<ContentVersionVm>> contentVersions(
    String projectId, {
    String source = 'modrinth',
    String? gameVersion,
    String? loader,
  }) async {
    final values = source == 'curseforge'
        ? await rust.listCurseforgeFiles(
            projectId: projectId,
            gameVersion: gameVersion,
            loader: loader,
          )
        : await rust.listModrinthVersions(
            projectId: projectId,
            gameVersion: gameVersion,
            loader: loader,
          );
    return values
        .map(
          (value) => ContentVersionVm(
            id: value.id,
            projectId: value.projectId,
            name: value.name,
            versionNumber: value.versionNumber,
            gameVersions: value.gameVersions,
            loaders: value.loaders,
            downloadUrl: value.downloadUrl,
            fileName: value.fileName,
            sha1: value.sha1,
            fileSize: value.fileSize,
            dependencies: value.dependencies
                .map(
                  (dependency) => ContentDependencyVm(
                    projectId: dependency.projectId,
                    versionId: dependency.versionId,
                    dependencyType: dependency.dependencyType,
                  ),
                )
                .toList(growable: false),
          ),
        )
        .toList(growable: false);
  }

  Future<String> installContent(
    String instanceId,
    ContentVersionVm version, {
    String source = 'modrinth',
    String kind = 'mod',
  }) async {
    final String taskId;
    if (source == 'curseforge') {
      taskId = await rust.installCurseforgeVersion(
        instanceId: instanceId,
        projectId: int.parse(version.projectId),
        fileId: int.parse(version.id),
        fileName: version.fileName,
        kind: kind,
      );
    } else {
      taskId = await rust.installModrinthVersion(
        instanceId: instanceId,
        version: rt.ContentVersion(
          id: version.id,
          projectId: version.projectId,
          name: version.name,
          versionNumber: version.versionNumber,
          gameVersions: version.gameVersions,
          loaders: version.loaders,
          downloadUrl: version.downloadUrl,
          fileName: version.fileName,
          sha1: version.sha1,
          fileSize: version.fileSize,
          dependencies: version.dependencies
              .map(
                (dependency) => rt.ContentDependency(
                  projectId: dependency.projectId,
                  versionId: dependency.versionId,
                  dependencyType: dependency.dependencyType,
                ),
              )
              .toList(growable: false),
        ),
        kind: kind,
      );
    }
    await _refreshTasks();
    return taskId;
  }

  Future<void> setInstanceIcon(String id, String source) => _guard(() async {
    await rust.setInstanceIcon(id: id, source: source);
  });

  Future<int> importWorlds(String id, List<String> paths) async {
    final count = await rust.importWorlds(id: id, paths: paths);
    await refresh();
    return count;
  }

  Future<List<ModUpdateVm>> checkModUpdates(String id) async {
    final values = await rust.checkModUpdates(id: id);
    return values
        .map(
          (value) => ModUpdateVm(
            fileName: value.fileName,
            name: value.name,
            currentVersion: value.currentVersion,
            latestVersion: value.latestVersion,
            downloadUrl: value.downloadUrl,
            sha1: value.sha1,
            projectId: value.projectId,
            dependencies: value.dependencies
                .map(
                  (dependency) => ContentDependencyVm(
                    projectId: dependency.projectId,
                    versionId: dependency.versionId,
                    dependencyType: dependency.dependencyType,
                  ),
                )
                .toList(growable: false),
          ),
        )
        .toList(growable: false);
  }

  Future<String> applyModUpdate(String id, ModUpdateVm update) async {
    final taskId = await rust.applyModUpdate(
      instanceId: id,
      update: rt.ModUpdate(
        fileName: update.fileName,
        name: update.name,
        currentVersion: update.currentVersion,
        latestVersion: update.latestVersion,
        downloadUrl: update.downloadUrl,
        sha1: update.sha1,
        projectId: update.projectId,
        dependencies: update.dependencies
            .map(
              (dependency) => rt.ContentDependency(
                projectId: dependency.projectId,
                versionId: dependency.versionId,
                dependencyType: dependency.dependencyType,
              ),
            )
            .toList(growable: false),
      ),
    );
    await _refreshTasks();
    return taskId;
  }

  Future<void> refreshAccount(String id) => _guard(() async {
    await rust.refreshAccount(id: id);
  });

  Future<ImportVm> importModpack(String path) async {
    final result = await rust.importModpack(path: path, name: null);
    await refresh();
    unawaited(_refreshTasks());
    return ImportVm(
      instanceId: result.instanceId,
      taskId: result.taskId,
      name: result.name,
    );
  }

  Future<String> exportModpack(String id, String destination) async {
    final taskId = await rust.exportModpack(
      instanceId: id,
      destination: destination,
    );
    await _refreshTasks();
    return taskId;
  }

  Future<ServerStatusVm> pingServer(String host, int port) async {
    final value = await rust.pingServer(host: host, port: port);
    return ServerStatusVm(
      host: value.host,
      port: value.port,
      online: value.online,
      players: value.players,
      maxPlayers: value.maxPlayers,
      version: value.version,
      motd: value.motd,
      latencyMs: value.latencyMs,
      iconDataUrl: value.iconDataUrl,
    );
  }

  Future<void> loadLogs(String id) async {
    final values = await rust.getLogs(id: id, limit: BigInt.from(2000));
    logs[id] = values;
    _logRevision++;
    _logSignal.ping();
  }

  Future<void> clearLogs(String id) async {
    await rust.clearLogs(id: id);
    logs.remove(id);
    _logRevision++;
    _logSignal.ping();
  }

  Future<String> uploadLog(String id) => rust.uploadLog(id: id);

  Future<void> openPath(String path) => _guard(() async {
    await rust.openPath(path: path);
  }, refreshAfter: false);

  @override
  void dispose() {
    _disposed = true;
    _refreshDebounce?.cancel();
    _taskDebounce?.cancel();
    _logPingTimer?.cancel();
    _events?.cancel();
    _toasts.close();
    _tasksSignal.dispose();
    _logSignal.dispose();
    _appearanceSignal.dispose();
    terracotta.dispose();
    super.dispose();
  }
}

class InstanceFilesVm {
  const InstanceFilesVm({
    required this.mods,
    required this.resourcePacks,
    required this.shaderPacks,
    required this.worlds,
    required this.screenshots,
  });

  final List<ModVm> mods;
  final List<PackVm> resourcePacks;
  final List<PackVm> shaderPacks;
  final List<WorldVm> worlds;
  final List<ScreenshotVm> screenshots;
}

class ImportVm {
  const ImportVm({
    required this.instanceId,
    required this.taskId,
    required this.name,
  });

  final String instanceId;
  final String taskId;
  final String name;
}

/// Structural list comparison with a per-item equality callback. Used to skip
/// spurious notifications when the Rust core returns equivalent data.
bool _sameList<T>(List<T> a, List<T> b, bool Function(T a, T b) same) {
  if (identical(a, b)) return true;
  if (a.length != b.length) return false;
  for (var index = 0; index < a.length; index++) {
    if (!same(a[index], b[index])) return false;
  }
  return true;
}
