import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:fluent_ui/fluent_ui.dart';
import 'package:flutter/services.dart';
import 'package:material_symbols_icons/symbols.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import '../rust/api/types.dart' as rt;
import '../terracotta.dart';
import '../ui/widgets.dart';

typedef _StatusSummary = ({
  IconData icon,
  Color color,
  String title,
  String description,
  double? progress,
});

class MultiplayerPage extends StatefulWidget {
  const MultiplayerPage({
    super.key,
    required this.controller,
    this.onOpenAccounts,
  });

  final AppController controller;
  final VoidCallback? onOpenAccounts;

  @override
  State<MultiplayerPage> createState() => _MultiplayerPageState();
}

class _MultiplayerPageState extends State<MultiplayerPage> {
  late final TextEditingController _nodes;
  Timer? _configDebounce;

  TerracottaManager get _terracotta => widget.controller.terracotta;

  /// The Scaffolding player name is the active Minecraft account name, not a
  /// separate per-launcher nickname.
  String? get _playerName {
    return widget.controller.accounts
        .where((account) => account.active)
        .firstOrNull
        ?.name;
  }

  InstanceVm? get _runningInstance {
    return widget.controller.instances
        .where((instance) => instance.running)
        .firstOrNull;
  }

  bool get _gameRunning => _runningInstance != null;
  bool get _busy => _terracotta.busy || _terracotta.downloading;

  @override
  void initState() {
    super.initState();
    _nodes = TextEditingController(
      text: _terracotta.config.publicNodes.join('\n'),
    );
    _terracotta.setPageActive(true);
    unawaited(_terracotta.ensureReady());
  }

  @override
  void dispose() {
    _configDebounce?.cancel();
    _terracotta.setPageActive(false);
    _nodes.dispose();
    super.dispose();
  }

  void _scheduleConfigSave() {
    _configDebounce?.cancel();
    _configDebounce = Timer(const Duration(milliseconds: 400), () {
      unawaited(
        _terracotta.saveConfig(publicNodes: normalizePublicNodes(_nodes.text)),
      );
    });
  }

  Future<void> _install() async {
    final ok = await _terracotta.install();
    if (!mounted) return;
    if (!ok) {
      final error = _terracotta.error;
      if (error != null) showToast(context, error, error: true);
      return;
    }
    final started = await _terracotta.ensureReady();
    if (!mounted) return;
    if (!started) {
      final error = _terracotta.error;
      if (error != null) showToast(context, error, error: true);
    }
  }

  Future<void> _pickBinary() async {
    final group = XTypeGroup(
      label: tr('EasyTier core'),
      extensions: Platform.isWindows ? const ['exe'] : null,
    );
    final file = await openFile(acceptedTypeGroups: [group]);
    if (file == null || !mounted) return;
    await _terracotta.stop();
    await _terracotta.chooseBinary(file.path);
    final started = await _terracotta.ensureReady();
    if (!mounted) return;
    if (!started) {
      final error = _terracotta.error;
      if (error != null) showToast(context, error, error: true);
    }
  }

  Future<void> _createRoom() async {
    final playerName = _playerName;
    if (playerName == null) {
      showToast(
        context,
        tr('Add a Minecraft account before playing with friends'),
        error: true,
      );
      return;
    }
    if (_busy) return;

    final proceed = await _confirmHostStart();
    if (!mounted || !proceed) return;

    final ok = await _terracotta.createRoom(
      playerName: playerName,
      publicNodes: normalizePublicNodes(_nodes.text),
    );
    if (!mounted || ok) return;
    final error = _terracotta.error;
    if (error != null) showToast(context, error, error: true);
  }

  Future<bool> _confirmHostStart() async {
    if (_gameRunning) return true;

    final proceed = await showDialog<bool>(
      context: context,
      builder: (context) => ContentDialog(
        constraints: dialogConstraints(context, maxWidth: 480),
        title: Text(tr('Minecraft is not running')),
        content: Text(
          tr(
            'Start Minecraft first, open a world and choose “Open to LAN”, then create the room. You can also keep scanning and open the world later.',
          ),
        ),
        actions: [
          Button(
            onPressed: () => Navigator.pop(context, false),
            child: Text(tr('Cancel')),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(tr('Continue anyway')),
          ),
        ],
      ),
    );
    if (!mounted) return false;
    return proceed ?? false;
  }

  Future<void> _promptJoin() async {
    if (_busy) return;
    if (_playerName == null) {
      showToast(
        context,
        tr('Add a Minecraft account before playing with friends'),
        error: true,
      );
      return;
    }

    final codeController = TextEditingController();
    try {
      final result = await showDialog<String>(
        context: context,
        builder: (dialogContext) => StatefulBuilder(
          builder: (context, setDialogState) {
            final theme = FluentTheme.of(context);
            final canSubmit = codeController.text.trim().isNotEmpty;
            return ContentDialog(
              constraints: dialogConstraints(context, maxWidth: 440),
              title: Text(tr('Join room')),
              content: SizedBox(
                width: double.infinity,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      tr('Enter the room code shared by the host.'),
                      style: theme.typography.caption?.copyWith(
                        color: theme.resources.textFillColorSecondary,
                      ),
                    ),
                    const SizedBox(height: 10),
                    TextBox(
                      controller: codeController,
                      autofocus: true,
                      placeholder: 'U/XXXX-XXXX-XXXX-XXXX',
                      onChanged: (_) => setDialogState(() {}),
                      onSubmitted: (value) {
                        if (value.trim().isNotEmpty) {
                          Navigator.pop(dialogContext, value);
                        }
                      },
                    ),
                  ],
                ),
              ),
              actions: [
                Button(
                  onPressed: () => Navigator.pop(dialogContext),
                  child: Text(tr('Cancel')),
                ),
                FilledButton(
                  onPressed: canSubmit
                      ? () => Navigator.pop(dialogContext, codeController.text)
                      : null,
                  child: Text(tr('Join room')),
                ),
              ],
            );
          },
        ),
      );
      if (!mounted || result == null) return;
      final code = normalizeRoomCode(result);
      if (code.isEmpty) {
        showToast(context, tr('Enter a room code.'), error: true);
        return;
      }
      await _joinRoom(code);
    } finally {
      codeController.dispose();
    }
  }

  Future<void> _joinRoom(String code) async {
    final playerName = _playerName;
    if (playerName == null) {
      showToast(
        context,
        tr('Add a Minecraft account before playing with friends'),
        error: true,
      );
      return;
    }
    final ok = await _terracotta.joinRoom(
      code: code,
      playerName: playerName,
      publicNodes: normalizePublicNodes(_nodes.text),
    );
    if (!mounted || ok) return;
    final error = _terracotta.error;
    if (error != null) showToast(context, error, error: true);
  }

  void _reset() {
    unawaited(_terracotta.reset());
  }

  Future<void> _copy(String value) async {
    await Clipboard.setData(ClipboardData(text: value));
    if (mounted) showToast(context, tr('Copied'));
  }

  @override
  Widget build(BuildContext context) {
    return ScaffoldPage(
      padding: kPagePadding,
      content: ListenableBuilder(
        listenable: _terracotta,
        builder: (context, _) {
          final manager = _terracotta;
          return SingleChildScrollView(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 800),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    QPageHeader(
                      title: tr('Terracotta multiplayer'),
                      subtitle: tr(
                        'Play with friends without port forwarding. Share a room code and join like a LAN world.',
                      ),
                      trailing: [_StatusPill(manager: manager)],
                    ),
                    if (manager.error != null) ...[
                      ErrorBanner(message: manager.error!),
                      const SizedBox(height: 12),
                    ],
                    _StatusCard(
                      summary: _summary(context),
                      playerName: _playerName,
                      runningInstance: _runningInstance,
                      onOpenAccounts: widget.onOpenAccounts,
                    ),
                    const SizedBox(height: 12),
                    _body(context),
                    const SizedBox(height: 12),
                    _advancedPanel(context),
                    const SizedBox(height: 4),
                  ],
                ),
              ),
            ),
          );
        },
      ),
    );
  }

  _StatusSummary _summary(BuildContext context) {
    final theme = FluentTheme.of(context);
    final manager = _terracotta;
    final accent = theme.accentColor.normal;

    if (manager.downloading) {
      final progress = manager.downloadProgress;
      return (
        icon: Symbols.download,
        color: accent,
        title: tr('Downloading EasyTier…'),
        description: progress == null
            ? tr('Downloading EasyTier…')
            : tr('Downloading EasyTier… {percent}%', {
                'percent': (progress * 100).round(),
              }),
        progress: progress == null ? null : progress * 100,
      );
    }

    if (!manager.installed) {
      return (
        icon: Symbols.download,
        color: accent,
        title: tr('Install multiplayer components'),
        description: tr(
          'Qelvo implements the Terracotta/Scaffolding protocol directly and downloads the official EasyTier engine as the network layer. No separate Terracotta client is needed.',
        ),
        progress: 0.0,
      );
    }

    return switch (manager.state) {
      'host-scanning' => (
        icon: Symbols.radar,
        color: Colors.orange.normal,
        title: tr('Scanning for a LAN world…'),
        description: tr(
          'Open a world in Minecraft and choose “Open to LAN”. The room will be created as soon as the world is found.',
        ),
        progress: null,
      ),
      'host-starting' => (
        icon: Symbols.hub,
        color: Colors.orange.normal,
        title: tr('Creating room…'),
        description: tr('Hang on while the room code is created.'),
        progress: null,
      ),
      'host-ok' => (
        icon: Symbols.check_circle,
        color: Colors.green.normal,
        title: tr('Room ready'),
        description: tr('Share this room code with your friends.'),
        progress: 100.0,
      ),
      'guest-connecting' || 'guest-starting' => (
        icon: Symbols.sync,
        color: Colors.orange.normal,
        title: tr('Joining room…'),
        description: _guestConnectingDescription(manager),
        progress: null,
      ),
      'guest-ok' => (
        icon: Symbols.check_circle,
        color: Colors.green.normal,
        title: tr('Connected'),
        description: tr(
          'Open the Minecraft multiplayer list and double-click “Terracotta LAN” to join. If it does not appear, use the direct address below.',
        ),
        progress: 100.0,
      ),
      'exception' => (
        icon: Symbols.error,
        color: Colors.red.normal,
        title: tr('Connection problem'),
        description: _exceptionMessage(manager.exceptionType),
        progress: 100.0,
      ),
      _ => (
        icon: Symbols.lan,
        color: accent,
        title: tr('Ready'),
        description: tr('Create a room, or join one with a code.'),
        progress: 100.0,
      ),
    };
  }

  String _guestConnectingDescription(TerracottaManager manager) {
    final difficulty = manager.difficulty;
    if (difficulty == null || difficulty == 'UNKNOWN') {
      return tr('Connecting to the host. This can take a few seconds.');
    }
    return tr('Connecting to the host · NAT difficulty: {difficulty}', {
      'difficulty': _localizedDifficulty(difficulty),
    });
  }

  String _exceptionMessage(int? type) {
    return switch (type) {
      0 => tr('Could not connect to the host. The room may be closed.'),
      1 => tr('The connection to the host was lost.'),
      2 => tr('EasyTier crashed on the guest side.'),
      3 => tr('EasyTier crashed on the host side.'),
      4 => tr('The host Minecraft server is offline. The room was closed.'),
      5 => tr(
        'Scaffolding protocol error. Please report this to the developers.',
      ),
      _ => tr('The multiplayer engine reported an unknown error.'),
    };
  }

  Widget _body(BuildContext context) {
    final manager = _terracotta;
    if (!manager.installed) return _installPanel(context);
    return switch (manager.state) {
      'waiting' || 'idle' => _waitingPanel(context),
      'host-scanning' => _hostScanningPanel(context),
      'host-starting' => _hostStartingPanel(context),
      'host-ok' => _hostOkPanel(context),
      'guest-connecting' || 'guest-starting' => _guestProgressPanel(context),
      'guest-ok' => _guestOkPanel(context),
      'exception' => _exceptionPanel(context),
      _ => _waitingPanel(context),
    };
  }

  Widget _installPanel(BuildContext context) {
    final manager = _terracotta;
    final progress = manager.downloadProgress;
    return _ActionPanel(
      hint: tr('EasyTier network components are required.'),
      children: [
        _ActionTile(
          icon: Symbols.download,
          title: tr('Download and install'),
          subtitle: manager.downloading
              ? (progress == null
                    ? tr('Downloading EasyTier…')
                    : tr('Downloading EasyTier… {percent}%', {
                        'percent': (progress * 100).round(),
                      }))
              : tr(
                  'Downloads use mainland-China-friendly mirrors and are verified by SHA-256 before running.',
                ),
          onPressed: manager.downloading ? null : _install,
          busy: manager.downloading,
          isStatic: manager.downloading,
        ),
        _ActionTile(
          icon: Symbols.folder_open,
          title: tr('Choose executable'),
          subtitle: tr('Use a local EasyTier core if the download fails.'),
          onPressed: manager.downloading ? null : _pickBinary,
        ),
      ],
    );
  }

  Widget _waitingPanel(BuildContext context) {
    final account = _playerName;
    final ready = account != null && !_busy;

    return _ActionPanel(
      hint: account == null
          ? tr('Add a Minecraft account before playing with friends')
          : tr(
              'Launch Minecraft first, open a world and choose “Open to LAN”. Qelvo will find it automatically.',
            ),
      children: [
        if (account == null && widget.onOpenAccounts != null)
          _ActionTile(
            icon: Symbols.person_add,
            title: tr('Add account'),
            subtitle: tr('A Minecraft account is required to host or join.'),
            onPressed: widget.onOpenAccounts!,
          ),
        _ActionTile(
          icon: Symbols.hub,
          title: tr('Create room'),
          subtitle: tr('Scan for a LAN world and generate a room code.'),
          onPressed: ready ? _createRoom : null,
          busy: _busy,
        ),
        _ActionTile(
          icon: Symbols.group_add,
          title: tr('Join room'),
          subtitle: tr('Enter the room code shared by the host.'),
          onPressed: ready ? _promptJoin : null,
          busy: _busy,
        ),
      ],
    );
  }

  Widget _hostScanningPanel(BuildContext context) {
    return _ActionPanel(
      hint: tr(
        'Open a world in Minecraft and choose “Open to LAN”. The room will be created as soon as the world is found.',
      ),
      children: [
        _ActionTile(
          icon: Symbols.arrow_back,
          title: tr('Cancel'),
          subtitle: tr('Stop scanning and return to the room chooser.'),
          onPressed: _busy ? null : _reset,
        ),
      ],
    );
  }

  Widget _hostStartingPanel(BuildContext context) {
    return _ActionPanel(
      hint: tr('Hang on while the room code is created.'),
      children: [
        _ActionTile(
          icon: Symbols.arrow_back,
          title: tr('Cancel'),
          subtitle: tr(
            'Stop creating the room and return to the room chooser.',
          ),
          onPressed: _busy ? null : _reset,
        ),
      ],
    );
  }

  Widget _hostOkPanel(BuildContext context) {
    final room = _terracotta.room ?? '';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _CodeBox(
          label: tr('Room code'),
          value: room,
          onCopy: room.isEmpty ? null : () => _copy(room),
        ),
        const SizedBox(height: 10),
        _ActionPanel(
          hint: tr(
            'Friends can join from the multiplayer list using “Terracotta LAN”.',
          ),
          children: [
            _ActionTile(
              icon: Symbols.content_copy,
              title: tr('Copy room code'),
              subtitle: tr('Share this room code with your friends.'),
              onPressed: room.isEmpty ? null : () => _copy(room),
            ),
            _ActionTile(
              icon: Symbols.logout,
              title: tr('Close room'),
              subtitle: tr(
                'The room will be closed and everyone connected through it will be disconnected.',
              ),
              onPressed: _busy ? null : _reset,
              danger: true,
            ),
          ],
        ),
        if (_terracotta.members.isNotEmpty) ...[
          const SizedBox(height: 10),
          _MembersPanel(members: _terracotta.members, playerName: _playerName),
        ],
      ],
    );
  }

  Widget _guestProgressPanel(BuildContext context) {
    final difficulty = _terracotta.difficulty;
    return _ActionPanel(
      hint: tr('Connecting to the host. This can take a few seconds.'),
      children: [
        if (difficulty != null && difficulty != 'UNKNOWN')
          _difficultyTile(difficulty),
        _ActionTile(
          icon: Symbols.arrow_back,
          title: tr('Cancel'),
          subtitle: tr('Stop connecting and return to the room chooser.'),
          onPressed: _busy ? null : _reset,
        ),
      ],
    );
  }

  Widget _guestOkPanel(BuildContext context) {
    final url = _terracotta.url ?? '';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (url.isNotEmpty) ...[
          _CodeBox(
            label: tr('Direct address'),
            value: url,
            onCopy: () => _copy(url),
          ),
          const SizedBox(height: 10),
        ],
        _ActionPanel(
          hint: tr(
            'Friends can join from the multiplayer list using “Terracotta LAN”.',
          ),
          children: [
            if (url.isNotEmpty)
              _ActionTile(
                icon: Symbols.content_copy,
                title: tr('Copy direct address'),
                subtitle: tr(
                  'Share this address if “Terracotta LAN” does not appear.',
                ),
                onPressed: () => _copy(url),
              ),
            _ActionTile(
              icon: Symbols.logout,
              title: tr('Leave room'),
              subtitle: tr(
                'Disconnect from the room and return to the room chooser.',
              ),
              onPressed: _busy ? null : _reset,
              danger: true,
            ),
          ],
        ),
        if (_terracotta.members.isNotEmpty) ...[
          const SizedBox(height: 10),
          _MembersPanel(members: _terracotta.members, playerName: _playerName),
        ],
      ],
    );
  }

  Widget _exceptionPanel(BuildContext context) {
    return _ActionPanel(
      hint: tr('The connection failed. You can return and try again.'),
      children: [
        _ActionTile(
          icon: Symbols.arrow_back,
          title: tr('Back'),
          subtitle: tr('Return to the room chooser.'),
          onPressed: _busy ? null : _reset,
        ),
      ],
    );
  }

  Widget _difficultyTile(String difficulty) {
    final tough = difficulty == 'MEDIUM' || difficulty == 'TOUGH';
    return _ActionTile(
      icon: tough ? Symbols.warning : Symbols.info,
      tint: tough ? Colors.orange.normal : Colors.green.normal,
      title: tr('NAT difficulty: {difficulty}', {
        'difficulty': _localizedDifficulty(difficulty),
      }),
      subtitle: tr(
        'Estimated from both sides’ NAT type. A higher difficulty may take longer to connect.',
      ),
      isStatic: true,
    );
  }

  Widget _advancedPanel(BuildContext context) {
    final theme = FluentTheme.of(context);
    final manager = _terracotta;
    final version = manager.version;
    return Expander(
      initiallyExpanded: false,
      header: Text(tr('Advanced')),
      content: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(tr('Public relay nodes'), style: theme.typography.bodyStrong),
          const SizedBox(height: 2),
          Text(
            tr(
              'Optional. One EasyTier public node per line; built-in nodes are always used.',
            ),
            style: theme.typography.caption?.copyWith(
              color: theme.resources.textFillColorSecondary,
            ),
          ),
          const SizedBox(height: 8),
          TextBox(
            controller: _nodes,
            maxLines: 4,
            placeholder: 'tcp://public.easytier.top:11010',
            onChanged: (_) => _scheduleConfigSave(),
          ),
          const SizedBox(height: 16),
          Text(tr('EasyTier core'), style: theme.typography.bodyStrong),
          const SizedBox(height: 6),
          Row(
            children: [
              Expanded(
                child: SelectableText(
                  manager.binaryPath ?? tr('Not configured'),
                  maxLines: 1,
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
              ),
              Button(
                onPressed: _pickBinary,
                child: Text(tr('Choose executable')),
              ),
            ],
          ),
          if (version != null) ...[
            const SizedBox(height: 14),
            Text(
              tr(
                'Scaffolding protocol · EasyTier {version} · PCL-CE (Apache-2.0)',
                {'version': version},
              ),
              style: theme.typography.caption?.copyWith(
                fontSize: 10.5,
                color: theme.resources.textFillColorTertiary,
              ),
            ),
          ],
        ],
      ),
    );
  }
}

class _StatusPill extends StatelessWidget {
  const _StatusPill({required this.manager});

  final TerracottaManager manager;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final (label, color, icon) = _resolve(theme);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 4),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: color.withValues(alpha: 0.3)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 13, color: color),
          const SizedBox(width: 5),
          Text(
            label,
            style: TextStyle(
              fontSize: 11,
              fontWeight: FontWeight.w600,
              color: color,
            ),
          ),
        ],
      ),
    );
  }

  (String, Color, IconData) _resolve(FluentThemeData theme) {
    if (manager.downloading) {
      return (tr('Downloading…'), theme.accentColor.normal, Symbols.download);
    }
    if (!manager.installed) {
      return (
        tr('Not installed'),
        theme.resources.textFillColorSecondary,
        Symbols.download,
      );
    }
    return switch (manager.state) {
      'host-ok' || 'guest-ok' => (
        tr('Connected'),
        Colors.green.normal,
        Symbols.check_circle,
      ),
      'host-scanning' => (tr('Scanning…'), Colors.orange.normal, Symbols.radar),
      'host-starting' => (tr('Starting…'), Colors.orange.normal, Symbols.sync),
      'guest-connecting' || 'guest-starting' => (
        tr('Connecting…'),
        Colors.orange.normal,
        Symbols.sync,
      ),
      'exception' => (tr('Error'), Colors.red.normal, Symbols.error),
      _ => (tr('Ready'), theme.accentColor.normal, Symbols.lan),
    };
  }
}

class _StatusCard extends StatelessWidget {
  const _StatusCard({
    required this.summary,
    required this.playerName,
    required this.runningInstance,
    this.onOpenAccounts,
  });

  final _StatusSummary summary;
  final String? playerName;
  final InstanceVm? runningInstance;
  final VoidCallback? onOpenAccounts;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final color = summary.color;
    return Container(
      padding: const EdgeInsets.fromLTRB(18, 16, 18, 14),
      decoration: BoxDecoration(
        color: theme.cardColor,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: color.withValues(alpha: 0.28)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Container(
                width: 44,
                height: 44,
                decoration: BoxDecoration(
                  color: color.withValues(alpha: 0.12),
                  shape: BoxShape.circle,
                ),
                child: Icon(summary.icon, size: 23, color: color),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      summary.title,
                      style: theme.typography.bodyStrong?.copyWith(
                        fontSize: 15,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: 3),
                    Text(
                      summary.description,
                      style: theme.typography.caption?.copyWith(
                        height: 1.35,
                        color: theme.resources.textFillColorSecondary,
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 14),
          ProgressBar(
            value: summary.progress,
            activeColor: color,
            strokeWidth: 3,
          ),
          const SizedBox(height: 12),
          Wrap(
            spacing: 10,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              _MetaChip(
                icon: Symbols.person,
                label: playerName ?? tr('No account'),
                tint: playerName == null ? Colors.red.normal : null,
              ),
              _MetaChip(
                icon: Symbols.computer,
                label: runningInstance == null
                    ? tr('Minecraft is not running')
                    : tr('Minecraft is running: {name}', {
                        'name': runningInstance!.name,
                      }),
                tint: runningInstance == null ? null : Colors.green.normal,
              ),
              if (onOpenAccounts != null)
                HyperlinkButton(
                  onPressed: onOpenAccounts!,
                  child: Text(
                    playerName == null
                        ? tr('Add account')
                        : tr('Switch account'),
                    style: const TextStyle(fontSize: 11.5),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}

class _MetaChip extends StatelessWidget {
  const _MetaChip({required this.icon, required this.label, this.tint});

  final IconData icon;
  final String label;
  final Color? tint;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final color = tint ?? theme.resources.textFillColorSecondary;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(icon, size: 14, color: color),
        const SizedBox(width: 4),
        Text(label, style: TextStyle(fontSize: 11.5, color: color)),
      ],
    );
  }
}

class _ActionPanel extends StatelessWidget {
  const _ActionPanel({required this.children, this.hint});

  final List<Widget> children;
  final String? hint;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return _Panel(
      padding: const EdgeInsets.all(8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (hint != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 6, 10, 6),
              child: Text(
                hint!,
                style: theme.typography.caption?.copyWith(
                  height: 1.35,
                  color: theme.resources.textFillColorSecondary,
                ),
              ),
            ),
          for (var index = 0; index < children.length; index++) ...[
            if (index > 0) const Divider(size: 6),
            children[index],
          ],
        ],
      ),
    );
  }
}

class _ActionTile extends StatelessWidget {
  const _ActionTile({
    required this.icon,
    required this.title,
    required this.subtitle,
    this.onPressed,
    this.tint,
    this.danger = false,
    this.busy = false,
    this.isStatic = false,
  });

  final IconData icon;
  final String title;
  final String subtitle;
  final VoidCallback? onPressed;
  final Color? tint;
  final bool danger;
  final bool busy;
  final bool isStatic;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final enabled = isStatic || onPressed != null;
    final color = danger
        ? Colors.red.normal
        : (tint ?? theme.accentColor.normal);
    final titleColor = enabled
        ? theme.resources.textFillColorPrimary
        : theme.resources.textFillColorTertiary;
    final subtitleColor = enabled
        ? theme.resources.textFillColorSecondary
        : theme.resources.textFillColorTertiary;

    return HoverButton(
      onPressed: enabled ? onPressed : null,
      builder: (context, states) {
        final hovered = enabled && onPressed != null && states.isHovered;
        return AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          curve: Curves.easeOutCubic,
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 9),
          decoration: BoxDecoration(
            color: hovered
                ? theme.resources.subtleFillColorSecondary
                : Colors.transparent,
            borderRadius: BorderRadius.circular(5),
          ),
          child: Row(
            children: [
              Container(
                width: 38,
                height: 38,
                decoration: BoxDecoration(
                  color: color.withValues(alpha: enabled ? 0.12 : 0.06),
                  borderRadius: BorderRadius.circular(9),
                ),
                child: Icon(
                  icon,
                  size: 19,
                  color: enabled
                      ? color
                      : theme.resources.textFillColorTertiary,
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                        color: titleColor,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      subtitle,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 11.5,
                        height: 1.3,
                        color: subtitleColor,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 8),
              if (busy)
                const SizedBox(
                  width: 16,
                  height: 16,
                  child: ProgressRing(strokeWidth: 2),
                )
              else if (onPressed != null)
                Icon(Symbols.chevron_right, size: 18, color: subtitleColor)
              else
                const SizedBox.shrink(),
            ],
          ),
        );
      },
    );
  }
}

class _CodeBox extends StatelessWidget {
  const _CodeBox({required this.label, required this.value, this.onCopy});

  final String label;
  final String value;
  final VoidCallback? onCopy;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Container(
      padding: const EdgeInsets.fromLTRB(16, 10, 10, 10),
      decoration: BoxDecoration(
        color: theme.resources.subtleFillColorSecondary,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(
          color: theme.accentColor.normal.withValues(alpha: 0.35),
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Text(
                label,
                style: theme.typography.caption?.copyWith(
                  fontWeight: FontWeight.w600,
                  color: theme.resources.textFillColorSecondary,
                ),
              ),
              const Spacer(),
              if (onCopy != null)
                Tooltip(
                  message: tr('Copy'),
                  child: IconButton(
                    onPressed: onCopy,
                    icon: const Icon(Symbols.content_copy, size: 16),
                  ),
                ),
            ],
          ),
          const SizedBox(height: 2),
          SelectableText(
            value,
            style: const TextStyle(
              fontFamily: 'monospace',
              fontSize: 21,
              fontWeight: FontWeight.w600,
              letterSpacing: 1.4,
            ),
          ),
        ],
      ),
    );
  }
}

class _MembersPanel extends StatelessWidget {
  const _MembersPanel({required this.members, this.playerName});

  final List<rt.TerracottaMemberInfo> members;
  final String? playerName;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return _Panel(
      padding: const EdgeInsets.fromLTRB(12, 12, 12, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4),
            child: Row(
              children: [
                Text(
                  tr('Room members'),
                  style: theme.typography.bodyStrong?.copyWith(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const Spacer(),
                Text(
                  '${members.length}',
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(height: 6),
          for (var index = 0; index < members.length; index++) ...[
            if (index > 0) const Divider(size: 4),
            _MemberRow(
              member: members[index],
              isYou: members[index].name == playerName,
            ),
          ],
        ],
      ),
    );
  }
}

class _MemberRow extends StatelessWidget {
  const _MemberRow({required this.member, required this.isYou});

  final rt.TerracottaMemberInfo member;
  final bool isYou;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final isHost = member.kind == 'HOST';
    final name = member.name.isEmpty ? tr('Unknown player') : member.name;
    final initial = name.isEmpty ? '?' : name.substring(0, 1).toUpperCase();
    final tint = isHost
        ? theme.accentColor.normal
        : theme.resources.textFillColorSecondary;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 5),
      child: Row(
        children: [
          Container(
            width: 30,
            height: 30,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: tint.withValues(alpha: 0.14),
              shape: BoxShape.circle,
            ),
            child: Text(
              initial,
              style: TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.w600,
                color: tint,
              ),
            ),
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w500,
                  ),
                ),
                if (member.vendor.isNotEmpty) ...[
                  const SizedBox(height: 1),
                  Text(
                    member.vendor,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: theme.typography.caption?.copyWith(
                      fontSize: 10,
                      color: theme.resources.textFillColorTertiary,
                    ),
                  ),
                ],
              ],
            ),
          ),
          const SizedBox(width: 8),
          _RoleTag(label: tr(isHost ? 'Host' : 'Guest'), tint: tint),
          if (isYou) ...[
            const SizedBox(width: 4),
            _RoleTag(label: tr('You'), tint: Colors.green.normal),
          ],
        ],
      ),
    );
  }
}

class _RoleTag extends StatelessWidget {
  const _RoleTag({required this.label, required this.tint});

  final String label;
  final Color tint;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
      decoration: BoxDecoration(
        color: tint.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(10),
      ),
      child: Text(
        label,
        style: TextStyle(
          fontSize: 9.5,
          fontWeight: FontWeight.w600,
          color: tint,
        ),
      ),
    );
  }
}

class _Panel extends StatelessWidget {
  const _Panel({required this.child, this.padding = const EdgeInsets.all(16)});

  final Widget child;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Container(
      padding: padding,
      decoration: BoxDecoration(
        color: theme.cardColor,
        borderRadius: BorderRadius.circular(8),
      ),
      child: child,
    );
  }
}

String _localizedDifficulty(String value) {
  return switch (value) {
    'EASIEST' => tr('Easiest'),
    'SIMPLE' => tr('Simple'),
    'MEDIUM' => tr('Medium'),
    'TOUGH' => tr('Tough'),
    _ => value,
  };
}
