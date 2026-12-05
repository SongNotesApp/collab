import 'dart:io';

import 'package:integration_test/integration_test_driver_extended.dart';

/// Driver for integration_test/store_shots_test.dart: writes each screenshot the test takes to $SHOTS_OUT/NAME.png.
Future<void> main() async {
  final out = Platform.environment['SHOTS_OUT'] ?? 'store-shots-out';
  await integrationDriver(
    onScreenshot: (name, bytes, [args]) async {
      final f = File('$out/$name.png');
      await f.create(recursive: true);
      await f.writeAsBytes(bytes);
      return true;
    },
  );
}
