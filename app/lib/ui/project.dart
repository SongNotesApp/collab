import 'package:material_ui/material_ui.dart';
import 'package:collab_app/app.dart';
import 'package:collab_app/backend.dart';
import 'package:collab_app/ui/qr.dart';

/// The selected project: talkback first, then what waits for you (join requests and permission
/// questions), the people with their talk controls, consent you gave, and sharing links.
class ProjectTab extends StatelessWidget {
  const ProjectTab({super.key, required this.screen, required this.home});
  final Screen screen;
  final HomeState home;

  CollabBackend get be => home.be;

  Widget heading(String t) => Padding(padding: const EdgeInsets.fromLTRB(4, 16, 4, 4), child: Text(t, style: const TextStyle(color: dim, fontWeight: FontWeight.bold)));

  Widget button(String label, VoidCallback f, {Color? color, Key? key}) => Padding(
        padding: const EdgeInsets.only(right: 6),
        child: FilledButton.tonal(key: key, style: color == null ? null : FilledButton.styleFrom(backgroundColor: color), onPressed: f, child: Text(label)),
      );

  Widget talk(ProjectScreen p) {
    final t = p.talk;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(t.state, key: const Key('mic-state')),
          if (t.note != null) Text(t.note!, style: const TextStyle(color: dim)),
          if (t.available)
            Wrap(spacing: 4, runSpacing: 4, crossAxisAlignment: WrapCrossAlignment.center, children: [
              FilterChip(key: const Key('ptt'), label: const Text('Push to talk'), selected: t.pushToTalk, onSelected: (v) => home.act(() => be.setPushToTalk(v))),
              FilterChip(key: const Key('deaf'), label: const Text('Mute talkback'), selected: t.deaf, onSelected: (v) => home.act(() => be.setDeaf(v))),
              if (t.canManage)
                FilterChip(key: const Key('mute-all'), label: const Text('Mute everyone'), selected: t.allMuted, onSelected: (v) => home.later(() => be.muteMic(null, v))),
            ]),
        ]),
      ),
    );
  }

  Widget person(ProjectScreen p, PersonRow r) {
    final t = p.talk.people.where((x) => x.user == r.user).firstOrNull;
    final sub = [r.role, if (r.host) 'host', if (r.apps.isNotEmpty) r.apps, if (t != null) t.state].join(' · ');
    return Card(
      key: Key('person-${r.user}'),
      child: Padding(
        padding: const EdgeInsets.all(8),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Row(children: [
            if (t != null) Icon(t.talking ? Icons.record_voice_over : Icons.person, color: t.talking ? const Color(0xFF7FD19B) : dim),
            const SizedBox(width: 8),
            Expanded(child: Text(r.me ? '${r.name} (you)' : r.name)),
          ]),
          Text(sub, style: const TextStyle(color: dim, fontSize: 12)),
          if (t != null && !r.me)
            Row(children: [
              IconButton(
                tooltip: t.volume == 0 ? 'Unmute for me' : 'Mute for me',
                icon: Icon(t.volume == 0 ? Icons.volume_off : Icons.volume_up),
                onPressed: () => home.act(() => be.setVolume(r.user, t.volume == 0 ? 1 : 0)),
              ),
              Expanded(child: Slider(value: t.volume.clamp(0, 2), min: 0, max: 2, divisions: 8, onChanged: (v) => home.act(() => be.setVolume(r.user, v)))),
              SizedBox(width: 72, child: VolumeField(key: Key('volume-${r.user}'), gain: t.volume, onSubmitted: (s) => home.act(() => be.typeVolume(r.user, s)))),
              if (p.talk.canManage && !r.host)
                TextButton(onPressed: () => home.later(() => be.muteMic(r.user, !t.micMuted)), child: Text(t.micMuted ? 'Unmute mic' : 'Mute mic')),
            ]),
          if (p.hosted && !r.me)
            Row(children: [
              const Text('Role ', style: TextStyle(color: dim)),
              DropdownButton<String>(
                key: Key('role-${r.user}'),
                value: be.assignableRoles().where((c) => c.name == r.role).firstOrNull?.id,
                hint: Text(r.role),
                items: [for (final c in be.assignableRoles()) DropdownMenuItem(value: c.id, child: Text(c.name))],
                onChanged: (id) {
                  if (id != null) home.act(() => be.setRole(r.user, id));
                },
              ),
              const SizedBox(width: 8),
              TextButton(onPressed: () => home.act(() => be.kick(r.user)), child: const Text('Remove')),
            ]),
        ]),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final p = screen.project;
    if (p == null) return const Center(child: Text('Pick a project, or make one under Projects.', style: TextStyle(color: dim)));
    return ListView(padding: const EdgeInsets.fromLTRB(12, 4, 12, 96), children: [
      Text(p.hosted ? 'You host this project' : '${p.role} · hosted by ${p.host}', style: const TextStyle(color: dim)),
      heading('Talkback'),
      talk(p),
      if (p.pending.isNotEmpty) heading('Waiting to join'),
      for (final r in p.pending)
        ListTile(
          title: Text('${r.name} asks to join'),
          trailing: Row(mainAxisSize: MainAxisSize.min, children: [
            button('Let in', () => home.act(() => be.decide(r.user, true)), color: ok, key: Key('approve-${r.user}')),
            button('No', () => home.act(() => be.decide(r.user, false)), key: Key('deny-${r.user}')),
          ]),
        ),
      if (p.questions.isNotEmpty) heading('Asked of you'),
      for (final q in p.questions)
        Card(
          child: Padding(
            padding: const EdgeInsets.all(8),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(q.line),
              Row(children: [
                button('Once', () => home.later(() => be.answer(q.index, 'once')), key: Key('once-${q.index}')),
                button('Always', () => home.later(() => be.answer(q.index, 'always')), color: ok, key: Key('always-${q.index}')),
                button('No', () => home.later(() => be.answer(q.index, 'no')), color: no, key: Key('no-${q.index}')),
              ]),
            ]),
          ),
        ),
      heading('People'),
      for (final r in p.people) person(p, r),
      if (p.grants.isNotEmpty) heading('Consent'),
      for (final g in p.grants)
        ListTile(
          title: Text(g.line),
          trailing: g.mine ? TextButton(onPressed: () => home.later(() => be.revokeGrant(g.index)), child: const Text('Revoke')) : null,
        ),
      if (p.hosted) ...[
        heading('Share'),
        Wrap(children: [
          button('Viewer link', () => home.act(() => be.newLink('viewer')), key: const Key('link-viewer')),
          button('Editor link', () => home.act(() => be.newLink('editor')), key: const Key('link-editor')),
          button('Open viewer link', () => home.act(() => be.newLink('open-viewer')), key: const Key('link-open')),
        ]),
        if (p.link != null) ...[
          const SizedBox(height: 8),
          SelectableText(p.link!, key: const Key('link-text'), maxLines: 3, style: const TextStyle(fontSize: 12)),
          TextButton(key: const Key('share-link'), onPressed: () => home.widget.platform.share(p.link!), child: const Text('Share link')),
          if (p.qr != null) Center(child: QrView(qr: p.qr!)),
        ],
        for (final l in p.links)
          ListTile(
            dense: true,
            title: Text(l.line, style: TextStyle(color: l.live ? Colors.white : dim)),
            trailing: l.live
                ? Row(mainAxisSize: MainAxisSize.min, children: [
                    TextButton(onPressed: () => home.act(() => be.showLink(l.invite)), child: const Text('Show')),
                    TextButton(onPressed: () => home.act(() => be.revokeLink(l.invite)), child: const Text('Revoke')),
                  ])
                : null,
          ),
      ],
    ]);
  }
}

/// A volume as a typed percentage beside the slider: Enter sends the text to the driver, which holds it to 0 to 200% and says
/// what it became. It follows the slider while it is not being typed in.
class VolumeField extends StatefulWidget {
  const VolumeField({super.key, required this.gain, required this.onSubmitted});
  final double gain;
  final void Function(String) onSubmitted;

  @override
  State<VolumeField> createState() => _VolumeFieldState();
}

class _VolumeFieldState extends State<VolumeField> {
  late final TextEditingController text = TextEditingController(text: _pct(widget.gain));
  final FocusNode focus = FocusNode();

  static String _pct(double g) => '${(g * 100).round()}';

  @override
  void didUpdateWidget(VolumeField old) {
    super.didUpdateWidget(old);
    if (!focus.hasFocus && text.text != _pct(widget.gain)) text.text = _pct(widget.gain);
  }

  @override
  void dispose() {
    text.dispose();
    focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => TextField(
        controller: text,
        focusNode: focus,
        keyboardType: const TextInputType.numberWithOptions(decimal: true),
        textInputAction: TextInputAction.done,
        decoration: const InputDecoration(isDense: true, suffixText: '%'),
        onSubmitted: (s) {
          widget.onSubmitted(s);
          focus.unfocus();
        },
      );
}
