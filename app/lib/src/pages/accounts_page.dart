import 'package:flutter/services.dart';
import 'package:material_3_expressive/material_3_expressive.dart';
import 'package:material_ui/material_ui.dart';
import 'package:material_symbols_icons/symbols.dart';
import 'package:url_launcher/url_launcher.dart';

import '../controller.dart';
import '../model.dart';
import '../rust/api/types.dart' as rt;
import '../ui/widgets.dart';

class AccountsPage extends StatelessWidget {
  const AccountsPage({super.key, required this.controller});

  final AppController controller;

  Future<void> _offline(BuildContext context) async {
    final name = TextEditingController();
    final result = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        icon: const Icon(Symbols.person_add),
        title: const Text('添加离线账户'),
        content: SizedBox(
          width: 360,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                controller: name,
                autofocus: true,
                maxLength: 16,
                decoration: const InputDecoration(
                  labelText: '用户名',
                  hintText: 'Steve',
                  border: OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 8),
              Text(
                '离线账户无需密码，仅适用于离线服务器与单人游戏。',
                style: Theme.of(context).textTheme.bodySmall,
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('取消'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(name.text.trim()),
            child: const Text('添加'),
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
        barrierDismissible: true,
        builder: (context) => _MicrosoftDialog(
          controller: controller,
          info: info,
        ),
      );
    } catch (exception) {
      if (context.mounted) {
        showToast(context, exception.toString(), error: true);
      }
    }
  }

  Future<void> _yggdrasil(BuildContext context) async {
    final root = TextEditingController(text: 'https://authserver.example.com');
    final username = TextEditingController();
    final password = TextEditingController();
    final submitted = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        icon: const Icon(Symbols.dns),
        title: const Text('外置登录'),
        content: SizedBox(
          width: 420,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                controller: root,
                decoration: const InputDecoration(
                  labelText: '认证服务器地址',
                  border: OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 14),
              TextField(
                controller: username,
                decoration: const InputDecoration(
                  labelText: '用户名 / 邮箱',
                  border: OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 14),
              TextField(
                controller: password,
                obscureText: true,
                decoration: const InputDecoration(
                  labelText: '密码',
                  border: OutlineInputBorder(),
                ),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('取消'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('登录'),
          ),
        ],
      ),
    );
    if (submitted == true && context.mounted) {
      await controller.addYggdrasil(
        root.text.trim(),
        username.text.trim(),
        password.text,
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final accounts = controller.accounts;
    return CustomScrollView(
      slivers: [
        SliverPadding(
          padding: kPagePadding,
          sliver: SliverToBoxAdapter(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 980),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    PageHeader(
                      title: '账户',
                      subtitle: '管理 Microsoft、外置登录与离线账户',
                      trailing: [
                        MenuAnchor(
                          builder: (context, menu, child) => FilledButton.icon(
                            onPressed: () =>
                                menu.isOpen ? menu.close() : menu.open(),
                            icon: const Icon(Symbols.add),
                            label: const Text('添加账户'),
                          ),
                          menuChildren: [
                            MenuItemButton(
                              leadingIcon: const Icon(Symbols.window),
                              onPressed: () => _microsoft(context),
                              child: const Text('Microsoft 账户'),
                            ),
                            MenuItemButton(
                              leadingIcon: const Icon(Symbols.dns),
                              onPressed: () => _yggdrasil(context),
                              child: const Text('外置登录'),
                            ),
                            MenuItemButton(
                              leadingIcon: const Icon(Symbols.person),
                              onPressed: () => _offline(context),
                              child: const Text('离线账户'),
                            ),
                          ],
                        ),
                      ],
                    ),
                    if (accounts.isEmpty)
                      SizedBox(
                        height: 420,
                        child: EmptyState(
                          icon: Symbols.person_add,
                          title: '还没有账户',
                          message: '添加 Microsoft 账户以使用正版皮肤与服务器，或创建离线账户。',
                          action: FilledButton.icon(
                            onPressed: () => _microsoft(context),
                            icon: const Icon(Symbols.window),
                            label: const Text('使用 Microsoft 登录'),
                          ),
                        ),
                      )
                    else
                      ...accounts.map(
                        (account) => _AccountCard(
                          account: account,
                          controller: controller,
                        ),
                      ),
                    const SizedBox(height: 32),
                    Container(
                      padding: const EdgeInsets.all(20),
                      decoration: BoxDecoration(
                        color: colors.surfaceContainerLow,
                        borderRadius: BorderRadius.circular(20),
                      ),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Icon(Symbols.shield, color: colors.primary),
                          const SizedBox(width: 14),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  '令牌安全',
                                  style: Theme.of(context).textTheme.titleSmall
                                      ?.copyWith(fontWeight: FontWeight.w700),
                                ),
                                const SizedBox(height: 4),
                                Text(
                                  'Qelvo 将令牌保存在本地配置目录，并设置仅当前用户可读。请不要把账户文件分享给他人。',
                                  style: TextStyle(
                                    color: colors.onSurfaceVariant,
                                    height: 1.5,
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
            ),
          ),
        ),
      ],
    );
  }
}

class _AccountCard extends StatelessWidget {
  const _AccountCard({required this.account, required this.controller});

  final AccountVm account;
  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final colors = M3ETheme.of(context).colorScheme;
    final uuid = account.uuid.replaceAll('-', '');
    final skin = account.skinUrl ??
        (uuid.length == 32
            ? 'https://crafatar.com/avatars/$uuid?size=96&overlay'
            : null);
    return Card(
      elevation: 0,
      color: account.active
          ? Color.alphaBlend(
              colors.primary.withValues(alpha: 0.08),
              colors.surfaceContainerLow,
            )
          : colors.surfaceContainerLow,
      margin: const EdgeInsets.only(bottom: 12),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(20),
        side: BorderSide(
          color: account.active ? colors.primary : Colors.transparent,
          width: 1.5,
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Row(
          children: [
            Container(
              width: 56,
              height: 56,
              decoration: BoxDecoration(
                color: colors.secondaryContainer,
                borderRadius: BorderRadius.circular(16),
              ),
              clipBehavior: Clip.antiAlias,
              child: skin == null
                  ? Icon(Symbols.person, color: colors.onSecondaryContainer)
                  : Image.network(
                      skin,
                      fit: BoxFit.cover,
                      errorBuilder: (_, __, ___) => Icon(
                        Symbols.person,
                        color: colors.onSecondaryContainer,
                      ),
                    ),
            ),
            const SizedBox(width: 16),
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
                          style: Theme.of(context).textTheme.titleMedium
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                      ),
                      if (account.active) ...[
                        const SizedBox(width: 8),
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 2,
                          ),
                          decoration: BoxDecoration(
                            color: colors.primary,
                            borderRadius: BorderRadius.circular(999),
                          ),
                          child: Text(
                            '当前',
                            style: TextStyle(
                              color: colors.onPrimary,
                              fontSize: 10,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                  const SizedBox(height: 3),
                  Text(
                    '${account.kindLabel} · ${account.uuid}',
                    style: TextStyle(
                      color: colors.onSurfaceVariant,
                      fontSize: 12,
                    ),
                  ),
                ],
              ),
            ),
            if (account.kind != 'offline')
              IconButton(
                tooltip: '刷新登录令牌',
                onPressed: () => controller.refreshAccount(account.id),
                icon: const Icon(Symbols.sync),
              ),
            if (!account.active)
              FilledButton.tonal(
                onPressed: () => controller.setActiveAccount(account.id),
                child: const Text('设为当前'),
              ),
            const SizedBox(width: 8),
            IconButton(
              tooltip: '移除账户',
              onPressed: () async {
                final confirmed = await confirmDialog(
                  context,
                  title: '移除 ${account.name}？',
                  message: '本地保存的登录令牌会被删除。',
                  destructive: true,
                  confirmLabel: '移除',
                );
                if (confirmed) {
                  await controller.removeAccount(account.id);
                }
              },
              icon: const Icon(Symbols.logout),
            ),
          ],
        ),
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
    final colors = M3ETheme.of(context).colorScheme;
    return AlertDialog(
      icon: const Icon(Symbols.window),
      title: const Text('使用 Microsoft 登录'),
      content: SizedBox(
        width: 460,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              '1. 打开下面的链接\n2. 输入设备代码并完成登录\n3. 返回 Qelvo，账户会自动添加',
              style: TextStyle(color: colors.onSurfaceVariant, height: 1.6),
            ),
            const SizedBox(height: 18),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(20),
              decoration: BoxDecoration(
                color: colors.primaryContainer,
                borderRadius: BorderRadius.circular(18),
              ),
              child: Column(
                children: [
                  Text(
                    widget.info.userCode,
                    textAlign: TextAlign.center,
                    style: Theme.of(context).textTheme.headlineMedium?.copyWith(
                      fontWeight: FontWeight.w800,
                      letterSpacing: 6,
                      color: colors.onPrimaryContainer,
                    ),
                  ),
                  const SizedBox(height: 6),
                  SelectableText(
                    widget.info.verificationUri,
                    style: TextStyle(
                      color: colors.onPrimaryContainer,
                      fontSize: 12,
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(height: 16),
            Row(
              children: [
                Expanded(
                  child: FilledButton.icon(
                    onPressed: _open,
                    icon: const Icon(Symbols.open_in_new),
                    label: Text(_opened ? '重新打开页面' : '打开登录页面'),
                  ),
                ),
                const SizedBox(width: 10),
                OutlinedButton.icon(
                  onPressed: () async {
                    await Clipboard.setData(
                      ClipboardData(text: widget.info.userCode),
                    );
                    if (context.mounted) {
                      showToast(context, '设备代码已复制');
                    }
                  },
                  icon: const Icon(Symbols.content_copy),
                  label: const Text('复制代码'),
                ),
              ],
            ),
            const SizedBox(height: 16),
            Row(
              children: [
                const SizedBox(
                  width: 16,
                  height: 16,
                  child: CircularProgressIndicator(strokeWidth: 2),
                ),
                const SizedBox(width: 10),
                Text(
                  '等待授权 · ${_remaining > 0 ? '$_remaining 秒' : '已过期'}',
                  style: TextStyle(color: colors.onSurfaceVariant),
                ),
              ],
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('关闭'),
        ),
      ],
    );
  }
}
