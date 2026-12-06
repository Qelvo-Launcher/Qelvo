import 'package:flutter/foundation.dart';

import 'l10n.dart';

@immutable
class InstanceVm {
  const InstanceVm({
    required this.id,
    required this.name,
    required this.version,
    required this.loaderKind,
    required this.loaderBuild,
    required this.running,
    required this.modCount,
    required this.memoryMaxMb,
    required this.createdAt,
    this.icon,
    this.lastPlayedAt,
    this.notes = '',
  });

  final String id;
  final String name;
  final String version;
  final String loaderKind;
  final String loaderBuild;
  final String? icon;
  final bool running;
  final int modCount;
  final int memoryMaxMb;
  final int createdAt;
  final int? lastPlayedAt;
  final String notes;

  bool get hasLoader => loaderKind.isNotEmpty;

  /// Cheap structural comparison used to avoid rebuilding the UI when a
  /// snapshot did not actually change any visible field.
  bool sameAs(InstanceVm other) =>
      id == other.id &&
      name == other.name &&
      version == other.version &&
      loaderKind == other.loaderKind &&
      loaderBuild == other.loaderBuild &&
      icon == other.icon &&
      running == other.running &&
      modCount == other.modCount &&
      memoryMaxMb == other.memoryMaxMb &&
      createdAt == other.createdAt &&
      lastPlayedAt == other.lastPlayedAt &&
      notes == other.notes;

  String get loaderLabel {
    if (!hasLoader) return 'Vanilla';
    final name = switch (loaderKind) {
      'legacyfabric' => 'Legacy Fabric',
      'neoforge' => 'NeoForge',
      _ => loaderKind[0].toUpperCase() + loaderKind.substring(1),
    };
    return loaderBuild.isEmpty ? name : '$name $loaderBuild';
  }
}

@immutable
class InstanceDetailVm {
  const InstanceDetailVm({
    required this.instance,
    required this.gameDir,
    required this.memoryMinMb,
    required this.memoryMaxMb,
    required this.jvmArgs,
    required this.gameArgs,
    required this.notes,
    required this.fullscreen,
    required this.logPath,
    this.javaPath,
    this.server,
    this.width,
    this.height,
  });

  final InstanceVm instance;
  final String gameDir;
  final String? javaPath;
  final int memoryMinMb;
  final int memoryMaxMb;
  final List<String> jvmArgs;
  final List<String> gameArgs;
  final String notes;
  final String? server;
  final int? width;
  final int? height;
  final bool fullscreen;
  final String logPath;
}

@immutable
class AccountVm {
  const AccountVm({
    required this.id,
    required this.name,
    required this.uuid,
    required this.kind,
    required this.active,
    this.skinUrl,
    this.apiRoot,
  });

  final String id;
  final String name;
  final String uuid;
  final String kind;
  final bool active;
  final String? skinUrl;
  final String? apiRoot;

  String get kindLabel => switch (kind) {
    'microsoft' => 'Microsoft',
    'yggdrasil' => tr('External login'),
    'offline' => tr('Offline'),
    _ => kind,
  };

  bool sameAs(AccountVm other) =>
      id == other.id &&
      name == other.name &&
      uuid == other.uuid &&
      kind == other.kind &&
      active == other.active &&
      skinUrl == other.skinUrl &&
      apiRoot == other.apiRoot;
}

@immutable
class SettingsVm {
  const SettingsVm({
    required this.gameRoot,
    required this.language,
    required this.themeMode,
    required this.downloadConcurrency,
    required this.defaultMemoryMb,
    required this.defaultJvmArgs,
    required this.closeOnLaunch,
    required this.showSnapshots,
    required this.showOldVersions,
    required this.downloadMirror,
    required this.maxConcurrentTasks,
    this.seedColor,
    this.defaultJava,
    this.curseforgeApiKey,
  });

  final String gameRoot;
  final String language;
  final String themeMode;
  final int? seedColor;
  final int downloadConcurrency;
  final int defaultMemoryMb;
  final String? defaultJava;
  final List<String> defaultJvmArgs;
  final bool closeOnLaunch;
  final String? curseforgeApiKey;
  final bool showSnapshots;
  final bool showOldVersions;
  final String downloadMirror;
  final int maxConcurrentTasks;

  bool sameAs(SettingsVm other) =>
      gameRoot == other.gameRoot &&
      language == other.language &&
      themeMode == other.themeMode &&
      seedColor == other.seedColor &&
      downloadConcurrency == other.downloadConcurrency &&
      defaultMemoryMb == other.defaultMemoryMb &&
      defaultJava == other.defaultJava &&
      listEquals(defaultJvmArgs, other.defaultJvmArgs) &&
      closeOnLaunch == other.closeOnLaunch &&
      curseforgeApiKey == other.curseforgeApiKey &&
      showSnapshots == other.showSnapshots &&
      showOldVersions == other.showOldVersions &&
      downloadMirror == other.downloadMirror &&
      maxConcurrentTasks == other.maxConcurrentTasks;
}

@immutable
class TaskFileVm {
  const TaskFileVm({
    required this.name,
    required this.path,
    required this.current,
    required this.total,
    required this.done,
  });

  final String name;
  final String path;
  final int current;
  final int total;
  final bool done;

  double? get progress =>
      total > 0 ? (current / total).clamp(0.0, 1.0) : (done ? 1.0 : null);

  bool sameAs(TaskFileVm other) =>
      name == other.name &&
      path == other.path &&
      current == other.current &&
      total == other.total &&
      done == other.done;
}

@immutable
class TaskVm {
  const TaskVm({
    required this.id,
    required this.kind,
    required this.title,
    required this.status,
    required this.current,
    required this.total,
    required this.message,
    required this.startedAt,
    required this.speed,
    required this.files,
    this.instanceId,
    this.error,
    this.finishedAt,
  });

  final String id;
  final String kind;
  final String? instanceId;
  final String title;
  final String status;
  final int current;
  final int total;
  final String message;
  final double speed;
  final List<TaskFileVm> files;
  final String? error;
  final int startedAt;
  final int? finishedAt;

  bool get done => status != 'running';
  bool get running => status == 'running';
  double? get progress => total > 0 ? (current / total).clamp(0.0, 1.0) : null;
  int get filesDone => files.where((file) => file.done).length;

  bool sameAs(TaskVm other) {
    if (identical(this, other)) return true;
    if (id != other.id ||
        kind != other.kind ||
        instanceId != other.instanceId ||
        title != other.title ||
        status != other.status ||
        current != other.current ||
        total != other.total ||
        message != other.message ||
        speed != other.speed ||
        error != other.error ||
        startedAt != other.startedAt ||
        finishedAt != other.finishedAt ||
        files.length != other.files.length) {
      return false;
    }
    for (var index = 0; index < files.length; index++) {
      if (!files[index].sameAs(other.files[index])) return false;
    }
    return true;
  }
}

enum InstanceOperationKind {
  launching,
  stopping,
  installing,
  verifying,
  working,
}

/// A short-lived operation that belongs to one instance, derived from the
/// running task list. Used to drive inline progress on launch buttons and to
/// decide which actions must be disabled while work is in flight.
@immutable
class InstanceOperation {
  const InstanceOperation({
    required this.kind,
    required this.label,
    this.taskId,
    this.progress,
    this.message,
  });

  final InstanceOperationKind kind;
  final String label;
  final String? taskId;
  final double? progress;
  final String? message;

  bool get isLaunching => kind == InstanceOperationKind.launching;
  bool get isStopping => kind == InstanceOperationKind.stopping;
  bool get isInstalling => kind == InstanceOperationKind.installing;
  bool get isVerifying => kind == InstanceOperationKind.verifying;
  bool get isWorking => kind == InstanceOperationKind.working;
  bool get blocksLaunch =>
      isLaunching || isStopping || isInstalling || isVerifying || isWorking;
  bool get canCancel =>
      taskId != null && (isLaunching || isInstalling || isVerifying);
}

@immutable
class ModVm {
  const ModVm({
    required this.fileName,
    required this.name,
    required this.version,
    required this.loader,
    required this.description,
    required this.enabled,
    required this.size,
    required this.authors,
    this.modId,
    this.iconPath,
  });

  final String fileName;
  final String name;
  final String version;
  final String loader;
  final String description;
  final bool enabled;
  final int size;
  final List<String> authors;
  final String? modId;
  final String? iconPath;
}

@immutable
class PackVm {
  const PackVm({
    required this.fileName,
    required this.name,
    required this.description,
    required this.enabled,
    required this.size,
    this.iconPath,
  });

  final String fileName;
  final String name;
  final String description;
  final bool enabled;
  final int size;
  final String? iconPath;
}

@immutable
class WorldVm {
  const WorldVm({
    required this.folder,
    required this.name,
    required this.size,
    required this.lastModified,
    this.iconPath,
  });

  final String folder;
  final String name;
  final int size;
  final int lastModified;
  final String? iconPath;
}

@immutable
class ScreenshotVm {
  const ScreenshotVm({
    required this.fileName,
    required this.path,
    required this.size,
    required this.lastModified,
  });

  final String fileName;
  final String path;
  final int size;
  final int lastModified;
}

@immutable
class VersionVm {
  const VersionVm({
    required this.id,
    required this.kind,
    required this.releaseTime,
  });

  final String id;
  final String kind;
  final String releaseTime;
}

@immutable
class LoaderBuildVm {
  const LoaderBuildVm({
    required this.kind,
    required this.version,
    required this.gameVersion,
    required this.stable,
  });

  final String kind;
  final String version;
  final String gameVersion;
  final bool stable;
}

@immutable
class ContentHitVm {
  const ContentHitVm({
    required this.id,
    required this.slug,
    required this.title,
    required this.description,
    required this.author,
    required this.downloads,
    required this.categories,
    required this.gameVersions,
    required this.projectType,
    this.iconUrl,
  });

  final String id;
  final String slug;
  final String title;
  final String description;
  final String author;
  final int downloads;
  final List<String> categories;
  final List<String> gameVersions;
  final String projectType;
  final String? iconUrl;
}

@immutable
class ContentDependencyVm {
  const ContentDependencyVm({
    this.projectId,
    this.versionId,
    required this.dependencyType,
  });

  final String? projectId;
  final String? versionId;
  final String dependencyType;
}

@immutable
class ContentVersionVm {
  const ContentVersionVm({
    required this.id,
    required this.projectId,
    required this.name,
    required this.versionNumber,
    required this.gameVersions,
    required this.loaders,
    required this.downloadUrl,
    required this.fileName,
    required this.sha1,
    required this.fileSize,
    this.dependencies = const [],
  });

  final String id;
  final String projectId;
  final String name;
  final String versionNumber;
  final List<String> gameVersions;
  final List<String> loaders;
  final String downloadUrl;
  final String fileName;
  final String sha1;
  final int fileSize;
  final List<ContentDependencyVm> dependencies;

  int get requiredDependencyCount => dependencies
      .where((dependency) => dependency.dependencyType == 'required')
      .length;
}

@immutable
class DependencyVm {
  const DependencyVm({
    required this.source,
    required this.projectId,
    required this.versionId,
    required this.name,
    required this.versionNumber,
    required this.fileName,
    required this.downloadUrl,
    required this.sha1,
    required this.fileSize,
    required this.dependencyType,
    required this.installed,
    required this.installedVersion,
    required this.installedVersionId,
    required this.installedFileName,
    required this.installable,
  });

  final String source;
  final String projectId;
  final String versionId;
  final String name;
  final String versionNumber;
  final String fileName;
  final String downloadUrl;
  final String sha1;
  final int fileSize;
  final String dependencyType;
  final bool installed;
  final String installedVersion;
  final String installedVersionId;
  final String installedFileName;
  final bool installable;

  String get key => '$source:$projectId';

  bool get versionMatches =>
      versionId.isEmpty ||
      installedVersionId.isEmpty ||
      versionId == installedVersionId;

  bool get needsAttention => !installed || !versionMatches;

  DependencyVm copyWith({
    bool? installed,
    String? installedVersion,
    String? installedVersionId,
    String? installedFileName,
  }) {
    return DependencyVm(
      source: source,
      projectId: projectId,
      versionId: versionId,
      name: name,
      versionNumber: versionNumber,
      fileName: fileName,
      downloadUrl: downloadUrl,
      sha1: sha1,
      fileSize: fileSize,
      dependencyType: dependencyType,
      installed: installed ?? this.installed,
      installedVersion: installedVersion ?? this.installedVersion,
      installedVersionId: installedVersionId ?? this.installedVersionId,
      installedFileName: installedFileName ?? this.installedFileName,
      installable: installable,
    );
  }
}

@immutable
class DependencyGroupVm {
  const DependencyGroupVm({required this.dependency, required this.versions});

  /// The version suggested by the mod author, used as the initial selection.
  final DependencyVm dependency;

  /// Compatible versions the user can choose from, newest first. Always
  /// includes [dependency].
  final List<DependencyVm> versions;
}

@immutable
class ImportedModsVm {
  const ImportedModsVm({required this.count, required this.fileNames});

  final int count;
  final List<String> fileNames;
}

@immutable
class ModUpdateVm {
  const ModUpdateVm({
    required this.fileName,
    required this.name,
    required this.currentVersion,
    required this.latestVersion,
    required this.downloadUrl,
    required this.sha1,
    required this.projectId,
    this.dependencies = const [],
  });

  final String fileName;
  final String name;
  final String currentVersion;
  final String latestVersion;
  final String downloadUrl;
  final String sha1;
  final String projectId;
  final List<ContentDependencyVm> dependencies;

  int get requiredDependencyCount => dependencies
      .where((dependency) => dependency.dependencyType == 'required')
      .length;
}

@immutable
class JavaVm {
  const JavaVm({
    required this.path,
    required this.version,
    required this.vendor,
    required this.arch,
    required this.major,
  });

  final String path;
  final String version;
  final String vendor;
  final String arch;
  final int major;
}

@immutable
class ServerStatusVm {
  const ServerStatusVm({
    required this.host,
    required this.port,
    required this.online,
    required this.players,
    required this.maxPlayers,
    required this.version,
    required this.motd,
    required this.latencyMs,
    this.iconDataUrl,
  });

  final String host;
  final int port;
  final bool online;
  final int players;
  final int maxPlayers;
  final String version;
  final String motd;
  final int latencyMs;
  final String? iconDataUrl;
}

String formatBytes(int bytes) {
  if (bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  var value = bytes.toDouble();
  var unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return '${value.toStringAsFixed(value >= 100 || unit == 0 ? 0 : 1)} ${units[unit]}';
}

String formatSpeed(double bytesPerSecond) {
  if (bytesPerSecond <= 0) return '0 B/s';
  return '${formatBytes(bytesPerSecond.round())}/s';
}

String formatRelativeTime(int millis) {
  if (millis <= 0) return tr('Never');
  final date = DateTime.fromMillisecondsSinceEpoch(millis);
  final diff = DateTime.now().difference(date);
  if (diff.inMinutes < 1) return tr('Just now');
  if (diff.inHours < 1) {
    return tr('{count} min ago', {'count': diff.inMinutes});
  }
  if (diff.inDays < 1) {
    return tr('{count} h ago', {'count': diff.inHours});
  }
  if (diff.inDays < 30) {
    return tr('{count} d ago', {'count': diff.inDays});
  }
  return '${date.year}-${date.month.toString().padLeft(2, '0')}-${date.day.toString().padLeft(2, '0')}';
}

/// Returns a URL for the player's head. Online accounts use their UUID so the
/// head stays correct after a name change; offline accounts fall back to the
/// name-based head service.
String? playerHeadUrl(AccountVm? account) {
  if (account == null) return null;
  final uuid = account.uuid.replaceAll('-', '');
  if (uuid.length == 32 && account.kind != 'offline') {
    return 'https://crafatar.com/avatars/$uuid?size=64&overlay';
  }
  return 'https://mc-heads.net/avatar/${Uri.encodeComponent(account.name)}/64';
}
