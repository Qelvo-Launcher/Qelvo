import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:qelvo/src/l10n.dart';
import 'package:qelvo/src/terracotta.dart';

void main() {
  test('Qelvo placeholder test', () {
    expect(1 + 1, 2);
  });

  test('Chinese translations fill placeholders', () {
    QelvoLocalizations.current = const QelvoLocalizations(Locale('zh'));
    expect(tr('Home'), '首页');
    expect(tr('{count} mods', {'count': 3}), '3 个 Mod');
    expect(tr('Terracotta multiplayer'), '陶瓦联机');
    expect(
      tr('Step 2 of 2 · Prerequisites for {name}', {'name': 'Sodium'}),
      '第 2 步 / 共 2 步 · Sodium 的前置',
    );
  });

  test('Terracotta relay nodes are normalized', () {
    expect(
      normalizePublicNodes('tcp://one:11010\n\ntcp://two:11010, tcp://three'),
      ['tcp://one:11010', 'tcp://two:11010', 'tcp://three'],
    );
  });

  test('English is used as the fallback locale', () {
    QelvoLocalizations.current = const QelvoLocalizations(Locale('en'));
    expect(tr('Home'), 'Home');
    expect(tr('{count} mods', {'count': 3}), '3 mods');
  });

  test('Rust task titles are localized', () {
    QelvoLocalizations.current = const QelvoLocalizations(Locale('zh'));
    expect(trTaskTitle('Installing Java 21'), '正在安装 Java 21');
    expect(trTaskTitle('Launching My World'), '正在启动「My World」');
  });
}
