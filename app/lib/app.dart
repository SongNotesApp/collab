import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:collab_app/backend.dart';
import 'package:collab_app/platform.dart';
import 'package:collab_app/ui/chat.dart';
import 'package:collab_app/ui/contacts.dart';
import 'package:collab_app/ui/project.dart';
import 'package:collab_app/ui/projects.dart';

import 'package:collab_app/theme/theme.dart';

export 'package:collab_app/theme/theme.dart';

// The shared SongNotes theme tokens (theme/tokens.dart), named for what they do here.
const Color bg = kInk;
const Color panel = kPanel;
const Color accent = kCobalt;
const Color ok = kOkSurface;
const Color no = kRecSurface;
const Color dim = kTextDim;

/// The tabs, in order: contacts first (the plan's phone home), then projects, the selected
/// project and its chat.
enum AppTab { contacts, projects, project, chat }

class CollabApp extends StatelessWidget {
  const CollabApp({super.key, required this.backend, required this.platform, this.pollInterval = const Duration(milliseconds: 250)});
  final CollabBackend backend;
  final Platform platform;
  final Duration pollInterval;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'SongNotes collab',
      debugShowCheckedModeBanner: false,
      theme: songNotesTheme(),
      home: Home(backend: backend, platform: platform, pollInterval: pollInterval),
    );
  }
}

class Home extends StatefulWidget {
  const Home({super.key, required this.backend, required this.platform, required this.pollInterval});
  final CollabBackend backend;
  final Platform platform;
  final Duration pollInterval;

  @override
  State<Home> createState() => HomeState();
}

/// Words for the notification the talkback foreground service shows, or none when no project
/// is open (the service stops).
String? serviceText(Screen s) {
  final p = s.project;
  if (p == null || !p.talk.available) return null;
  final mic = p.talk.live ? 'mic live' : (p.talk.forced ? 'mic muted by the host' : 'mic muted');
  return 'Talkback in ${p.title}: $mic';
}

class HomeState extends State<Home> with WidgetsBindingObserver {
  late Screen s;
  Timer? timer;
  AppTab tab = AppTab.contacts;
  String lastMessage = '';
  String? service;

  CollabBackend get be => widget.backend;

  /// The build's version text and its About text (they do not change while the app runs).
  late final String version = be.versionLabel(), about = be.versionAbout();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    s = be.screen();
    lastMessage = s.message;
    if (s.project != null) tab = AppTab.project;
    timer = Timer.periodic(widget.pollInterval, (_) => refresh());
    widget.platform.onLink(openLink);
    widget.platform.initialLink().then((l) {
      if (l != null && l.isNotEmpty) openLink(l);
    });
  }

  @override
  void dispose() {
    timer?.cancel();
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    // a held talk button is let go when the app leaves the screen
    if (state != AppLifecycleState.resumed) be.setPressed(false);
  }

  void refresh() {
    final next = be.screenIfChanged();
    for (final n in be.takeNotices()) {
      // ignore: avoid_print
      print('CB notice: ${n.kind}: ${n.title}: ${n.body}');
      widget.platform.notify(n.key.hashCode & 0x7fffffff, n.title, n.body);
    }
    // nothing changed: no redraw, so the app stays idle between changes
    if (next == null) return;
    if (next.message != lastMessage) {
      lastMessage = next.message;
      // ignore: avoid_print
      print('CB message: ${next.message}');
    }
    final text = serviceText(next);
    if (text != service) {
      service = text;
      widget.platform.talkService(text);
    }
    if (!mounted) return;
    setState(() => s = next);
  }

  /// Do something, then redraw at once.
  void act(void Function() f) {
    try {
      f();
    } catch (e) {
      // ignore: avoid_print
      print('CB error: $e');
    }
    refresh();
  }

  Future<void> later(Future<void> Function() f) async {
    try {
      await f();
    } catch (e) {
      // ignore: avoid_print
      print('CB error: $e');
    }
    refresh();
  }

  Future<void> openLink(String link) async {
    // ignore: avoid_print
    print('CB open: ${link.split('?').first}');
    try {
      final r = await be.openLink(link);
      setState(() => tab = r == 'contact' ? AppTab.contacts : AppTab.project);
    } catch (e) {
      // ignore: avoid_print
      print('CB error: $e');
    }
    refresh();
  }

  void go(AppTab t) => setState(() => tab = t);

  Widget micButton(TalkScreen t) {
    final label = t.pushToTalk ? (t.live ? 'Talking' : 'Hold to talk') : (t.muted ? 'Unmute mic' : 'Mute mic');
    final color = t.live ? ok : (t.forced ? no : panel);
    final icon = t.live ? Icons.mic : Icons.mic_off;
    final button = FloatingActionButton.extended(
      key: const Key('mic-button'),
      heroTag: 'mic',
      backgroundColor: color,
      foregroundColor: kText,
      onPressed: t.pushToTalk ? () {} : () => act(() => be.setMicMuted(!t.muted)),
      icon: Icon(icon),
      label: Text(label),
    );
    // always the same widget, so switching push to talk does not animate a new button in
    return Listener(
      onPointerDown: t.pushToTalk ? (_) => act(() => be.setPressed(true)) : null,
      onPointerUp: t.pushToTalk ? (_) => act(() => be.setPressed(false)) : null,
      onPointerCancel: t.pushToTalk ? (_) => act(() => be.setPressed(false)) : null,
      child: button,
    );
  }

  @override
  Widget build(BuildContext context) {
    final p = s.project;
    final body = switch (tab) {
      AppTab.contacts => ContactsTab(screen: s, home: this),
      AppTab.projects => ProjectsTab(screen: s, home: this),
      AppTab.project => ProjectTab(screen: s, home: this),
      AppTab.chat => ChatTab(screen: s, home: this),
    };
    final title = switch (tab) {
      AppTab.contacts => 'Contacts',
      AppTab.projects => 'Projects',
      AppTab.project => p?.title ?? 'Project',
      AppTab.chat => p == null ? 'Chat' : 'Chat · ${p.title}',
    };
    return Scaffold(
      appBar: AppBar(
        title: Text(title),
        actions: [
          Tooltip(
            message: 'About: SongNotes collab $about',
            child: Padding(
              padding: const EdgeInsets.only(right: 16),
              child: Text(version, key: const Key('version'), style: const TextStyle(color: dim, fontSize: 11)),
            ),
          ),
        ],
        bottom: PreferredSize(
          preferredSize: const Size.fromHeight(22),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(16, 0, 16, 6),
            child: Align(
              alignment: Alignment.centerLeft,
              child: Text(s.message, key: const Key('status'), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: dim, fontSize: 13)),
            ),
          ),
        ),
      ),
      body: SafeArea(child: body),
      // the mic is always one thumb away while a project is open (the plan's phone rule)
      floatingActionButton: p != null && p.talk.available && (tab == AppTab.project || tab == AppTab.chat) ? micButton(p.talk) : null,
      floatingActionButtonLocation: FloatingActionButtonLocation.centerFloat,
      bottomNavigationBar: NavigationBar(
        selectedIndex: tab.index,
        onDestinationSelected: (i) => go(AppTab.values[i]),
        destinations: [
          NavigationDestination(icon: Badge(isLabelVisible: s.contacts.any((c) => c.state == 'request'), child: const Icon(Icons.people)), label: 'Contacts'),
          NavigationDestination(
              icon: Badge(isLabelVisible: s.projects.any((r) => r.waiting > 0 || r.questions > 0), child: const Icon(Icons.folder)), label: 'Projects'),
          const NavigationDestination(icon: Icon(Icons.graphic_eq), label: 'Project'),
          const NavigationDestination(icon: Icon(Icons.chat), label: 'Chat'),
        ],
      ),
    );
  }
}
