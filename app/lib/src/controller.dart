import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:package_info_plus/package_info_plus.dart';
import 'package:window_manager/legacy.dart';

import 'model.dart';
import 'rust/api.dart' as rust;
import 'rust/api/types.dart' as rt;
import 'rust/frb_generated.dart';

class ToastMessage {
  const ToastMessage(this.message, {this.error = false});

  final String message;
  final bool error;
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
  Timer? _refreshDebounce;
  bool _refreshing = false;

  Future<void> init() async {
    if (initialized) return;
    try {
      await RustLib.init();
      final snapshot = await rust.bootstrap();
      _applySnapshot(snapshot);
      version = await _resolveVersion(snapshot.version);
      _events = rust.eventStream().listen(_onEvent);
      initialized = true;
      notifyListeners();
      unawaited(_refreshTasks());
    } catch (exception) {
      error = 'Initialization failed: $exception';
      notifyListeners();
    }
  }

  /// Prefer the version embedded in the platform bundle (pubspec `version` or
  /// `flutter build --build-name`) so release tags control the displayed
  /// version. Fall back to the Rust core's version if the platform has no
  /// package metadata available.
  Future<String> _resolveVersion(String fallback) async {
    try {
      final info = await PackageInfo.fromPlatform();
      final version = info.version.trim();
      if (version.isNotEmpty) return version;
    } catch (_) {
      // The plugin is best-effort; never let it block startup.
    }
    return fallback;
  }

  void _applySnapshot(rt.AppSnapshot snapshot) {
    os = snapshot.os;
    arch = snapshot.arch;
    dataDir = snapshot.dataDir;
    gameRoot = snapshot.gameRoot;
    instances = snapshot.instances.map(_instance).toList(growable: false);
    accounts = snapshot.accounts.map(_account).toList(growable: false);
    _rawSettings = snapshot.settings;
    settings = _settings(snapshot.settings);

    final running = snapshot.runningInstances.toSet();
    final startedNew = running.difference(_lastRunning);
    _lastRunning = running;
    if (_snapshotSeen && startedNew.isNotEmpty && settings.closeOnLaunch) {
      unawaited(
        windowManager.minimize().catchError((Object _) {
          // Minimizing is best-effort and should never break launching.
        }),
      );
    }
    _snapshotSeen = true;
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
    switch (event.kind) {
      case 'toast':
        _toasts.add(
          ToastMessage(event.message, error: event.level == 'error'),
        );
        break;
      case 'log':
        final id = event.instanceId;
        if (id != null) {
          final buffer = logs.putIfAbsent(id, () => <String>[]);
          buffer.add(event.message);
          if (buffer.length > 3000) {
            buffer.removeRange(0, buffer.length - 3000);
          }
          _logRevision++;
          notifyListeners();
        }
        break;
      case 'task':
        _scheduleRefresh();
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

  void _scheduleRefresh() {
    _refreshDebounce?.cancel();
    _refreshDebounce = Timer(const Duration(milliseconds: 200), () {
      unawaited(refresh());
    });
  }

  Future<void> refresh() async {
    if (!initialized || _refreshing) return;
    _refreshing = true;
    try {
      final snapshot = await rust.getSnapshot();
      _applySnapshot(snapshot);
      final remoteTasks = await rust.listTasks();
      tasks = remoteTasks.map(_task).toList(growable: false);
      error = null;
    } catch (exception) {
      error = exception.toString();
    } finally {
      _refreshing = false;
      notifyListeners();
    }
  }

  Future<void> _refreshTasks() async {
    if (!initialized) return;
    try {
      final remoteTasks = await rust.listTasks();
      tasks = remoteTasks.map(_task).toList(growable: false);
      notifyListeners();
    } catch (_) {}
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

  Future<void> launch(String id) => _guard(
    () async {
      await rust.launchInstance(id: id);
    },
    refreshAfter: false,
  );

  Future<void> stop(String id) => _guard(
    () async {
      await rust.stopInstance(id: id);
    },
    refreshAfter: false,
  );

  Future<void> deleteInstance(String id) => _guard(
    () async {
      await rust.deleteInstance(id: id);
    },
  );

  Future<void> duplicateInstance(String id) => _guard(
    () async {
      await rust.duplicateInstance(id: id);
    },
  );

  Future<void> repairInstance(String id) => _guard(
    () async {
      await rust.repairInstance(id: id);
    },
    refreshAfter: false,
  );

  Future<void> openInstanceDir(String id) => _guard(
    () async {
      await rust.openInstanceDir(id: id);
    },
    refreshAfter: false,
  );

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
    return _instance(summary);
  }

  Future<void> updateInstance(rt.UpdateInstanceRequest request) => _guard(
    () async {
      await rust.updateInstance(request: request);
    },
  );

  Future<List<VersionVm>> versions({bool snapshots = false, bool old = false}) async {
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
      _guard(
        () async {
          await rust.setModEnabled(
            id: id,
            fileName: fileName,
            enabled: enabled,
          );
        },
        refreshAfter: false,
      );

  Future<void> deleteMod(String id, String fileName) => _guard(
    () async {
      await rust.deleteMod(id: id, fileName: fileName);
    },
    refreshAfter: false,
  );

  Future<int> importMods(String id, List<String> paths) async {
    final count = await rust.importMods(id: id, paths: paths);
    await refresh();
    return count;
  }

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

  Future<void> deletePack(String id, String kind, String fileName) => _guard(
    () async {
      await rust.deletePack(id: id, kind: kind, fileName: fileName);
    },
    refreshAfter: false,
  );

  Future<void> deleteWorld(String id, String folder) => _guard(
    () async {
      await rust.deleteWorld(id: id, folder: folder);
    },
    refreshAfter: false,
  );

  Future<String> backupWorld(String id, String folder) =>
      rust.backupWorld(id: id, folder: folder);

  Future<void> deleteScreenshot(String id, String fileName) => _guard(
    () async {
      await rust.deleteScreenshot(id: id, fileName: fileName);
    },
    refreshAfter: false,
  );

  Future<void> addOfflineAccount(String name) => _guard(
    () async {
      await rust.addOfflineAccount(name: name);
    },
  );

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

  Future<void> setActiveAccount(String id) => _guard(
    () async {
      await rust.setActiveAccount(id: id);
    },
  );

  Future<void> removeAccount(String id) => _guard(
    () async {
      await rust.removeAccount(id: id);
    },
  );

  Future<void> saveSettings({
    required String gameRoot,
    required String themeMode,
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
      language: raw.language,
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

  Future<void> installJava(int major) => _guard(
    () async {
      await rust.installJava(major: major, packageType: 'jre');
    },
  );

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
          ),
        )
        .toList(growable: false);
  }

  Future<void> installContent(
    String instanceId,
    ContentVersionVm version, {
    String source = 'modrinth',
    String kind = 'mod',
  }) => _guard(
    () async {
      if (source == 'curseforge') {
        await rust.installCurseforgeVersion(
          instanceId: instanceId,
          projectId: int.parse(version.projectId),
          fileId: int.parse(version.id),
          fileName: version.fileName,
          kind: kind,
        );
      } else {
        await rust.installModrinthVersion(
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
            dependencies: const [],
          ),
          kind: kind,
        );
      }
    },
    refreshAfter: false,
  );

  Future<void> setInstanceIcon(String id, String source) => _guard(
    () async {
      await rust.setInstanceIcon(id: id, source: source);
    },
  );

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
          ),
        )
        .toList(growable: false);
  }

  Future<void> applyModUpdate(String id, ModUpdateVm update) => _guard(
    () async {
      await rust.applyModUpdate(
        instanceId: id,
        update: rt.ModUpdate(
          fileName: update.fileName,
          name: update.name,
          currentVersion: update.currentVersion,
          latestVersion: update.latestVersion,
          downloadUrl: update.downloadUrl,
          sha1: update.sha1,
          projectId: update.projectId,
        ),
      );
    },
    refreshAfter: false,
  );

  Future<void> refreshAccount(String id) => _guard(
    () async {
      await rust.refreshAccount(id: id);
    },
  );

  Future<ImportVm> importModpack(String path) async {
    final result = await rust.importModpack(path: path, name: null);
    await refresh();
    return ImportVm(
      instanceId: result.instanceId,
      taskId: result.taskId,
      name: result.name,
    );
  }

  Future<String> exportModpack(String id, String destination) =>
      rust.exportModpack(instanceId: id, destination: destination);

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
    notifyListeners();
  }

  Future<void> clearLogs(String id) async {
    await rust.clearLogs(id: id);
    logs.remove(id);
    _logRevision++;
    notifyListeners();
  }

  Future<String> uploadLog(String id) => rust.uploadLog(id: id);

  Future<void> openPath(String path) => _guard(
    () async {
      await rust.openPath(path: path);
    },
    refreshAfter: false,
  );

  @override
  void dispose() {
    _refreshDebounce?.cancel();
    _events?.cancel();
    _toasts.close();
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
