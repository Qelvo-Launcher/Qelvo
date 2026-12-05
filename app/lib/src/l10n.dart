import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

/// Minimal localization layer. English is the default and the only language
/// shipped today. Add a new branch in each getter (or generate ARB files) to
/// introduce another locale without touching the UI code.
class QelvoLocalizations {
  const QelvoLocalizations(this.locale);

  final Locale locale;

  static const supportedLocales = <Locale>[Locale('en'), Locale('zh')];

  static QelvoLocalizations of(BuildContext context) {
    return Localizations.of<QelvoLocalizations>(context, QelvoLocalizations) ??
        const QelvoLocalizations(Locale('en'));
  }

  bool get _zh => locale.languageCode == 'zh';

  String get home => _zh ? '首页' : 'Home';
  String get versions => _zh ? '版本管理' : 'Versions';
  String get downloads => _zh ? '下载' : 'Downloads';
  String get tasks => _zh ? '任务' : 'Tasks';
  String get settings => _zh ? '设置' : 'Settings';
  String get accounts => _zh ? '账户' : 'Accounts';
  String get instanceSettings => _zh ? '实例设置' : 'Instance settings';
  String get about => _zh ? '关于' : 'About';
  String get installGame => _zh ? '安装游戏' : 'Install game';
  String get cancel => _zh ? '取消' : 'Cancel';
  String get close => _zh ? '关闭' : 'Close';
  String get retry => _zh ? '重试' : 'Retry';
}

class _QelvoLocalizationsDelegate
    extends LocalizationsDelegate<QelvoLocalizations> {
  const _QelvoLocalizationsDelegate();

  @override
  bool isSupported(Locale locale) =>
      locale.languageCode == 'en' || locale.languageCode == 'zh';

  @override
  Future<QelvoLocalizations> load(Locale locale) =>
      SynchronousFuture<QelvoLocalizations>(QelvoLocalizations(locale));

  @override
  bool shouldReload(_QelvoLocalizationsDelegate old) => false;
}

const qelvoLocalizationsDelegate = _QelvoLocalizationsDelegate();
