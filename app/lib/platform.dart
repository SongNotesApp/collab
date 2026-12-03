import 'package:flutter/services.dart';

/// What the app asks of Android (MainActivity and TalkService): permissions, notifications, the
/// talkback foreground service, the clipboard-free share sheet and the link the app was opened
/// with. Each call is a no-op where there is no Android side (widget tests, Linux).
abstract class Platform {
  Future<void> askPermissions();
  Future<void> notify(int id, String title, String body);
  Future<void> talkService(String? text);
  Future<void> share(String text);
  Future<String?> initialLink();
  void onLink(void Function(String link) f);
}

class AndroidPlatform implements Platform {
  static const _ch = MethodChannel('songnotes/collab');
  void Function(String)? _onLink;

  AndroidPlatform() {
    _ch.setMethodCallHandler((call) async {
      if (call.method == 'link' && call.arguments is String) {
        _onLink?.call(call.arguments as String);
      }
      return null;
    });
  }

  Future<T?> _call<T>(String m, [Object? args]) async {
    try {
      return await _ch.invokeMethod<T>(m, args);
    } on MissingPluginException {
      return null;
    } on PlatformException catch (e) {
      // ignore: avoid_print
      print('CB platform: $m: ${e.message}');
      return null;
    }
  }

  @override
  Future<void> askPermissions() => _call('askPermissions');
  @override
  Future<void> notify(int id, String title, String body) => _call('notify', {'id': id, 'title': title, 'body': body});
  @override
  Future<void> talkService(String? text) => _call('talkService', {'text': text});
  @override
  Future<void> share(String text) => _call('share', {'text': text});
  @override
  Future<String?> initialLink() => _call<String>('initialLink');
  @override
  void onLink(void Function(String link) f) => _onLink = f;
}

/// For widget tests: records what was asked.
class FakePlatform implements Platform {
  final List<String> calls = [];
  void Function(String)? linkHandler;
  @override
  Future<void> askPermissions() async => calls.add('permissions');
  @override
  Future<void> notify(int id, String title, String body) async => calls.add('notify $title: $body');
  @override
  Future<void> talkService(String? text) async => calls.add('service ${text ?? 'off'}');
  @override
  Future<void> share(String text) async => calls.add('share $text');
  @override
  Future<String?> initialLink() async => null;
  @override
  void onLink(void Function(String link) f) => linkHandler = f;
}
