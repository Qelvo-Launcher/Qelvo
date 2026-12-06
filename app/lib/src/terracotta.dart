import 'dart:async';

import 'package:flutter/foundation.dart';

import 'l10n.dart';
import 'rust/api.dart' as rust;
import 'rust/api/types.dart' as rt;

/// Persisted preferences for the in-launcher Terracotta integration.
@immutable
class TerracottaConfig {
  const TerracottaConfig({this.publicNodes = const [], this.binaryPath});

  final List<String> publicNodes;
  final String? binaryPath;
}

/// Flutter-facing view of the Rust Terracotta manager.
///
/// Process lifecycle, downloads, archive extraction, persistence and all HTTP
/// calls live in `core::terracotta`; this class only mirrors the latest status
/// and polls it while the multiplayer page is visible.
class TerracottaManager extends ChangeNotifier {
  static const _pollInterval = Duration(milliseconds: 700);
  static const _emptyStatus = rt.TerracottaStatus(
    installed: false,
    running: false,
    starting: false,
    busy: false,
    installing: false,
    state: 'idle',
    members: [],
    logTail: [],
  );

  rt.TerracottaStatus _status = _emptyStatus;
  TerracottaConfig _config = const TerracottaConfig();
  String? _localError;
  String _statusSignature = '';
  String? _configuredFor;
  Timer? _poller;
  bool _pageActive = false;
  bool _refreshing = false;
  bool _disposed = false;
  Future<bool>? _startFuture;

  TerracottaConfig get config => _config;
  rt.TerracottaStatus get status => _status;
  bool get installed => _status.installed;
  bool get reachable => _status.running;
  bool get starting => _status.starting;
  bool get busy => _status.busy;
  bool get downloading => _status.installing;
  double? get downloadProgress => _status.downloadProgress;
  String get state => _status.state;
  String? get room => _status.room;
  String? get url => _status.url;
  String? get difficulty => _status.difficulty;
  int? get exceptionType => _status.exceptionType;
  List<rt.TerracottaMemberInfo> get members => _status.members;
  String? get version => _status.version;
  String? get binaryPath => _status.binaryPath ?? _config.binaryPath;
  List<String> get logTail => _status.logTail;
  bool get active =>
      _status.running && _status.state != 'waiting' && _status.state != 'idle';
  bool get canCreateRoom =>
      _status.running &&
      (_status.state == 'waiting' || _status.state == 'idle');
  bool get canJoinRoom => canCreateRoom;

  /// Translated user-facing error. Rust stores stable English messages so the
  /// Flutter layer can localize them without leaking UI concerns into the core.
  String? get error {
    final message = _status.error ?? _localError;
    if (message == null || message.isEmpty) return null;
    return tr(message);
  }

  /// Loads the persisted configuration and the last known status.
  Future<void> configure(String dataDir) async {
    if (_configuredFor == dataDir) return;
    _configuredFor = dataDir;
    try {
      _applyConfig(await rust.terracottaConfig());
      _applyStatus(await rust.terracottaStatus());
    } catch (_) {
      // The Rust core is not ready yet; the page can retry on demand.
      _configuredFor = null;
    }
  }

  /// Called by the multiplayer page while it is visible. Polling pauses when
  /// the page is not on screen to avoid background FFI traffic.
  void setPageActive(bool active) {
    if (_pageActive == active) return;
    _pageActive = active;
    if (active) {
      _restartPoller();
      unawaited(refreshState());
    } else {
      _poller?.cancel();
      _poller = null;
    }
  }

  /// Starts Terracotta if necessary and returns whether it can accept rooms.
  Future<bool> ensureReady() async {
    if (_status.running && _status.error == null) return true;
    final running = _startFuture;
    if (running != null) return running;
    final future = _ensureReady();
    _startFuture = future;
    try {
      return await future;
    } finally {
      if (identical(_startFuture, future)) _startFuture = null;
    }
  }

  Future<bool> _ensureReady() async {
    _localError = null;
    try {
      _applyStatus(await rust.terracottaEnsureReady());
    } catch (exception) {
      _localError = tr('Could not start Terracotta: {error}', {
        'error': '$exception',
      });
      _notify();
    }
    return _status.running && _status.error == null;
  }

  /// Polls `GET /state`; the heavy lifting happens in Rust.
  Future<void> refreshState() async {
    if (_disposed || _refreshing) return;
    _refreshing = true;
    try {
      _applyStatus(await rust.terracottaRefresh());
    } catch (_) {
      // A failed poll should not interrupt the UI; Rust tracks the failure
      // count and resets the process state after several misses.
    } finally {
      _refreshing = false;
    }
  }

  Future<bool> createRoom({
    required String playerName,
    List<String> publicNodes = const [],
  }) async {
    _localError = null;
    try {
      _applyStatus(
        await rust.terracottaStartHost(
          playerName: playerName,
          publicNodes: publicNodes,
        ),
      );
    } catch (exception) {
      _localError = tr('Could not create the room: {error}', {
        'error': '$exception',
      });
      _notify();
    }
    return _status.error == null && _status.installed;
  }

  Future<bool> joinRoom({
    required String code,
    required String playerName,
    List<String> publicNodes = const [],
  }) async {
    final room = code.trim();
    if (room.isEmpty) {
      _localError = tr('Enter a room code.');
      _notify();
      return false;
    }
    _localError = null;
    try {
      _applyStatus(
        await rust.terracottaJoin(
          room: room,
          playerName: playerName,
          publicNodes: publicNodes,
        ),
      );
    } catch (exception) {
      _localError = tr('Could not join the room: {error}', {
        'error': '$exception',
      });
      _notify();
    }
    return _status.error == null && _status.installed;
  }

  Future<void> reset() async {
    _localError = null;
    try {
      _applyStatus(await rust.terracottaReset());
    } catch (exception) {
      _localError = '$exception';
      _notify();
    }
  }

  Future<void> stop() async {
    _localError = null;
    try {
      _applyStatus(await rust.terracottaStop());
    } catch (exception) {
      _localError = '$exception';
      _notify();
    }
  }

  Future<bool> install() async {
    _localError = null;
    try {
      _applyStatus(await rust.terracottaInstall());
      if (_status.binaryPath != null) {
        _config = TerracottaConfig(
          publicNodes: _config.publicNodes,
          binaryPath: _status.binaryPath,
        );
      }
    } catch (exception) {
      _localError = tr('Could not install Terracotta: {error}', {
        'error': '$exception',
      });
      _notify();
    }
    return _status.installed && _status.error == null;
  }

  Future<void> saveConfig({
    List<String>? publicNodes,
    String? binaryPath,
    bool clearBinaryPath = false,
  }) async {
    final nextBinary = clearBinaryPath
        ? null
        : (binaryPath ?? _config.binaryPath ?? _status.binaryPath);
    try {
      _applyConfig(
        await rust.saveTerracottaConfig(
          publicNodes: publicNodes ?? _config.publicNodes,
          binaryPath: nextBinary,
        ),
      );
    } catch (_) {
      // Preferences are best-effort; never break the page over them.
    }
  }

  Future<void> chooseBinary(String path) async {
    await saveConfig(binaryPath: path);
    _localError = null;
    _notify();
  }

  void _applyConfig(rt.TerracottaConfigInfo info) {
    final changed =
        !listEquals(_config.publicNodes, info.publicNodes) ||
        _config.binaryPath != info.binaryPath;
    _config = TerracottaConfig(
      publicNodes: info.publicNodes,
      binaryPath: info.binaryPath,
    );
    if (changed) _notify();
  }

  void _applyStatus(rt.TerracottaStatus status) {
    final signature = _signatureOf(status);
    _status = status;
    if (signature != _statusSignature) {
      _statusSignature = signature;
      _localError = null;
      _notify();
    }
  }

  void _restartPoller() {
    _poller?.cancel();
    _poller = null;
    if (!_pageActive || _disposed) return;
    _poller = Timer.periodic(_pollInterval, (_) {
      unawaited(refreshState());
    });
  }

  void _notify() {
    if (_disposed) return;
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _poller?.cancel();
    _poller = null;
    super.dispose();
  }

  static String _signatureOf(rt.TerracottaStatus status) {
    return [
      status.installed,
      status.running,
      status.starting,
      status.busy,
      status.installing,
      status.downloadProgress,
      status.state,
      status.version,
      status.room,
      status.url,
      status.difficulty,
      status.exceptionType,
      status.binaryPath,
      status.error,
      for (final member in status.members)
        '${member.machineId}/${member.name}/${member.vendor}/${member.kind}',
    ].join('|');
  }
}

/// Trims an invite code before it is sent to the Rust core.
String normalizeRoomCode(String code) => code.trim();

/// Ensures a list of relay nodes is clean before handing it to the Rust core.
List<String> normalizePublicNodes(String input) {
  return input
      .split(RegExp(r'[\r\n,]+'))
      .map((node) => node.trim())
      .where((node) => node.isNotEmpty)
      .toList(growable: false);
}
