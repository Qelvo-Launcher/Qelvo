import 'dart:convert';
import 'dart:io';

import 'package:fluent_ui/fluent_ui.dart';
import 'package:flutter/services.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:url_launcher/url_launcher.dart';

import '../controller.dart';
import '../l10n.dart';
import '../model.dart';
import '../rust/api/types.dart' as rt;
import '../ui/brand_icons.dart';
import '../ui/widgets.dart';

class AccountsPage extends StatelessWidget {
  const AccountsPage({super.key, required this.controller});

  final AppController controller;

  Future<void> _offline(BuildContext context) async {
    final name = TextEditingController();
    final result = await showDialog<String>(
      context: context,
      builder: (context) => ContentDialog(
        constraints: dialogConstraints(context, maxWidth: 420),
        title: Text(tr('Add offline account')),
        content: SizedBox(
          width: double.infinity,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              TextBox(
                controller: name,
                autofocus: true,
                maxLength: 16,
                placeholder: tr('Username, e.g. Steve'),
              ),
              const SizedBox(height: 8),
              Text(
                tr(
                  'Offline accounts need no password and work on offline servers and singleplayer.',
                ),
                style: FluentTheme.of(context).typography.caption,
              ),
            ],
          ),
        ),
        actions: [
          Button(
            onPressed: () => Navigator.pop(context),
            child: Text(tr('Cancel')),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, name.text.trim()),
            child: Text(tr('Add')),
          ),
        ],
      ),
    );
    if (result != null && result.isNotEmpty && context.mounted) {
      await controller.addOfflineAccount(result);
    }
  }

  Future<void> _microsoft(BuildContext context) async {
    try {
      final info = await controller.startMicrosoftLogin();
      if (!context.mounted) return;
      await showDialog<void>(
        context: context,
        builder: (context) =>
            _MicrosoftDialog(controller: controller, info: info),
      );
    } catch (exception) {
      if (context.mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  Future<void> _yggdrasil(BuildContext context) async {
    await showDialog<void>(
      context: context,
      builder: (context) => _YggdrasilDialog(controller: controller),
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final accounts = controller.accounts;
    return ScaffoldPage(
      padding: kPagePadding,
      content: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(bottom: 12),
            child: Row(
              children: [
                Text(
                  tr('{count} accounts', {'count': accounts.length}),
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
                const Spacer(),
                Button(
                  onPressed: () => _offline(context),
                  child: Text(tr('Offline account')),
                ),
                const SizedBox(width: 6),
                Button(
                  onPressed: () => _yggdrasil(context),
                  child: Text(tr('External login')),
                ),
                const SizedBox(width: 6),
                FilledButton(
                  onPressed: () => _microsoft(context),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const BrandIcon('microsoft', size: 14, radius: 2),
                      const SizedBox(width: 6),
                      Text(tr('Sign in with Microsoft')),
                    ],
                  ),
                ),
              ],
            ),
          ),
          Expanded(
            child: accounts.isEmpty
                ? EmptyState(
                    icon: Symbols.person_add,
                    title: tr('No accounts yet'),
                    message: tr(
                      'Add a Microsoft account for skins and online servers, or create an offline account.',
                    ),
                    action: FilledButton(
                      onPressed: () => _microsoft(context),
                      child: Text(tr('Sign in with Microsoft')),
                    ),
                  )
                : ListView.separated(
                    itemCount: accounts.length,
                    separatorBuilder: (_, __) => const SizedBox(height: 8),
                    itemBuilder: (context, index) => _AccountCard(
                      account: accounts[index],
                      controller: controller,
                    ),
                  ),
          ),
          const SizedBox(height: 8),
          Text(
            tr(
              'External login downloads and injects authlib-injector at launch.',
            ),
            style: theme.typography.caption?.copyWith(
              color: theme.resources.textFillColorTertiary,
            ),
          ),
        ],
      ),
    );
  }
}

class _YggdrasilDialog extends StatefulWidget {
  const _YggdrasilDialog({required this.controller});

  final AppController controller;

  @override
  State<_YggdrasilDialog> createState() => _YggdrasilDialogState();
}

class _YggdrasilDialogState extends State<_YggdrasilDialog> {
  final _endpoint = TextEditingController(
    text: 'https://authserver.example.com',
  );
  final _username = TextEditingController();
  final _password = TextEditingController();

  int _step = 1;
  bool _probing = false;
  bool _signingIn = false;
  String? _serverName;
  String? _error;
  String? _apiRoot;

  @override
  void dispose() {
    _endpoint.dispose();
    _username.dispose();
    _password.dispose();
    super.dispose();
  }

  String _normalize(String input) {
    var root = input.trim();
    if (root.isEmpty) return root;
    if (!root.startsWith('http://') && !root.startsWith('https://')) {
      root = 'https://$root';
    }
    while (root.endsWith('/')) {
      root = root.substring(0, root.length - 1);
    }
    return root;
  }

  List<String> _probeCandidates(String root) {
    final uri = Uri.tryParse(root);
    final path = (uri?.path ?? '').trim();
    if (path.isEmpty || path == '/') {
      return ['$root/api/yggdrasil', root];
    }
    return [root];
  }

  Future<void> _probe({bool skip = false}) async {
    final root = _normalize(_endpoint.text);
    if (root.isEmpty) {
      setState(() => _error = tr('Enter a server address'));
      return;
    }
    if (skip) {
      final uri = Uri.tryParse(root);
      final path = (uri?.path ?? '').trim();
      setState(() {
        _apiRoot = (path.isEmpty || path == '/') ? '$root/api/yggdrasil' : root;
        _serverName = null;
        _step = 2;
        _error = null;
      });
      return;
    }
    setState(() {
      _probing = true;
      _error = null;
    });
    final client = HttpClient()..connectionTimeout = const Duration(seconds: 8);
    String? lastError;
    try {
      for (final candidate in _probeCandidates(root)) {
        try {
          final request = await client.getUrl(Uri.parse(candidate));
          request.headers.set('Accept', 'application/json');
          final response = await request.close().timeout(
            const Duration(seconds: 8),
          );
          if (response.statusCode < 200 || response.statusCode >= 300) {
            lastError = 'HTTP ${response.statusCode} from $candidate';
            continue;
          }
          final body = await response.transform(utf8.decoder).join();
          final json = jsonDecode(body);
          String? name;
          if (json is Map) {
            final meta = json['meta'];
            if (meta is Map) {
              name = (meta['serverName'] ?? meta['implementationName'])
                  ?.toString();
            }
            name ??= json['serverName']?.toString();
          }
          if (!mounted) return;
          setState(() {
            _apiRoot = candidate;
            _serverName = name;
            _step = 2;
            _probing = false;
          });
          return;
        } catch (exception) {
          lastError = exception.toString();
        }
      }
      if (!mounted) return;
      setState(() {
        _probing = false;
        _error = tr('Could not read server metadata: {error}', {
          'error': lastError ?? tr('unknown error'),
        });
      });
    } finally {
      client.close(force: true);
    }
  }

  Future<void> _signIn() async {
    final root = _apiRoot ?? _normalize(_endpoint.text);
    final username = _username.text.trim();
    if (username.isEmpty || _password.text.isEmpty) {
      setState(() => _error = tr('Enter your username and password'));
      return;
    }
    setState(() {
      _signingIn = true;
      _error = null;
    });
    try {
      await widget.controller.addYggdrasil(root, username, _password.text);
      if (!mounted) return;
      Navigator.pop(context);
    } catch (exception) {
      if (!mounted) return;
      setState(() {
        _signingIn = false;
        _error = exception.toString();
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 520),
      title: Text(tr('External Login')),
      content: SizedBox(
        width: double.infinity,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              _step == 1
                  ? tr('Step 1 of 2 · Server address')
                  : tr('Step 2 of 2 · Account'),
              style: theme.typography.caption?.copyWith(
                color: theme.resources.textFillColorSecondary,
              ),
            ),
            const SizedBox(height: 12),
            if (_step == 1) ...[
              Text(tr('Authentication endpoint')),
              const SizedBox(height: 4),
              TextBox(
                controller: _endpoint,
                autofocus: true,
                enabled: !_probing,
                placeholder: 'https://littleskin.cn/api/yggdrasil',
                onSubmitted: (_) => _probe(),
              ),
              const SizedBox(height: 8),
              Text(
                tr(
                  'Qelvo will read the endpoint metadata to detect the server name.',
                ),
                style: theme.typography.caption?.copyWith(
                  color: theme.resources.textFillColorTertiary,
                ),
              ),
            ] else ...[
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 10,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: theme.resources.subtleFillColorSecondary,
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Row(
                  children: [
                    const Icon(Symbols.dns, size: 15),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            _serverName ?? tr('External authentication server'),
                            style: theme.typography.body?.copyWith(
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          Text(
                            _apiRoot ?? _normalize(_endpoint.text),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: theme.typography.caption?.copyWith(
                              color: theme.resources.textFillColorSecondary,
                            ),
                          ),
                        ],
                      ),
                    ),
                    Button(
                      onPressed: _signingIn
                          ? null
                          : () => setState(() {
                              _step = 1;
                              _error = null;
                            }),
                      child: Text(tr('Change')),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 12),
              Text(tr('Username or email')),
              const SizedBox(height: 4),
              TextBox(
                controller: _username,
                autofocus: true,
                enabled: !_signingIn,
              ),
              const SizedBox(height: 10),
              Text(tr('Password')),
              const SizedBox(height: 4),
              TextBox(
                controller: _password,
                obscureText: true,
                enabled: !_signingIn,
              ),
            ],
            if (_error != null) ...[
              const SizedBox(height: 10),
              Text(
                _error!,
                style: theme.typography.caption?.copyWith(
                  color: Colors.red.normal,
                ),
              ),
            ],
          ],
        ),
      ),
      actions: [
        Button(
          onPressed: _probing || _signingIn
              ? null
              : () => Navigator.pop(context),
          child: Text(tr('Cancel')),
        ),
        if (_step == 1) ...[
          Button(
            onPressed: _probing ? null : () => _probe(skip: true),
            child: Text(tr('Skip probe')),
          ),
          SizedBox(
            width: 92,
            height: 32,
            child: FilledButton(
              onPressed: _probing ? null : _probe,
              child: _probing
                  ? const SizedBox(
                      width: 12,
                      height: 12,
                      child: ProgressRing(strokeWidth: 2),
                    )
                  : Text(tr('Probe')),
            ),
          ),
        ] else
          SizedBox(
            width: 92,
            height: 32,
            child: FilledButton(
              onPressed: _signingIn ? null : _signIn,
              child: _signingIn
                  ? const SizedBox(
                      width: 12,
                      height: 12,
                      child: ProgressRing(strokeWidth: 2),
                    )
                  : Text(tr('Sign in')),
            ),
          ),
      ],
    );
  }
}

class _AccountCard extends StatefulWidget {
  const _AccountCard({required this.account, required this.controller});

  final AccountVm account;
  final AppController controller;

  @override
  State<_AccountCard> createState() => _AccountCardState();
}

class _AccountCardState extends State<_AccountCard> {
  final Set<String> _busy = {};

  Future<void> _run(String key, Future<void> Function() action) async {
    if (_busy.contains(key)) return;
    setState(() => _busy.add(key));
    try {
      await action();
    } catch (exception) {
      if (mounted) showToast(context, exception.toString(), error: true);
    } finally {
      if (mounted) setState(() => _busy.remove(key));
    }
  }

  @override
  Widget build(BuildContext context) {
    final account = widget.account;
    final controller = widget.controller;
    final theme = FluentTheme.of(context);
    final skin = playerHeadUrl(account);
    final cacheSize = (44 * MediaQuery.devicePixelRatioOf(context)).round();
    return Card(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      borderColor: account.active ? theme.accentColor.normal : null,
      child: Row(
        children: [
          ClipRRect(
            borderRadius: BorderRadius.circular(5),
            child: SizedBox(
              width: 44,
              height: 44,
              child: skin == null
                  ? ColoredBox(
                      color: theme.resources.subtleFillColorSecondary,
                      child: Icon(
                        Symbols.person,
                        size: 24,
                        color: theme.resources.textFillColorSecondary,
                      ),
                    )
                  : Image.network(
                      skin,
                      fit: BoxFit.cover,
                      cacheWidth: cacheSize,
                      cacheHeight: cacheSize,
                      errorBuilder: (_, __, ___) => ColoredBox(
                        color: theme.resources.subtleFillColorSecondary,
                        child: Icon(
                          Symbols.person,
                          size: 24,
                          color: theme.resources.textFillColorSecondary,
                        ),
                      ),
                    ),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Flexible(
                      child: Text(
                        account.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: theme.typography.bodyStrong?.copyWith(
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    if (account.active) ...[
                      const SizedBox(width: 8),
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 1,
                        ),
                        decoration: BoxDecoration(
                          color: theme.accentColor.normal,
                          borderRadius: BorderRadius.circular(3),
                        ),
                        child: Text(
                          tr('Current'),
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 9.5,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                    ],
                  ],
                ),
                const SizedBox(height: 2),
                Row(
                  children: [
                    Text(
                      account.kindLabel,
                      style: theme.typography.caption?.copyWith(
                        fontSize: 11,
                        color: theme.resources.textFillColorSecondary,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          if (!account.active)
            Button(
              onPressed: _busy.isNotEmpty
                  ? null
                  : () => _run(
                      'active',
                      () => controller.setActiveAccount(account.id),
                    ),
              child: Text(tr('Use this account')),
            ),
          if (account.kind != 'offline')
            IconButton(
              onPressed: _busy.isNotEmpty
                  ? null
                  : () => _run(
                      'refresh',
                      () => controller.refreshAccount(account.id),
                    ),
              icon: _busy.contains('refresh')
                  ? const SizedBox(
                      width: 14,
                      height: 14,
                      child: ProgressRing(strokeWidth: 2),
                    )
                  : const Icon(Symbols.sync, size: 16),
            ),
          IconButton(
            onPressed: _busy.isNotEmpty
                ? null
                : () async {
                    final confirmed = await confirmDialog(
                      context,
                      title: tr('Remove account'),
                      message: tr(
                        'The locally stored login token will be deleted.',
                      ),
                      confirmLabel: tr('Remove'),
                      destructive: true,
                    );
                    if (confirmed) {
                      await _run(
                        'remove',
                        () => controller.removeAccount(account.id),
                      );
                    }
                  },
            icon: const Icon(Symbols.delete_outline, size: 16),
          ),
        ],
      ),
    );
  }
}

class _MicrosoftDialog extends StatefulWidget {
  const _MicrosoftDialog({required this.controller, required this.info});

  final AppController controller;
  final rt.DeviceCodeInfo info;

  @override
  State<_MicrosoftDialog> createState() => _MicrosoftDialogState();
}

class _MicrosoftDialogState extends State<_MicrosoftDialog> {
  late int _remaining = widget.info.expiresIn;
  late final int _initialAccounts = widget.controller.accounts.length;
  bool _opened = false;

  @override
  void initState() {
    super.initState();
    _tick();
  }

  Future<void> _tick() async {
    while (mounted && _remaining > 0) {
      await Future<void>.delayed(const Duration(seconds: 1));
      if (!mounted) return;
      setState(() => _remaining--);
      if (widget.controller.accounts.length > _initialAccounts) {
        if (mounted) Navigator.of(context).pop();
        return;
      }
    }
  }

  Future<void> _open() async {
    final uri = Uri.tryParse(widget.info.verificationUriComplete);
    if (uri != null) {
      await launchUrl(uri, mode: LaunchMode.externalApplication);
      setState(() => _opened = true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return ContentDialog(
      constraints: dialogConstraints(context, maxWidth: 520),
      title: Text(tr('Sign in with Microsoft')),
      content: SizedBox(
        width: double.infinity,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              tr(
                '1. Open the link below\n2. Enter the device code and sign in\n3. Return to Qelvo; the account is added automatically',
              ),
              style: theme.typography.caption?.copyWith(
                color: theme.resources.textFillColorSecondary,
                height: 1.6,
              ),
            ),
            const SizedBox(height: 16),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(18),
              decoration: BoxDecoration(
                color: theme.resources.subtleFillColorSecondary,
                borderRadius: BorderRadius.circular(4),
              ),
              child: Column(
                children: [
                  SelectableText(
                    widget.info.userCode,
                    style: theme.typography.title?.copyWith(
                      fontWeight: FontWeight.w700,
                      letterSpacing: 5,
                    ),
                  ),
                  const SizedBox(height: 4),
                  SelectableText(
                    widget.info.verificationUri,
                    style: theme.typography.caption?.copyWith(
                      color: theme.resources.textFillColorSecondary,
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(height: 14),
            Row(
              children: [
                FilledButton(
                  onPressed: _open,
                  child: Text(
                    _opened ? tr('Reopen page') : tr('Open sign-in page'),
                  ),
                ),
                const SizedBox(width: 8),
                Button(
                  onPressed: () async {
                    await Clipboard.setData(
                      ClipboardData(text: widget.info.userCode),
                    );
                    if (context.mounted) {
                      showToast(context, tr('Device code copied'));
                    }
                  },
                  child: Text(tr('Copy code')),
                ),
              ],
            ),
            const SizedBox(height: 14),
            Row(
              children: [
                const SizedBox(
                  width: 14,
                  height: 14,
                  child: ProgressRing(strokeWidth: 2),
                ),
                const SizedBox(width: 8),
                Text(
                  tr('Waiting for authorization · {time}', {
                    'time': _remaining > 0 ? '$_remaining s' : tr('expired'),
                  }),
                  style: theme.typography.caption?.copyWith(
                    color: theme.resources.textFillColorSecondary,
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
      actions: [
        Button(
          onPressed: () => Navigator.pop(context),
          child: Text(tr('Close')),
        ),
      ],
    );
  }
}
