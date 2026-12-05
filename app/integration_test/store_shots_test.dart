// Store screenshots: the app's own screens over demo data (integration_test/demo_backend.dart), so no network, no peer and no
// real person is involved.  scripts/store-shots/android.sh (headless emulator)   scripts/store-shots/ios.sh (iOS Simulator)
// Shots are written by test_driver/integration_test.dart to $SHOTS_OUT.
import 'dart:io';

import 'package:collab_app/app.dart';
import 'package:collab_app/platform.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'demo_backend.dart';

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('store screenshots', (tester) async {
    final be = DemoBackend();
    await tester.pumpWidget(CollabApp(backend: be, platform: FakePlatform(), pollInterval: const Duration(milliseconds: 100)));
    if (!kIsWeb && Platform.isAndroid) await binding.convertFlutterSurfaceToImage();
    Future<void> wait([int ms = 500]) => tester.pump(Duration(milliseconds: ms));
    Future<void> shot(String name) async {
      await wait(600);
      await binding.takeScreenshot(name);
    }

    Future<void> tab(String label) async {
      await tester.tap(find.descendant(of: find.byType(NavigationBar), matching: find.text(label)).first);
      await wait(700);
    }

    await wait(1000);
    // 1. the project, with the mic open and people talking
    await shot('01-project-talkback');
    // 2. a join request and a consent question waiting, and the share link
    be.withRequests = true;
    await wait(500);
    await shot('02-join-and-consent');
    be.withRequests = false;
    // 3. projects
    await tab('Projects');
    await shot('03-projects');
    // 4. chat
    await tab('Chat');
    await shot('04-chat');
    // 5. contacts, with the contact QR code
    await tab('Contacts');
    final qr = find.byKey(const Key('contact-qr'));
    if (qr.evaluate().isNotEmpty) await tester.tap(qr.first);
    await wait(700);
    await shot('05-contacts');
    // 6. a direct message with a project invite card
    await tester.tap(find.byKey(const Key('contact-jonas')));
    await wait(800);
    await shot('06-direct-message');
  });
}
