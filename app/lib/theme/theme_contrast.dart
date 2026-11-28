import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'argus_theme.dart';
import 'argus_tones.dart';

// The contrast that a palette must have, as one function: the app checks an imported theme
// with it (lib/theme/theme_package.dart, docs/themes.md). The same rules as the tests of the
// palettes of the app (home_contrast_test.dart, theme_groups_test.dart).

/// The WCAG contrast ratio between two opaque colours.
double contrastRatio(Color a, Color b) {
  final la = a.computeLuminance();
  final lb = b.computeLuminance();
  return (math.max(la, lb) + 0.05) / (math.min(la, lb) + 0.05);
}

/// The pairs of colours of [p] that do not have their contrast, as "what on where (ratio <
/// minimum)"; empty when the palette is correct. Text needs 4.5:1, an icon that carries
/// meaning alone 3:1. The colours of states (an incoming amount, a fault) are those of the
/// app, so a palette must give them their contrast too.
List<String> paletteContrastProblems(PaletteSpec p) {
  final problems = <String>[];
  void need(String what, Color fg, Color bg, double min) {
    final r = contrastRatio(fg, bg);
    if (r < min) problems.add('$what (${r.toStringAsFixed(2)} < $min)');
  }

  final dark = p.isDark;
  final scene = p.scene;
  final text = <String, Color>{
    'ink': p.ink,
    'muted': p.muted,
    'accentText': p.accentText,
    'the colour of an incoming amount': dark ? mossBright : moss,
    'the colour of a fault': dark ? rustBright : rust,
  };
  final glass = Color.alphaBlend(scene.glassFill, p.background);
  final haze = Color.alphaBlend(scene.haze, scene.sky);
  final grounds = <String, Color>{
    'background': p.background,
    'surface': p.surface,
    'glass on the background': glass,
    'the sheen of the glass': Color.alphaBlend(scene.glassSheen, glass),
    // The home scene, where the balance is.
    'the sky of the scene': scene.sky,
    'the sky as it settles': Color.lerp(scene.sky, p.background, 0.55)!,
    'the haze of the scene': haze,
    'a lit slope': Color.alphaBlend(scene.lit, Color.alphaBlend(scene.haze, scene.ridges[1])),
    for (final (i, ridge) in scene.ridges.indexed) ...{
      'ridge ${i + 1}': ridge,
      'ridge ${i + 1} in the haze': Color.alphaBlend(scene.haze, ridge),
    },
    'glass on the haze': Color.alphaBlend(scene.glassFill, haze),
    'glass on the far ridge': Color.alphaBlend(scene.glassFill, scene.ridges.first),
  };
  for (final MapEntry(key: what, value: fg) in text.entries) {
    for (final MapEntry(key: where, value: bg) in grounds.entries) {
      need('$what on $where', fg, bg, 4.5);
    }
  }
  need('onAccent on accent', p.onAccent, p.accent, 4.5);
  need('heading on background', p.heading, p.background, 4.5);
  need('accentText on the selected tab', p.accentText,
      Color.alphaBlend(p.accent.withValues(alpha: 0.22), p.background), 3);
  for (final ground in [scene.sendTop, scene.sendBottom]) {
    need('the mark on the Send button', scene.onSend, ground, 3);
  }
  final behind = Color.alphaBlend(scene.haze, scene.ridges.first);
  need('the Send button on the scene', scene.sendBottom, behind, 1.6);
  need('the glow of the scene on background', scene.glow, p.background, 2);
  if (p.hasLook) need('trim on background', p.trim, p.background, 1.8);
  return problems;
}

/// The text of [p] over a scene image of [samples] (its colours, from a small copy of it) at
/// [opacity] over the sky: each text colour must have 4.5:1 on every sample, over the sky,
/// over the sky as it settles and in the haze. The worst ratio of each colour that is short
/// of it; empty when the image is correct.
List<String> sceneImageContrastProblems(PaletteSpec p, List<Color> samples, double opacity) {
  final scene = p.scene;
  final bases = [
    scene.sky,
    Color.lerp(scene.sky, p.background, 0.55)!,
    Color.alphaBlend(scene.haze, scene.sky),
  ];
  final grounds = [
    for (final s in samples)
      for (final base in bases) Color.alphaBlend(s.withValues(alpha: s.a * opacity), base),
  ];
  final dark = p.isDark;
  final text = <String, Color>{
    'ink': p.ink,
    'muted': p.muted,
    'accentText': p.accentText,
    'the colour of an incoming amount': dark ? mossBright : moss,
    'the colour of a fault': dark ? rustBright : rust,
  };
  return [
    for (final MapEntry(key: what, value: fg) in text.entries)
      if (grounds.map((g) => contrastRatio(fg, g)).fold<double>(double.infinity, math.min) case final worst
          when worst < 4.5)
        '$what on the image (${worst.toStringAsFixed(2)} < 4.5)',
  ];
}
