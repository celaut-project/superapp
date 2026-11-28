import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'argus_theme.dart';

// The shields of the four houses of the Harry Potter palettes (lib/theme/groups/
// harry_potter.dart), behind their home scene and their chat: a heater shield of the house
// colour with an edge of its metal, and the animal of the house on it in the metal: the lion,
// the serpent, the raven and the badger. Our own drawings, in a few paths, not the crests of
// the films. On a dark page the shield is a faint mass of the house colour and the animal a
// dark silhouette (the colour of a ridge) with an outline of the metal: the text of the
// page can fall on them, so their colours keep its contrast (arcane_theme_test.dart). A
// light page has no room for a mass under its dark text: there the shield and the animal
// are engraved, in thin lines of the metal.

/// The animal of a house.
enum HouseAnimal { lion, serpent, raven, badger }

/// The colours of a shield on [spec]'s scene: its field (the house colour; none on a light
/// page), the animal (a silhouette on a dark page, none on a light one), and the lines of
/// the metal: the edge of the shield and the outline of the animal.
({Color field, Color emblem, Color edge}) crestTints(SceneSpec spec, bool dark, {double strength = 1}) => (
      field: spec.accent.withValues(alpha: (dark ? 0.12 : 0) * strength),
      emblem: dark ? silhouetteColor(spec, true).withValues(alpha: strength) : const Color(0x00000000),
      edge: spec.trim.withValues(alpha: (dark ? 0.45 : 0.55) * strength),
    );

/// Where the shield stands in a scene of [size]: in the middle, its foot behind the ridges.
Rect crestRect(Size size) {
  final h = math.min(size.height * 0.5, size.width * 0.55);
  final w = h * 100 / 120;
  return Rect.fromLTWH((size.width - w) / 2, size.height * 0.16, w, h);
}

/// Paints the shield of [animal] on the scene.
void paintHouseCrest(Canvas canvas, Size size, SceneSpec spec, HouseAnimal animal,
    {required bool dark, required double strength}) {
  if (size.isEmpty) return;
  final rect = crestRect(size);
  final tints = crestTints(spec, dark, strength: strength);
  canvas.save();
  canvas.translate(rect.left, rect.top);
  // The drawing is made in a box of 100 × 120.
  canvas.scale(rect.width / 100);
  final shield = _shield();
  if (tints.field.a > 0) canvas.drawPath(shield, Paint()..color = tints.field);
  final edge = Paint()
    ..style = PaintingStyle.stroke
    ..color = tints.edge;
  canvas.drawPath(_shield(inset: 0.9), edge..strokeWidth = 1.6);
  canvas.drawPath(shield, edge..strokeWidth = 2.4);
  // The animal, each time in one layer at its alpha, so that its parts that overlap are not
  // darker: on a dark page its silhouette with its details cut out, and on any page its
  // outline in the metal.
  const box = Rect.fromLTWH(0, 0, 100, 120);
  if (tints.emblem.a > 0) {
    canvas.saveLayer(box, Paint()..color = Color.fromRGBO(0, 0, 0, tints.emblem.a));
    final mass = Paint()..color = tints.emblem.withValues(alpha: 1);
    _animal(canvas, animal, (solid: mass, detail: _clear(), engraved: false));
    canvas.restore();
  }
  canvas.saveLayer(box, Paint()..color = Color.fromRGBO(0, 0, 0, tints.edge.a));
  final metal = tints.edge.withValues(alpha: 1);
  _animal(canvas, animal, (solid: _line(metal), detail: _line(metal), engraved: true));
  canvas.restore();
  canvas.restore();
}

void _animal(Canvas canvas, HouseAnimal animal, _Pens pens) => switch (animal) {
      HouseAnimal.lion => _lion(canvas, pens),
      HouseAnimal.serpent => _serpent(canvas, pens),
      HouseAnimal.raven => _raven(canvas, pens),
      HouseAnimal.badger => _badger(canvas, pens),
    };

/// How the animal is drawn: [solid] for its shapes, [detail] for its eyes and its markings
/// (cut out of a mass, or lines), and [engraved] true when all of it is lines.
typedef _Pens = ({Paint solid, Paint detail, bool engraved});

Paint _clear() => Paint()..blendMode = BlendMode.clear;

Paint _line(Color color) => Paint()
  ..color = color
  ..style = PaintingStyle.stroke
  ..strokeWidth = 1.3
  ..strokeJoin = StrokeJoin.round
  ..strokeCap = StrokeCap.round;

/// [pen] as a stroke of [width]: in its colour, or cut out.
Paint _stroke(Paint pen, double width) => Paint()
  ..color = pen.color
  ..blendMode = pen.blendMode
  ..style = PaintingStyle.stroke
  ..strokeWidth = width
  ..strokeCap = StrokeCap.round;

/// A heater shield in the box of 100 × 120: a top that bows a little, straight sides, and a
/// point at the foot. [inset] makes it smaller round its middle.
Path _shield({double inset = 1}) {
  final p = Path()
    ..moveTo(0, 8)
    ..quadraticBezierTo(50, -2, 100, 8)
    ..lineTo(100, 55)
    ..cubicTo(100, 88, 72, 106, 50, 120)
    ..cubicTo(28, 106, 0, 88, 0, 55)
    ..close();
  if (inset == 1) return p;
  final m = Matrix4.identity()
    ..translateByDouble(50, 58, 0, 1)
    ..scaleByDouble(inset, inset, 1, 1)
    ..translateByDouble(-50, -58, 0, 1);
  return p.transform(m.storage);
}

/// The lion: a head seen from the front, in a mane of tufts: small round ears, a face that
/// narrows to its muzzle, its eyes, its nose and its mouth.
void _lion(Canvas canvas, _Pens pens) {
  final (:solid, :detail, :engraved) = pens;
  const c = Offset(50, 57);
  final mane = Path();
  const tufts = 14;
  for (var i = 0; i <= tufts * 2; i++) {
    final a = -math.pi / 2 + i * math.pi / tufts;
    final r = i.isEven ? 38.0 : 28.0;
    final p = c + Offset(math.cos(a) * r, math.sin(a) * r * 1.05);
    if (i == 0) {
      mane.moveTo(p.dx, p.dy);
    } else {
      // Each tuft curls a little to the side.
      final b = a - math.pi / tufts * 0.7;
      final mid = c + Offset(math.cos(b) * (r + 3), math.sin(b) * (r + 3) * 1.05);
      mane.quadraticBezierTo(mid.dx, mid.dy, p.dx, p.dy);
    }
  }
  mane.close();
  canvas.drawPath(mane, solid);
  final face = Path()
    ..moveTo(50, 35)
    ..cubicTo(62, 35, 69, 44, 68, 54)
    ..cubicTo(67, 66, 59, 76, 50, 79)
    ..cubicTo(41, 76, 33, 66, 32, 54)
    ..cubicTo(31, 44, 38, 35, 50, 35)
    ..close();
  // A gap between the mane and the face.
  if (!engraved) {
    final m = Matrix4.identity()
      ..translateByDouble(50, 57, 0, 1)
      ..scaleByDouble(1.14, 1.12, 1, 1)
      ..translateByDouble(-50, -57, 0, 1);
    canvas.drawPath(face.transform(m.storage), detail);
  }
  // The ears, half behind the face.
  for (final x in const [36.0, 64.0]) {
    if (engraved) canvas.drawCircle(Offset(x, 38), 4.5, _clear());
    canvas.drawCircle(Offset(x, 38), 4.5, solid);
  }
  if (engraved) canvas.drawPath(face, _clear());
  canvas.drawPath(face, solid);
  // The eyes, slanted.
  for (final s in const [-1.0, 1.0]) {
    canvas.drawPath(
      Path()
        ..moveTo(50 + s * 5, 52)
        ..quadraticBezierTo(50 + s * 9, 47, 50 + s * 13, 49)
        ..quadraticBezierTo(50 + s * 10, 53, 50 + s * 5, 52),
      detail,
    );
  }
  // The nose and the line under it, the mouth and the muzzle.
  canvas.drawPath(
    Path()
      ..moveTo(45, 62)
      ..quadraticBezierTo(50, 60, 55, 62)
      ..lineTo(50, 67)
      ..close(),
    detail,
  );
  final line = _stroke(detail, engraved ? 1.3 : 1.6);
  canvas.drawPath(
    Path()
      ..moveTo(50, 67)
      ..lineTo(50, 71)
      ..moveTo(43, 70)
      ..quadraticBezierTo(46.5, 74, 50, 71)
      ..quadraticBezierTo(53.5, 74, 57, 70),
    line,
  );
  // The line of the brow, down the nose.
  canvas.drawPath(
    Path()
      ..moveTo(46, 44)
      ..quadraticBezierTo(48, 52, 46.5, 60)
      ..moveTo(54, 44)
      ..quadraticBezierTo(52, 52, 53.5, 60),
    _stroke(detail, engraved ? 1.0 : 1.2),
  );
}

/// The serpent: a body in an S that rises to its head, and its forked tongue.
void _serpent(Canvas canvas, _Pens pens) {
  final (:solid, :detail, :engraved) = pens;
  final spine = Path()
    ..moveTo(30, 98)
    ..cubicTo(56, 102, 82, 92, 76, 76)
    ..cubicTo(70, 60, 30, 70, 26, 54)
    ..cubicTo(22, 38, 46, 34, 54, 38);
  canvas.drawPath(spine, _stroke(Paint()..color = solid.color, 9));
  // Engraved: the inside of the body is cut out, and its two sides stay.
  if (engraved) canvas.drawPath(spine, _stroke(_clear(), 6.4));
  // The tail thins to a point.
  canvas.drawPath(
    Path()
      ..moveTo(31, 93.5)
      ..lineTo(18, 97)
      ..lineTo(31, 102.5),
    engraved ? solid : (Paint()..color = solid.color),
  );
  // The head, raised, toward the right.
  canvas.save();
  canvas.translate(62, 34);
  canvas.rotate(-0.35);
  const head = Rect.fromLTWH(-11, -7, 22, 14);
  if (engraved) canvas.drawOval(head, _clear());
  canvas.drawOval(head, solid);
  canvas.drawCircle(const Offset(3, -2.5), 1.8, detail);
  canvas.drawPath(
    Path()
      ..moveTo(10, 1)
      ..lineTo(17, 1)
      ..lineTo(21, -2)
      ..moveTo(17, 1)
      ..lineTo(21, 4),
    _stroke(Paint()..color = solid.color, engraved ? 1.3 : 1.6),
  );
  canvas.restore();
  // Scales: a row of small marks along the back.
  for (final p in const [Offset(70, 82), Offset(52, 66), Offset(32, 58), Offset(36, 44)]) {
    canvas.drawCircle(p, 1.4, detail);
  }
}

/// The raven: a bird seen from the front with its wings spread, its head turned, and a fan
/// of a tail.
void _raven(Canvas canvas, _Pens pens) {
  final (:solid, :detail, :engraved) = pens;
  for (final s in const [-1.0, 1.0]) {
    double x(double v) => 50 + s * v;
    canvas.drawPath(
      Path()
        ..moveTo(x(6), 50)
        ..lineTo(x(40), 26)
        ..lineTo(x(37), 40)
        ..lineTo(x(43), 42)
        ..lineTo(x(35), 52)
        ..lineTo(x(41), 56)
        ..lineTo(x(31), 64)
        ..lineTo(x(35), 68)
        ..lineTo(x(18), 72)
        ..lineTo(x(8), 66)
        ..close(),
      solid,
    );
  }
  // The body and the tail.
  const body = Rect.fromLTWH(39, 42, 22, 40);
  if (engraved) canvas.drawOval(body, _clear());
  canvas.drawOval(body, solid);
  canvas.drawPath(
    Path()
      ..moveTo(44, 81)
      ..lineTo(36, 96)
      ..lineTo(43, 92)
      ..lineTo(50, 99)
      ..lineTo(57, 92)
      ..lineTo(64, 96)
      ..lineTo(56, 81)
      ..close(),
    solid,
  );
  // The head, turned to the right, its beak and its eye.
  if (engraved) canvas.drawCircle(const Offset(50, 36), 9, _clear());
  canvas.drawCircle(const Offset(50, 36), 9, solid);
  canvas.drawPath(
    Path()
      ..moveTo(58, 32)
      ..lineTo(68, 37)
      ..lineTo(58, 40)
      ..close(),
    solid,
  );
  canvas.drawCircle(const Offset(53, 34), 1.8, detail);
  // A line between the wings and the body.
  if (!engraved) canvas.drawOval(body, _stroke(detail, 1.4));
}

/// The badger: a long head seen from the front that narrows to its snout, small ears low
/// on its sides, the pale stripe down its middle and its pale cheeks, and its eyes in the
/// two dark bands between them.
void _badger(Canvas canvas, _Pens pens) {
  final (:solid, :detail, :engraved) = pens;
  for (final x in const [28.0, 72.0]) {
    canvas.drawCircle(Offset(x, 42), 5.5, solid);
    canvas.drawCircle(Offset(x, 42), 2.2, detail);
  }
  final head = Path()
    ..moveTo(50, 98)
    ..cubicTo(42, 96, 27, 72, 27, 54)
    ..cubicTo(27, 38, 38, 29, 50, 29)
    ..cubicTo(62, 29, 73, 38, 73, 54)
    ..cubicTo(73, 72, 58, 96, 50, 98)
    ..close();
  if (engraved) canvas.drawPath(head, _clear());
  canvas.drawPath(head, solid);
  // The pale stripe from the brow to the snout.
  canvas.drawPath(
    Path()
      ..moveTo(44.5, 31)
      ..quadraticBezierTo(50, 29.5, 55.5, 31)
      ..lineTo(52.5, 86)
      ..lineTo(47.5, 86)
      ..close(),
    detail,
  );
  for (final s in const [-1.0, 1.0]) {
    double x(double v) => 50 + s * v;
    // The pale cheek along the side of the head.
    canvas.drawPath(
      Path()
        ..moveTo(x(21), 46)
        ..quadraticBezierTo(x(23), 70, x(8), 88)
        ..quadraticBezierTo(x(16), 70, x(15.5), 48)
        ..close(),
      detail,
    );
    // The eye, in the dark band.
    canvas.drawCircle(Offset(x(9.5), 56), 2.4, detail);
  }
  // The nose, at the end of the snout.
  const nose = Rect.fromLTWH(45, 89, 10, 7);
  if (engraved) canvas.drawOval(nose, _clear());
  canvas.drawOval(nose, solid);
}
