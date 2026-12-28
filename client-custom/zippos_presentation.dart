// ZIPPOS Modo Apresentação — Camada interativa no Técnico que desenha ao vivo na tela do Cliente!
// Envia comandos leves via canal da sessão (__ZIPPOS_WB__:<json>) sem abrir chat no cliente.

import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:get/get.dart';

import '../../common.dart';
import '../../models/model.dart';
import '../../models/platform_model.dart';

enum ZipposWbTool {
  laser,
  arrow,
  rect,
  circle,
  pen,
  highlighter,
  step,
  text,
  spotlight,
  check,
  cross,
}

class ZipposWbItem {
  final String kind;
  final int color; // 0xRRGGBB
  final double x0;
  final double y0;
  final double x1;
  final double y1;
  final List<List<double>> pts;
  final int num;
  final String text;

  ZipposWbItem({
    required this.kind,
    required this.color,
    this.x0 = 0,
    this.y0 = 0,
    this.x1 = 0,
    this.y1 = 0,
    this.pts = const [],
    this.num = 0,
    this.text = '',
  });

  Map<String, dynamic> toJson() => {
        'kind': kind,
        'color': color,
        'x0': double.parse(x0.toStringAsFixed(4)),
        'y0': double.parse(y0.toStringAsFixed(4)),
        'x1': double.parse(x1.toStringAsFixed(4)),
        'y1': double.parse(y1.toStringAsFixed(4)),
        if (pts.isNotEmpty)
          'pts': pts
              .map((p) => [
                    double.parse(p[0].toStringAsFixed(4)),
                    double.parse(p[1].toStringAsFixed(4)),
                  ])
              .toList(),
        if (num > 0) 'num': num,
        if (text.isNotEmpty) 'text': text,
      };
}

class _LaserSample {
  final Offset norm;
  final int color;
  final DateTime at;
  _LaserSample(this.norm, this.color, this.at);
}

/// Estado compartilhado entre o botão da RemoteToolbar e o Overlay na RemotePage.
class ZipposPresentationBus {
  static final Map<String, RxBool> _activeMap = {};

  static RxBool activeFor(String sessionId) {
    return _activeMap.putIfAbsent(sessionId, () => false.obs);
  }

  static void toggle(String sessionId) {
    final rx = activeFor(sessionId);
    rx.value = !rx.value;
  }

  static void reset(String sessionId) {
    final rx = _activeMap[sessionId];
    if (rx != null) rx.value = false;
  }
}

class ZipposPresentationOverlay extends StatefulWidget {
  final FFI ffi;
  const ZipposPresentationOverlay({Key? key, required this.ffi}) : super(key: key);

  @override
  State<ZipposPresentationOverlay> createState() => _ZipposPresentationOverlayState();
}

class _ZipposPresentationOverlayState extends State<ZipposPresentationOverlay> {
  static const Color _navy = Color(0xFF0A1F30);
  static const Color _card = Color(0xFF1A334A);
  static const Color _orange = Color(0xFFEF8123);
  static const Color _sky = Color(0xFF69BEEA);

  static const List<int> _palette = [
    0xEF8123, // Laranja ZIPPOS
    0xEF4444, // Vermelho Atenção
    0x22C55E, // Verde Certo
    0x69BEEA, // Azul Sky
  ];

  ZipposWbTool _tool = ZipposWbTool.laser;
  int _colorHex = 0xEF8123;
  bool _passThrough = false; // true = deixa clicar no PDV mantendo marcações visíveis
  int _stepCounter = 1;

  final List<ZipposWbItem> _items = [];
  final List<_LaserSample> _laser = [];
  ZipposWbItem? _draft;
  List<List<double>> _draftPts = [];
  DateTime _lastLaserSent = DateTime.fromMillisecondsSinceEpoch(0);
  Timer? _laserTimer;
  late RxBool _activeRx;

  @override
  void initState() {
    super.initState();
    _activeRx = ZipposPresentationBus.activeFor(widget.ffi.sessionId.toString());
    _laserTimer = Timer.periodic(const Duration(milliseconds: 50), (_) {
      if (!mounted || _laser.isEmpty) return;
      final now = DateTime.now();
      _laser.removeWhere((s) => now.difference(s.at).inMilliseconds > 1500);
      setState(() {});
    });
  }

  @override
  void dispose() {
    _laserTimer?.cancel();
    _sendClear();
    ZipposPresentationBus.reset(widget.ffi.sessionId.toString());
    super.dispose();
  }

  void _sendRaw(Map<String, dynamic> payload) {
    try {
      final msg = '__ZIPPOS_WB__:${jsonEncode(payload)}';
      bind.sessionSendChat(sessionId: widget.ffi.sessionId, text: msg);
    } catch (_) {}
  }

  void _sendAdd(ZipposWbItem item) {
    _items.add(item);
    _sendRaw({'op': 'add', 'item': item.toJson()});
    setState(() {});
  }

  void _sendUndo() {
    if (_items.isEmpty) return;
    final removed = _items.removeLast();
    if (removed.kind == 'step' && _stepCounter > 1) {
      _stepCounter--;
    }
    _sendRaw({'op': 'undo'});
    setState(() {});
  }

  void _sendClear() {
    _items.clear();
    _laser.clear();
    _draft = null;
    _stepCounter = 1;
    _sendRaw({'op': 'clear'});
    if (mounted) setState(() {});
  }

  Offset _toNorm(Offset local, Size sz) {
    final nx = (local.dx / math.max(1.0, sz.width)).clamp(0.0, 1.0);
    final ny = (local.dy / math.max(1.0, sz.height)).clamp(0.0, 1.0);
    return Offset(nx, ny);
  }

  void _emitLaser(Offset n) {
    final now = DateTime.now();
    _laser.add(_LaserSample(n, _colorHex, now));
    if (_laser.length > 45) _laser.removeAt(0);
    if (now.difference(_lastLaserSent).inMilliseconds >= 45) {
      _lastLaserSent = now;
      _sendRaw({
        'op': 'laser',
        'x': double.parse(n.dx.toStringAsFixed(4)),
        'y': double.parse(n.dy.toStringAsFixed(4)),
        'color': _colorHex,
      });
    }
    setState(() {});
  }

  Future<void> _promptTextAt(Offset n) async {
    final ctrl = TextEditingController();
    final res = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: _navy,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(10),
          side: const BorderSide(color: _orange, width: 1),
        ),
        title: const Text(
          'Texto na Tela do Cliente',
          style: TextStyle(color: Colors.white, fontSize: 15, fontWeight: FontWeight.w600),
        ),
        content: TextField(
          controller: ctrl,
          autofocus: true,
          style: const TextStyle(color: Colors.white),
          decoration: const InputDecoration(
            hintText: 'Ex.: Passo 1: Aperte F3',
            hintStyle: TextStyle(color: Colors.white54),
          ),
          onSubmitted: (v) => Navigator.of(ctx).pop(v),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: const Text('Cancelar', style: TextStyle(color: Colors.white70)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(backgroundColor: _orange, foregroundColor: Colors.white),
            onPressed: () => Navigator.of(ctx).pop(ctrl.text),
            child: const Text('Inserir'),
          ),
        ],
      ),
    );
    if (res != null && res.trim().isNotEmpty) {
      _sendAdd(ZipposWbItem(
        kind: 'text',
        color: _colorHex,
        x0: n.dx,
        y0: n.dy,
        text: res.trim(),
      ));
    }
  }

  @override
  Widget build(BuildContext context) {
    return Obx(() {
      final activeRx = ZipposPresentationBus.activeFor(widget.ffi.sessionId.toString());
      if (!activeRx.value) {
        return const IgnorePointer(ignoring: true, child: SizedBox.shrink());
      }

      return CallbackShortcuts(
        bindings: {
          const SingleActivator(LogicalKeyboardKey.escape): _sendClear,
          const SingleActivator(LogicalKeyboardKey.keyZ, control: true): _sendUndo,
        },
        child: Stack(
          children: [
              // 1. Camada de Desenho (quando _passThrough == true, deixa clicar normalmente no PDV!)
              Positioned.fill(
                child: IgnorePointer(
                  ignoring: _passThrough,
                  child: LayoutBuilder(
                    builder: (ctx, constraints) {
                      final sz = Size(constraints.maxWidth, constraints.maxHeight);
                      return MouseRegion(
                        cursor: _passThrough ? SystemMouseCursors.basic : SystemMouseCursors.precise,
                        child: GestureDetector(
                          behavior: HitTestBehavior.opaque,
                          onTapUp: (details) {
                            final n = _toNorm(details.localPosition, sz);
                            if (_tool == ZipposWbTool.step) {
                              final num = _stepCounter++;
                              _sendAdd(ZipposWbItem(kind: 'step', color: _colorHex, x0: n.dx, y0: n.dy, num: num));
                            } else if (_tool == ZipposWbTool.check) {
                              _sendAdd(ZipposWbItem(kind: 'check', color: 0x22C55E, x0: n.dx, y0: n.dy));
                            } else if (_tool == ZipposWbTool.cross) {
                              _sendAdd(ZipposWbItem(kind: 'cross', color: 0xEF4444, x0: n.dx, y0: n.dy));
                            } else if (_tool == ZipposWbTool.text) {
                              _promptTextAt(n);
                            } else if (_tool == ZipposWbTool.laser) {
                              _emitLaser(n);
                            }
                          },
                          onPanStart: (details) {
                            final n = _toNorm(details.localPosition, sz);
                            if (_tool == ZipposWbTool.laser) {
                              _emitLaser(n);
                            } else if (_tool == ZipposWbTool.pen || _tool == ZipposWbTool.highlighter) {
                              _draftPts = [[n.dx, n.dy]];
                              _draft = ZipposWbItem(
                                kind: _tool == ZipposWbTool.pen ? 'pen' : 'highlighter',
                                color: _colorHex,
                                pts: List.from(_draftPts),
                              );
                              setState(() {});
                            } else if (_tool == ZipposWbTool.arrow ||
                                _tool == ZipposWbTool.rect ||
                                _tool == ZipposWbTool.circle ||
                                _tool == ZipposWbTool.spotlight) {
                              final k = _tool == ZipposWbTool.arrow
                                  ? 'arrow'
                                  : _tool == ZipposWbTool.rect
                                      ? 'rect'
                                      : _tool == ZipposWbTool.circle
                                          ? 'circle'
                                          : 'spotlight';
                              _draft = ZipposWbItem(kind: k, color: _colorHex, x0: n.dx, y0: n.dy, x1: n.dx, y1: n.dy);
                              setState(() {});
                            }
                          },
                          onPanUpdate: (details) {
                            final n = _toNorm(details.localPosition, sz);
                            if (_tool == ZipposWbTool.laser) {
                              _emitLaser(n);
                            } else if (_draft != null && (_tool == ZipposWbTool.pen || _tool == ZipposWbTool.highlighter)) {
                              final last = _draftPts.last;
                              if ((n.dx - last[0]).abs() + (n.dy - last[1]).abs() > 0.004) {
                                _draftPts.add([n.dx, n.dy]);
                                _draft = ZipposWbItem(kind: _draft!.kind, color: _colorHex, pts: List.from(_draftPts));
                                setState(() {});
                              }
                            } else if (_draft != null) {
                              _draft = ZipposWbItem(
                                kind: _draft!.kind,
                                color: _draft!.color,
                                x0: _draft!.x0,
                                y0: _draft!.y0,
                                x1: n.dx,
                                y1: n.dy,
                              );
                              setState(() {});
                            }
                          },
                          onPanEnd: (_) {
                            if (_draft != null) {
                              final finished = _draft!;
                              _draft = null;
                              _draftPts = [];
                              _sendAdd(finished);
                            }
                          },
                          child: CustomPaint(
                            painter: _ZipposWbPainter(
                              items: _items,
                              draft: _draft,
                              laser: _laser,
                            ),
                          ),
                        ),
                      );
                    },
                  ),
                ),
              ),

              // 2. Barra Flutuante Inferior do Modo Apresentação ZIPPOS
              Align(
                alignment: Alignment.bottomCenter,
                child: Padding(
                  padding: const EdgeInsets.only(bottom: 16),
                  child: Material(
                    color: Colors.transparent,
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                      decoration: BoxDecoration(
                        color: _navy.withOpacity(0.95),
                        borderRadius: BorderRadius.circular(10),
                        border: Border.all(color: _orange.withOpacity(0.8), width: 1.2),
                        boxShadow: const [
                          BoxShadow(color: Colors.black54, blurRadius: 12, offset: Offset(0, 4)),
                        ],
                      ),
                      child: SingleChildScrollView(
                        scrollDirection: Axis.horizontal,
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            // Alternar Desenhar <-> Clicar no PDV
                            _modeChip(),
                            _vDiv(),
                            _toolBtn(ZipposWbTool.laser, Icons.flare, 'Ponteiro Laser'),
                            _toolBtn(ZipposWbTool.arrow, Icons.north_east, 'Seta'),
                            _toolBtn(ZipposWbTool.rect, Icons.crop_square, 'Retângulo'),
                            _toolBtn(ZipposWbTool.circle, Icons.circle_outlined, 'Círculo'),
                            _toolBtn(ZipposWbTool.pen, Icons.edit, 'Caneta'),
                            _toolBtn(ZipposWbTool.highlighter, Icons.brush, 'Marca-texto'),
                            _toolBtn(ZipposWbTool.step, Icons.looks_one, 'Passos (1, 2, 3...)'),
                            _toolBtn(ZipposWbTool.text, Icons.text_fields, 'Texto na Tela'),
                            _toolBtn(ZipposWbTool.spotlight, Icons.highlight, 'Holofote (Foco)'),
                            _toolBtn(ZipposWbTool.check, Icons.check_circle_outline, 'Carimbo Certo (✓)'),
                            _toolBtn(ZipposWbTool.cross, Icons.cancel_outlined, 'Carimbo Errado (✗)'),
                            _vDiv(),
                            // 4 cores rápidas
                            for (final c in _palette) _colorDot(c),
                            _vDiv(),
                            _actionBtn(Icons.undo, 'Desfazer (Ctrl+Z)', _items.isEmpty ? null : _sendUndo),
                            _actionBtn(Icons.delete_sweep, 'Limpar Tela (Esc)', _sendClear),
                            _actionBtn(Icons.close, 'Fechar Apresentação', () {
                              _sendClear();
                              _activeRx.value = false;
                            }, danger: true),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
          ],
        ),
      );
    });
  }

  Widget _vDiv() => Container(
        width: 1,
        height: 22,
        margin: const EdgeInsets.symmetric(horizontal: 6),
        color: Colors.white24,
      );

  Widget _modeChip() {
    return Tooltip(
      message: _passThrough
          ? 'Modo Clicar no PDV ativo — clique para voltar a desenhar'
          : 'Modo Desenho ativo — clique para operar o PDV mantendo os desenhos',
      child: InkWell(
        borderRadius: BorderRadius.circular(6),
        onTap: () => setState(() => _passThrough = !_passThrough),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
          decoration: BoxDecoration(
            color: _passThrough ? _sky.withOpacity(0.22) : _orange,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(color: _passThrough ? _sky : _orange, width: 1),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(_passThrough ? Icons.mouse : Icons.draw, size: 15, color: Colors.white),
              const SizedBox(width: 5),
              Text(
                _passThrough ? 'Clicar PDV' : 'Desenhar',
                style: const TextStyle(color: Colors.white, fontSize: 11.5, fontWeight: FontWeight.w600),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _toolBtn(ZipposWbTool tool, IconData icon, String tip) {
    final active = !_passThrough && _tool == tool;
    return Tooltip(
      message: tip,
      child: InkWell(
        borderRadius: BorderRadius.circular(6),
        onTap: () => setState(() {
          _tool = tool;
          _passThrough = false;
        }),
        child: Container(
          width: 30,
          height: 30,
          margin: const EdgeInsets.symmetric(horizontal: 1.5),
          decoration: BoxDecoration(
            color: active ? _orange : _card,
            borderRadius: BorderRadius.circular(6),
          ),
          child: Icon(icon, size: 16, color: Colors.white),
        ),
      ),
    );
  }

  Widget _colorDot(int hex) {
    final sel = _colorHex == hex;
    return InkWell(
      onTap: () => setState(() => _colorHex = hex),
      child: Container(
        width: 20,
        height: 20,
        margin: const EdgeInsets.symmetric(horizontal: 2.5),
        decoration: BoxDecoration(
          color: Color(0xFF000000 | hex),
          shape: BoxShape.circle,
          border: Border.all(color: sel ? Colors.white : Colors.white30, width: sel ? 2.4 : 1),
        ),
      ),
    );
  }

  Widget _actionBtn(IconData icon, String tip, VoidCallback? onTap, {bool danger = false}) {
    return Tooltip(
      message: tip,
      child: InkWell(
        borderRadius: BorderRadius.circular(6),
        onTap: onTap,
        child: Container(
          width: 30,
          height: 30,
          margin: const EdgeInsets.symmetric(horizontal: 1.5),
          decoration: BoxDecoration(
            color: danger ? const Color(0xFFDC2626) : _card,
            borderRadius: BorderRadius.circular(6),
          ),
          child: Icon(icon, size: 16, color: onTap == null ? Colors.white30 : Colors.white),
        ),
      ),
    );
  }
}

class _ZipposWbPainter extends CustomPainter {
  final List<ZipposWbItem> items;
  final ZipposWbItem? draft;
  final List<_LaserSample> laser;

  _ZipposWbPainter({required this.items, required this.draft, required this.laser});

  @override
  void paint(Canvas canvas, Size size) {
    final all = [...items, if (draft != null) draft!];
    for (final it in all) {
      if (it.kind == 'spotlight') _drawSpotlight(canvas, size, it);
    }
    for (final it in all) {
      if (it.kind != 'spotlight') _drawItem(canvas, size, it);
    }
    _drawLaser(canvas, size);
  }

  void _drawSpotlight(Canvas canvas, Size sz, ZipposWbItem it) {
    final r = Rect.fromPoints(Offset(it.x0 * sz.width, it.y0 * sz.height), Offset(it.x1 * sz.width, it.y1 * sz.height));
    final path = Path()
      ..fillType = PathFillType.evenOdd
      ..addRect(Offset.zero & sz)
      ..addRRect(RRect.fromRectAndRadius(r, const Radius.circular(12)));
    canvas.drawPath(path, Paint()..color = const Color(0x8806101A));
    canvas.drawRRect(
      RRect.fromRectAndRadius(r, const Radius.circular(12)),
      Paint()
        ..color = const Color(0xFFEF8123)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3,
    );
  }

  void _drawItem(Canvas canvas, Size sz, ZipposWbItem it) {
    final col = Color(0xFF000000 | (it.color == 0 ? 0xEF8123 : it.color));
    final p0 = Offset(it.x0 * sz.width, it.y0 * sz.height);
    final p1 = Offset(it.x1 * sz.width, it.y1 * sz.height);

    switch (it.kind) {
      case 'arrow':
        final v = p1 - p0;
        final len = v.distance;
        if (len < 6) return;
        final dir = v / len;
        final perp = Offset(-dir.dy, dir.dx);
        final headLen = math.min(28.0, len * 0.55);
        final headHw = headLen * 0.50;
        final shaftEnd = p1 - dir * (headLen * 0.78);
        final bL = p1 - dir * headLen + perp * headHw;
        final bR = p1 - dir * headLen - perp * headHw;
        final headPath = Path()
          ..moveTo(p1.dx, p1.dy)
          ..lineTo(bL.dx, bL.dy)
          ..lineTo(bR.dx, bR.dy)
          ..close();
        canvas.drawLine(p0, shaftEnd, Paint()..color = Colors.white..strokeWidth = 7.5..strokeCap = StrokeCap.round);
        canvas.drawPath(headPath, Paint()..color = Colors.white..style = PaintingStyle.stroke..strokeWidth = 3.5..strokeJoin = StrokeJoin.round);
        canvas.drawLine(p0, shaftEnd, Paint()..color = col..strokeWidth = 4.5..strokeCap = StrokeCap.round);
        canvas.drawPath(headPath, Paint()..color = col..style = PaintingStyle.fill);
        break;
      case 'rect':
        final r = RRect.fromRectAndRadius(Rect.fromPoints(p0, p1), const Radius.circular(8));
        canvas.drawRRect(r, Paint()..color = col.withOpacity(0.12));
        canvas.drawRRect(r, Paint()..color = Colors.white..style = PaintingStyle.stroke..strokeWidth = 5.5);
        canvas.drawRRect(r, Paint()..color = col..style = PaintingStyle.stroke..strokeWidth = 3.2);
        break;
      case 'circle':
        final r = Rect.fromPoints(p0, p1);
        canvas.drawOval(r, Paint()..color = col.withOpacity(0.12));
        canvas.drawOval(r, Paint()..color = Colors.white..style = PaintingStyle.stroke..strokeWidth = 5.5);
        canvas.drawOval(r, Paint()..color = col..style = PaintingStyle.stroke..strokeWidth = 3.2);
        break;
      case 'pen':
      case 'highlighter':
        if (it.pts.length < 2) return;
        final path = Path()..moveTo(it.pts[0][0] * sz.width, it.pts[0][1] * sz.height);
        for (int i = 1; i < it.pts.length; i++) {
          path.lineTo(it.pts[i][0] * sz.width, it.pts[i][1] * sz.height);
        }
        final isHi = it.kind == 'highlighter';
        canvas.drawPath(
          path,
          Paint()
            ..color = isHi ? col.withOpacity(0.38) : col
            ..style = PaintingStyle.stroke
            ..strokeWidth = isHi ? 18.0 : 4.0
            ..strokeCap = StrokeCap.round
            ..strokeJoin = StrokeJoin.round,
        );
        break;
      case 'step':
        canvas.drawCircle(p0, 16, Paint()..color = Colors.white);
        canvas.drawCircle(p0, 14, Paint()..color = col);
        _drawCenteredText(canvas, '${it.num}', p0, 15, Colors.white);
        break;
      case 'check':
        canvas.drawCircle(p0, 17, Paint()..color = Colors.white);
        canvas.drawCircle(p0, 15, Paint()..color = const Color(0xFF22C55E));
        _drawCenteredText(canvas, '✓', p0, 18, Colors.white);
        break;
      case 'cross':
        canvas.drawCircle(p0, 17, Paint()..color = Colors.white);
        canvas.drawCircle(p0, 15, Paint()..color = const Color(0xFFEF4444));
        _drawCenteredText(canvas, '✗', p0, 18, Colors.white);
        break;
      case 'text':
        final tp = TextPainter(
          text: TextSpan(
            text: it.text,
            style: const TextStyle(color: Colors.white, fontSize: 15, fontWeight: FontWeight.w700),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
        final bg = RRect.fromRectAndRadius(
          Rect.fromCenter(center: p0, width: tp.width + 22, height: tp.height + 12),
          const Radius.circular(7),
        );
        canvas.drawRRect(bg, Paint()..color = const Color(0xE60A1F30));
        canvas.drawRRect(bg, Paint()..color = col..style = PaintingStyle.stroke..strokeWidth = 1.8);
        tp.paint(canvas, Offset(p0.dx - tp.width / 2, p0.dy - tp.height / 2));
        break;
    }
  }

  void _drawCenteredText(Canvas canvas, String text, Offset center, double size, Color color) {
    final tp = TextPainter(
      text: TextSpan(text: text, style: TextStyle(color: color, fontSize: size, fontWeight: FontWeight.bold)),
      textDirection: TextDirection.ltr,
    )..layout();
    tp.paint(canvas, Offset(center.dx - tp.width / 2, center.dy - tp.height / 2));
  }

  void _drawLaser(Canvas canvas, Size sz) {
    final now = DateTime.now();
    for (int i = 1; i < laser.length; i++) {
      final age = now.difference(laser[i].at).inMilliseconds / 1500.0;
      final fade = (1.0 - age).clamp(0.0, 1.0);
      if (fade <= 0.02) continue;
      final c = Color(0xFF000000 | laser[i].color).withOpacity(fade * 0.85);
      canvas.drawLine(
        Offset(laser[i - 1].norm.dx * sz.width, laser[i - 1].norm.dy * sz.height),
        Offset(laser[i].norm.dx * sz.width, laser[i].norm.dy * sz.height),
        Paint()..color = c..strokeWidth = 6.0 * fade..strokeCap = StrokeCap.round,
      );
    }
    if (laser.isNotEmpty) {
      final last = laser.last;
      final age = now.difference(last.at).inMilliseconds / 1500.0;
      final fade = (1.0 - age).clamp(0.0, 1.0);
      if (fade > 0.02) {
        final pos = Offset(last.norm.dx * sz.width, last.norm.dy * sz.height);
        final c = Color(0xFF000000 | last.color);
        canvas.drawCircle(pos, 12, Paint()..color = c.withOpacity(fade * 0.35));
        canvas.drawCircle(pos, 6, Paint()..color = Colors.white.withOpacity(fade));
        canvas.drawCircle(pos, 4, Paint()..color = c.withOpacity(fade));
      }
    }
  }

  @override
  bool shouldRepaint(covariant _ZipposWbPainter oldDelegate) => true;
}
