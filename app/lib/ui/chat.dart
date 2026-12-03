import 'package:material_ui/material_ui.dart';
import 'package:collab_app/app.dart';
import 'package:collab_app/backend.dart';

/// The selected project's chat: messages (mentions of you stand out), a reaction, and writing.
class ChatTab extends StatefulWidget {
  const ChatTab({super.key, required this.screen, required this.home});
  final Screen screen;
  final HomeState home;

  @override
  State<ChatTab> createState() => _ChatTabState();
}

class _ChatTabState extends State<ChatTab> {
  final text = TextEditingController();
  HomeState get h => widget.home;

  @override
  Widget build(BuildContext context) {
    final p = widget.screen.project;
    if (p == null) return const Center(child: Text('Pick a project first.', style: TextStyle(color: dim)));
    return Column(children: [
      Expanded(
        child: ListView(reverse: true, padding: const EdgeInsets.fromLTRB(12, 12, 12, 80), children: [
          for (final m in p.chat.reversed)
            ListTile(
              dense: true,
              title: Text(m.author, style: const TextStyle(fontSize: 12, color: dim)),
              subtitle: Text(m.text, style: TextStyle(color: m.deleted ? dim : (m.mentionsMe ? const Color(0xFF7FD19B) : Colors.white), fontSize: 15)),
              trailing: m.deleted ? null : IconButton(icon: const Text('👍'), onPressed: () => h.later(() => h.be.react(m.id, '👍', true))),
            ),
        ]),
      ),
      Row(children: [
        Expanded(
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: TextField(key: const Key('chat-field'), controller: text, decoration: const InputDecoration(hintText: 'Write to the project'), onSubmitted: (_) => send()),
          ),
        ),
        TextButton(key: const Key('chat-send'), onPressed: send, child: const Text('Send')),
      ]),
    ]);
  }

  void send() {
    final t = text.text;
    text.clear();
    h.later(() => h.be.sayChat(t));
  }
}
