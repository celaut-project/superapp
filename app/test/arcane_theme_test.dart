import 'dart:math' as math;

import 'dart:ui' as ui;

import 'package:argus_wallet/celaut/cards_effects.dart';
import 'package:argus_wallet/celaut/chat_backgrounds.dart';
import 'package:argus_wallet/l10n/l10n.dart';
import 'package:argus_wallet/theme/arcane.dart' show ArcaneLook;
import 'package:argus_wallet/theme/argus_theme.dart';
import 'package:argus_wallet/theme/argus_tones.dart';
import 'package:argus_wallet/theme/hogwarts_crests.dart';
import 'package:argus_wallet/theme/scene_art.dart';
import 'package:argus_wallet/ui/celaut/cards_look.dart';
import 'package:argus_wallet/ui/celaut/launch_rocket.dart';
import 'package:argus_wallet/ui/celaut/raise_rocket.dart';
import 'package:argus_wallet/ui/home/home_scene.dart';
import 'package:argus_wallet/ui/settings/display_settings_page.dart';
import 'package:argus_wallet/ui/settings/palette_picker_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';

double contrast(Color a, Color b) {
  final la = a.computeLuminance();
  final lb = b.computeLuminance();
  return (math.max(la, lb) + 0.05) / (math.min(la, lb) + 0.05);
}

/// The four house palettes: each house in a dark and a light palette, all in the one
/// arcane look (buttons, cards, the deck's frame and the rocket).
void main() {
  final houses = allPalettes.where((p) => p.group == PaletteGroup.harryPotter).toList();

  test('the four houses and four more of Harry Potter, each in a dark and a light palette', () {
    expect(houses, hasLength(16));
    expect(houses.where((p) => p.isDark), hasLength(8));
    for (final animal in ['lion', 'serpent', 'raven', 'badger', 'hogwarts', 'patronus', 'forest', 'phoenix']) {
      expect(paletteById('${animal}_night', fallback: Brightness.light).isDark, isTrue);
      expect(paletteById('${animal}_day', fallback: Brightness.dark).isDark, isFalse);
    }
    // The standard palettes keep the app's look; the Harry Potter ones share the arcane one.
    expect(allPalettes.where((p) => p.group == PaletteGroup.standard), hasLength(15));
    for (final p in allPalettes.where((p) => p.group == PaletteGroup.standard)) {
      expect(p.look, isNull, reason: p.id);
    }
    for (final p in houses) {
      expect(p.look, isA<ArcaneLook>(), reason: p.id);
    }
  });

  for (final p in houses) {
    test('${p.id}: the shared look in the theme, and labels that read on the buttons', () {
      final theme = argusThemeFor(p);
      final colors = theme.extension<ArgusColors>()!;
      expect(colors.hasLook, isTrue);
      expect(colors.trim, p.trim);
      expect(theme.cardTheme.shape, isA<BeveledRectangleBorder>());
      expect(theme.dialogTheme.shape, isA<BeveledRectangleBorder>());
      final filled = theme.filledButtonTheme.style!.shape!.resolve({})!;
      expect(filled, isA<BeveledRectangleBorder>());
      expect(filled.side.color, p.trim);
      expect(theme.outlinedButtonTheme.style!.side!.resolve({})!.color, p.trim);
      // The label of a filled button, and the accent as text on the page and the cards.
      expect(contrast(p.onAccent, p.accent), greaterThanOrEqualTo(4.5), reason: 'label on a button');
      expect(contrast(p.accentText, p.background), greaterThanOrEqualTo(4.5));
      expect(contrast(p.accentText, p.surface), greaterThanOrEqualTo(4.5));
      expect(contrast(p.heading, p.background), greaterThanOrEqualTo(4.5));
      // The trim shows on the page.
      expect(contrast(p.trim, p.background), greaterThanOrEqualTo(1.8), reason: 'the trim on the page');
    });

    test('${p.id}: the deck\'s card has a frame of the metal and ornaments', () {
      final frame = cardFrameOf(argusThemeFor(p), null, CardsFrames.theme);
      expect(frame.side.color, p.trim);
      expect(frame.ornament, p.trim);
      expect(cardFrameOf(argusThemeFor(p), null, CardsFrames.none).ornament, isNull);
    });
  }

  test('a standard palette keeps the rounded look, no ornaments', () {
    final theme = argusThemeFor(watchfulPalette);
    expect(theme.cardTheme.shape, isA<RoundedRectangleBorder>());
    expect(cardFrameOf(theme, null, CardsFrames.theme).ornament, isNull);
  });

  Widget host(PaletteSpec p, Widget child) =>
      MaterialApp(theme: argusThemeFor(p), home: Scaffold(body: Center(child: child)));

  testWidgets('the rocket of a house wears its metal and leaves sparks', (tester) async {
    await tester.pumpWidget(host(lionNightPalette, const RocketStage()));
    final painter = tester.widget<CustomPaint>(find.byKey(const Key('launch-rocket'))).painter! as RocketPainter;
    expect(painter.trim, lionNightPalette.trim);
    expect(painter.flame, lionNightPalette.accent);
    await tester.pump(const Duration(milliseconds: 300));

    await tester.pumpWidget(host(watchfulPalette, const RocketStage()));
    // The theme changes with an animation of its own.
    await tester.pump(const Duration(seconds: 1));
    final plain = tester.widget<CustomPaint>(find.byKey(const Key('launch-rocket'))).painter! as RocketPainter;
    expect(plain.trim, isNull);
  });

  testWidgets('the raised rocket of an import wears the metal too', (tester) async {
    final stage = GlobalKey<RaiseStageState>();
    await tester.pumpWidget(host(ravenDayPalette, RaiseStage(key: stage)));
    final painter = tester.widget<CustomPaint>(find.byKey(const Key('raise-rocket'))).painter! as RaisePainter;
    expect(painter.trim, ravenDayPalette.trim);
    stage.currentState!.setProgress(0.5);
    await tester.pump(const Duration(milliseconds: 300));
    final done = stage.currentState!.finish();
    await tester.pumpAndSettle();
    await done;
  });

  testWidgets('the launch card of a house is a plaque with ornaments', (tester) async {
    late LaunchRocket rocket;
    await tester.pumpWidget(host(
      badgerNightPalette,
      Builder(
        builder: (context) => TextButton(
          onPressed: () => rocket = LaunchRocket.show(context, name: 'svc'),
          child: const Text('go'),
        ),
      ),
    ));
    await tester.tap(find.text('go'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    final card = tester.widget<Material>(find.byKey(const Key('run-progress')));
    expect(card.shape, isA<BeveledRectangleBorder>());
    expect(find.byType(LookOrnaments), findsOneWidget);
    rocket.dismiss();
    await tester.pump();
  });

  testWidgets('Display: a row for each palette, and the picker in folders, Standard and Harry Potter', (tester) async {
    tester.view.physicalSize = const Size(800, 3200);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(const MaterialApp(
      localizationsDelegates: [
        AppLocalizations.delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ],
      supportedLocales: AppLocalizations.supportedLocales,
      home: DisplaySettingsPage(),
    ));
    await tester.pumpAndSettle();
    // The page shows the palettes in use only, not the cards of all of them.
    expect(find.byKey(const Key('display-dark-palette')), findsOneWidget);
    expect(find.byKey(const Key('display-light-palette')), findsOneWidget);
    expect(find.byType(PaletteTile), findsNothing);

    await tester.tap(find.byKey(const Key('display-dark-palette')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('palette-folder-group:standard')), findsOneWidget);
    expect(find.byKey(const Key('palette-folder-group:harryPotter')), findsOneWidget);
    // The folder of the palette in use is open: the standard dark palettes, no house.
    expect(find.byKey(const Key('palette-watchful')), findsOneWidget);
    expect(find.byKey(Key('palette-${houses.firstWhere((p) => p.isDark).id}')), findsNothing);

    await tester.tap(find.byKey(const Key('palette-folder-group:harryPotter')));
    await tester.pumpAndSettle();
    expect(find.byType(PaletteTile), findsNWidgets(houses.where((p) => p.isDark).length));
  });

  group('the art of the scene', () {
    test('every Harry Potter palette has its own drawing, the standard ones none', () {
      for (final p in allPalettes) {
        if (p.group == PaletteGroup.standard) expect(p.art, isNull, reason: p.id);
        expect(p.scene.art, p.art);
      }
      // The Great Hall alone is for the imported themes: the houses have their shields.
      expect(
        {for (final p in houses) (p.art! as HogwartsArt).scene},
        HogwartsScene.values.toSet()..remove(HogwartsScene.greatHall),
      );
    });

    test('each house has the shield of its animal, by night and by day', () {
      const animals = {'lion': HouseAnimal.lion, 'serpent': HouseAnimal.serpent, 'raven': HouseAnimal.raven,
        'badger': HouseAnimal.badger};
      for (final MapEntry(key: id, value: animal) in animals.entries) {
        for (final when in ['night', 'day']) {
          final p = paletteById('${id}_$when', fallback: Brightness.dark);
          expect(HogwartsArt.houseOf((p.art! as HogwartsArt).scene), animal, reason: p.id);
        }
      }
    });

    test('the text of a house reads over its shield and its animal', () {
      for (final p in houses.where((p) => HogwartsArt.houseOf((p.art! as HogwartsArt).scene) != null)) {
        final scene = p.scene;
        final tints = crestTints(scene, p.isDark);
        final short = <String>[];
        for (final under in [scene.sky, Color.alphaBlend(scene.haze, scene.sky)]) {
          final field = Color.alphaBlend(tints.field, under);
          // A dark page: the silhouette of the animal; a light page has none, only lines.
          final emblem = Color.alphaBlend(tints.emblem, field);
          final text = {
            'ink': p.ink,
            'muted': p.muted,
            'accentText': p.accentText,
            'an incoming amount': p.isDark ? mossBright : moss,
            'a fault': p.isDark ? rustBright : rust,
          };
          for (final MapEntry(key: what, value: fg) in text.entries) {
            final grounds = {'the shield': field, 'the animal': emblem};
            for (final MapEntry(key: where, value: bg) in grounds.entries) {
              if (contrast(fg, bg) < 4.5) short.add('$what on $where (${contrast(fg, bg).toStringAsFixed(2)})');
            }
          }
        }
        expect(short, isEmpty, reason: p.id);
      }
    });

    for (final p in allPalettes) {
      test('${p.id}: the home scene and the chat background paint', () {
        final recorder = ui.PictureRecorder();
        final canvas = Canvas(recorder);
        ScenePainter(
          spec: p.scene,
          page: p.background,
          light: SceneLight.eclipse,
          lightAt: const Offset(90, 110),
          lightRadius: 70,
          dark: p.isDark,
        ).paint(canvas, const Size(390, 420));
        paintChatThemeBackground(canvas, const Size(390, 700), p.scene, dark: p.isDark);
        ChatBackgroundPainter('theme', p.isDark, scene: p.scene).paint(canvas, const Size(72, 96));
        // An empty size paints nothing and does not throw.
        paintSceneArtBack(canvas, Size.zero, p.scene, dark: p.isDark, light: Offset.zero);
        paintSceneArtFront(canvas, Size.zero, p.scene, dark: p.isDark);
        recorder.endRecording().dispose();
      });
    }

    test('the chat offers the theme\'s background, with its name', () {
      expect(chatBackgrounds.map((b) => b.id), contains('theme'));
      // Without a theme it paints nothing.
      const ChatBackgroundPainter('theme', true).paint(Canvas(ui.PictureRecorder()), const Size(10, 10));
    });
  });
}
