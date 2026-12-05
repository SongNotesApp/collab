import 'dart:io' as io;

import 'package:flutter/semantics.dart';
import 'package:flutter/widgets.dart';
import 'package:collab_app/app.dart';
import 'package:collab_app/backend.dart';
import 'package:collab_app/platform.dart';
import 'package:collab_app/src/rust/api.dart' as api;
import 'package:collab_app/src/rust/frb_generated.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show ExternalLibrary;
import 'package:path_provider/path_provider.dart';

// Build-time settings (`--dart-define`), for the emulator check and for trying things; a phone
// build needs none of them.
const _mic = String.fromEnvironment('COLLAB_MIC', defaultValue: 'default');
const _listen = String.fromEnvironment('COLLAB_LISTEN');
const _linkAddrs = String.fromEnvironment('COLLAB_LINK_ADDRS');
const _presence = String.fromEnvironment('COLLAB_PRESENCE');
const _name = String.fromEnvironment('COLLAB_NAME');
const _discovery = bool.fromEnvironment('COLLAB_DISCOVERY', defaultValue: true);
const _semantics = bool.fromEnvironment('COLLAB_SEMANTICS');

List<String> _list(String s) => s.split(',').where((x) => x.isNotEmpty).toList();

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  // the emulator check reads the screen through the accessibility tree
  if (_semantics) SemanticsBinding.instance.ensureSemantics();
  // iOS links the Rust library into the app itself (-force_load in the pod), so its symbols are in the process; the default loader
  // looks for a dynamic framework that does not exist and the app would stop at start.
  await RustLib.init(externalLibrary: io.Platform.isIOS ? ExternalLibrary.process(iKnowHowToUseIt: true) : null);
  final platform = AndroidPlatform();
  // the mic permission comes before the engine opens the mic
  await platform.askPermissions();
  final dir = await getApplicationSupportDirectory();
  try {
    final me = await api.start(
      opts: api.StartOptions(
        home: '${dir.path}/collab',
        name: _name,
        listen: _list(_listen),
        discovery: _discovery,
        linkAddrs: _list(_linkAddrs),
        presence: _presence,
        mic: _mic,
        output: _mic == 'echo' ? 'none' : 'default',
        log: true,
      ),
    );
    // ignore: avoid_print
    print('CB start: $me');
  } catch (e) {
    // ignore: avoid_print
    print('CB start failed: $e');
  }
  runApp(CollabApp(backend: RustBackend(), platform: platform));
}
