import 'package:material_ui/material_ui.dart';
import 'package:collab_app/backend.dart';

/// A QR code from the engine's squares, black on white with a quiet zone.
class QrView extends StatelessWidget {
  const QrView({super.key, required this.qr, this.size = 220});
  final QrImage qr;
  final double size;

  @override
  Widget build(BuildContext context) => Container(
        color: Colors.white,
        padding: const EdgeInsets.all(12),
        child: SizedBox(width: size, height: size, child: CustomPaint(painter: _QrPainter(qr))),
      );
}

class _QrPainter extends CustomPainter {
  _QrPainter(this.qr);
  final QrImage qr;

  @override
  void paint(Canvas canvas, Size size) {
    final w = qr.width;
    if (w == 0) return;
    final cell = size.width / w;
    final paint = Paint()..color = Colors.black;
    for (var y = 0; y < w; y++) {
      for (var x = 0; x < w; x++) {
        if (qr.dark[y * w + x]) canvas.drawRect(Rect.fromLTWH(x * cell, y * cell, cell + 0.5, cell + 0.5), paint);
      }
    }
  }

  @override
  bool shouldRepaint(_QrPainter old) => old.qr.width != qr.width || old.qr.dark != qr.dark;
}
