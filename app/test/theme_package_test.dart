import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:archive/archive.dart';
import 'package:argus_wallet/l10n/l10n.dart';
import 'package:argus_wallet/theme/argus_theme.dart';
import 'package:argus_wallet/theme/theme_contrast.dart';
import 'package:argus_wallet/theme/theme_controller.dart';
import 'package:argus_wallet/theme/theme_images.dart';
import 'package:argus_wallet/theme/theme_library.dart';
import 'package:argus_wallet/theme/theme_package.dart';
import 'package:argus_wallet/theme/theme_zip.dart';
import 'package:argus_wallet/ui/settings/palette_picker_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// The example theme of the format (docs/themes.md), with its images.
const exampleDir = '../docs/themes/example';
final String exampleText = File('$exampleDir/theme.json').readAsStringSync();

/// The images of the example theme, by their path in it.
final Map<String, List<int>> exampleImages = {
  for (final f in Directory('$exampleDir/images').listSync().whereType<File>())
    'images/${f.uri.pathSegments.last}': f.readAsBytesSync(),
};

/// The example theme as JSON without its images: a theme.json alone can be imported.
Map<String, dynamic> example() {
  final json = jsonDecode(exampleText) as Map<String, dynamic>;
  for (final p in json['palettes'] as List) {
    (p as Map).remove('images');
  }
  return json;
}

/// The example theme as JSON, with its images.
Map<String, dynamic> exampleWithImages() => jsonDecode(exampleText) as Map<String, dynamic>;

/// A .zip of [json] (the example theme by default) and the images of the example, and
/// [extra] files.
Uint8List exampleZip({Map<String, dynamic>? json, Map<String, List<int>> extra = const {}}) => zipOf({
      'theme.json': json == null ? utf8.encode(exampleText) : utf8.encode(jsonEncode(json)),
      ...exampleImages,
      ...extra,
    });

/// A PNG of [width] × [height] in [color].
Future<Uint8List> png(int width, int height, Color color) async {
  final recorder = ui.PictureRecorder();
  Canvas(recorder).drawRect(Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()), Paint()..color = color);
  final image = await recorder.endRecording().toImage(width, height);
  final data = await image.toByteData(format: ui.ImageByteFormat.png);
  image.dispose();
  return data!.buffer.asUint8List();
}

Future<ThemeImportException> failureOf(Future<void> Function() f) async {
  try {
    await f();
  } on ThemeImportException catch (e) {
    return e;
  }
  fail('no ThemeImportException');
}

Uint8List jsonBytes(Object json) => Uint8List.fromList(utf8.encode(jsonEncode(json)));

/// A .zip of [files], made by another zip writer than the reader of the app.
Uint8List zipOf(Map<String, List<int>> files, {bool compress = true}) {
  final archive = Archive();
  for (final MapEntry(key: name, value: bytes) in files.entries) {
    final file = ArchiveFile.bytes(name, bytes);
    if (!compress) file.compression = CompressionType.none;
    archive.add(file);
  }
  return Uint8List.fromList(ZipEncoder().encode(archive));
}

ThemeImportException failure(void Function() f) {
  try {
    f();
  } on ThemeImportException catch (e) {
    return e;
  }
  fail('no ThemeImportException');
}

void main() {
  group('theme.json', () {
    test('the example theme of docs/themes.md imports', () {
      final theme = decodeThemeFile(exampleZip());
      expect(theme.id, 'dusk');
      expect(theme.author, 'Celaut');
      expect(theme.palettes.map((p) => p.id), ['theme:dusk/night', 'theme:dusk/day']);
      final night = theme.palettes.first;
      expect(night.isDark, isTrue);
      expect(night.group, PaletteGroup.imported);
      expect(night.themeId, 'dusk');
      expect(night.background, const Color(0xFF14101C));
      expect(night.sceneGlow, 0.6);
      // Its images, over the rounded look and no drawing of the app.
      final look = night.look! as ImageLook;
      expect(look.base, isNull);
      expect((night.art! as ImageArt).base, isNull);
      final images = night.assets! as PaletteImages;
      expect(
        images.paths,
        {'images/sky.jpg', 'images/ufo.webp', 'images/spark.png', 'images/burst.gif', 'images/frame.png'},
      );
      expect(images.rocket!.moves, isTrue);
      expect(images.frame!.slice, 40);
      expect(images.frame!.border, 20);
      expect(images.scene!.opacity, 0.8);
      final day = theme.palettes.last;
      expect(day.isDark, isFalse);
      expect(day.look, themeLooks['cyberpunk']);
      expect(day.art, isNotNull);
      expect(day.assets, isNull);
      expect(day.heading, const Color(0xFF3D2A55));
      // The theme gives the app a whole theme.
      expect(argusThemeFor(day).extension<ArgusColors>()!.look, day.look);
    });

    test('the names in the language of the app', () {
      final theme = parseThemeManifest(jsonEncode(example()));
      expect(theme.name, 'Dusk');
      expect(theme.palettes.first.name, 'Dusk Night');
      setAppLocale(const Locale('es'));
      addTearDown(() => setAppLocale(const Locale('en')));
      expect(theme.name, 'Crepúsculo');
      expect(theme.palettes.first.name, 'Crepúsculo noche');
      expect(theme.palettes.first.hint, 'Ciruela, acento ámbar');
    });

    test('docs/themes.md lists every look and every drawing of the app', () {
      final doc = File('../docs/themes.md').readAsStringSync();
      for (final id in [...themeLooks.keys, ...themeArts.keys]) {
        expect(doc, contains('`$id`'), reason: id);
      }
      for (final key in themeColorKeys) {
        expect(doc, contains('| `$key` |'), reason: key);
      }
      expect(doc, contains('(format $themeFormatVersion)'));
      for (final slot in ['scene', 'rocket', 'trail', 'burst', 'frame']) {
        expect(doc, contains('| `$slot` |'), reason: slot);
      }
    });

    test('the palettes of the app have the contrast that an imported theme must have', () {
      // Three standard palettes are older than the rule of 4.5:1 for the label on a button
      // (the groups have it, theme_groups_test.dart); an imported palette must have 4.5:1.
      const known = {
        'parchment': ['onAccent on accent (3.77 < 4.5)'],
        'apple_light': ['onAccent on accent (4.02 < 4.5)'],
        'solarized': ['onAccent on accent (4.08 < 4.5)'],
      };
      for (final p in allPalettes) {
        expect(paletteContrastProblems(p), known[p.id] ?? isEmpty, reason: p.id);
      }
    });

    test('an unknown field is ignored', () {
      final json = example()..['x-preview'] = 'preview.png';
      (json['palettes'] as List).first['future'] = {'a': 1};
      expect(parseThemeManifest(jsonEncode(json)).palettes, hasLength(2));
    });

    final cases = <String, (void Function(Map<String, dynamic>), ThemeImportError, String)>{
      'a newer format': ((j) => j['format'] = 2, ThemeImportError.newerFormat, '2'),
      'no id': ((j) => j.remove('id'), ThemeImportError.invalid, r'$.id: is missing'),
      'a bad id': ((j) => j['id'] = 'Dusk Theme', ThemeImportError.invalid, r'$.id'),
      'no palettes': ((j) => j['palettes'] = [], ThemeImportError.invalid, r'$.palettes'),
      'a long name': ((j) => j['name'] = 'x' * 41, ThemeImportError.invalid, r'$.name'),
      'a missing colour': (
        (j) => (j['palettes'][0]['colors'] as Map).remove('ink'),
        ThemeImportError.invalid,
        r'$.palettes[0].colors.ink: is missing',
      ),
      'a colour with alpha': (
        (j) => j['palettes'][1]['colors']['accent'] = '#80A4511A',
        ThemeImportError.invalid,
        r'$.palettes[1].colors.accent',
      ),
      'a bad brightness': ((j) => j['palettes'][0]['brightness'] = 'dim', ThemeImportError.invalid, 'brightness'),
      'an unknown look': ((j) => j['palettes'][0]['look'] = 'steampunk', ThemeImportError.invalid, '"steampunk"'),
      'an unknown drawing': ((j) => j['palettes'][0]['art'] = 'cyberpunk.mars', ThemeImportError.invalid, 'art'),
      'a glow out of range': ((j) => j['palettes'][0]['sceneGlow'] = 1.5, ThemeImportError.invalid, 'sceneGlow'),
      'two palettes with one id': (
        (j) => j['palettes'][1]['id'] = 'night',
        ThemeImportError.invalid,
        r'$.palettes[1].id',
      ),
      'a bad language code': ((j) => j['names'] = {'Spanish': 'x'}, ThemeImportError.invalid, r'$.names.Spanish'),
      'grey text on the page': (
        (j) => j['palettes'][0]['colors']['muted'] = '#4A4458',
        ThemeImportError.contrast,
        'muted on background',
      ),
      'a label that does not read on the accent': (
        (j) => j['palettes'][1]['colors']['onAccent'] = '#C46A30',
        ThemeImportError.contrast,
        'onAccent on accent',
      ),
    };
    for (final MapEntry(key: what, value: (change, error, detail)) in cases.entries) {
      test('refuses $what', () {
        final json = example();
        change(json);
        final e = failure(() => parseThemeManifest(jsonEncode(json)));
        expect(e.error, error);
        expect(e.detail, contains(detail));
      });
    }

    test('refuses a file that is not JSON', () {
      final notJson = Uint8List.fromList(utf8.encode('format: 1'));
      expect(failure(() => decodeThemeFile(notJson)).error, ThemeImportError.unreadable);
      expect(failure(() => decodeThemeFile(Uint8List.fromList([0xFF, 0xFE, 0x00]))).error, ThemeImportError.unreadable);
      expect(failure(() => parseThemeManifest('[1, 2]')).error, ThemeImportError.invalid);
    });

    test('reads theme.json with a byte order mark', () {
      final bytes = Uint8List.fromList([0xEF, 0xBB, 0xBF, ...jsonBytes(example())]);
      expect(decodeThemeFile(bytes).id, 'dusk');
    });
  });

  group('the .zip', () {
    final manifest = jsonBytes(example());

    test('theme.json at the root, compressed or stored', () {
      expect(decodeThemeFile(zipOf({'theme.json': manifest, 'README.md': utf8.encode('# Dusk')})).id, 'dusk');
      expect(decodeThemeFile(zipOf({'theme.json': manifest}, compress: false)).id, 'dusk');
    });

    test('theme.json in the one folder of the zip, and the folder of macOS ignored', () {
      final zip = zipOf({'dusk/theme.json': manifest, '__MACOSX/dusk/._theme.json': [0, 1, 2]});
      expect(decodeThemeFile(zip).id, 'dusk');
    });

    test('no theme.json, or two folders with one each', () {
      expect(failure(() => decodeThemeFile(zipOf({'README.md': [65]}))).error, ThemeImportError.noManifest);
      final two = zipOf({'a/theme.json': manifest, 'b/theme.json': manifest});
      expect(failure(() => decodeThemeFile(two)).error, ThemeImportError.noManifest);
    });

    test('a theme.json that inflates past the limit stops at the limit', () {
      // 8 MiB of spaces deflate to a few kilobytes.
      final bomb = zipOf({'theme.json': Uint8List(8 * 1024 * 1024)..fillRange(0, 8 * 1024 * 1024, 0x20)});
      expect(bomb.length, lessThan(maxThemeFileBytes));
      final entry = listZip(bomb).single;
      expect(() => readZipEntry(bomb, entry, maxBytes: maxThemeManifestBytes), throwsA(isA<ZipReadException>()));
      expect(failure(() => decodeThemeFile(bomb)).error, ThemeImportError.tooLarge);
    });

    test('a damaged zip', () {
      final zip = zipOf({'theme.json': manifest}, compress: false);
      // A byte of the data of theme.json: its CRC-32 differs.
      final at = latin1.decode(zip).indexOf('"palettes"');
      expect(at, greaterThan(0));
      final damaged = Uint8List.fromList(zip)..[at + 2] ^= 0x01;
      expect(failure(() => decodeThemeFile(damaged)).error, ThemeImportError.unreadable);
      final half = Uint8List.fromList(zip.sublist(0, zip.length ~/ 2));
      expect(failure(() => decodeThemeFile(half)).error, ThemeImportError.unreadable);
    });

    test('a file larger than 8 MiB', () {
      final big = Uint8List(maxThemeFileBytes + 1);
      expect(failure(() => decodeThemeFile(big)).error, ThemeImportError.tooLarge);
    });

    test('the CRC-32 is the one of zip', () {
      expect(crc32(utf8.encode('123456789')), 0xCBF43926);
    });
  });

  group('the library and the choice of the user', () {
    setUp(() {
      SharedPreferences.setMockInitialValues({});
      themeLibrary.reset();
      themeLibrary.rootForTests = Directory.systemTemp.createTempSync('themes');
    });
    tearDown(() => themeLibrary.rootForTests!.deleteSync(recursive: true));

    test('import, keep, update and remove a theme', () async {
      final first = await themeLibrary.install(jsonBytes(example()));
      expect(first.replaced, isFalse);
      expect(themeLibrary.palettes, hasLength(2));

      // At the next start the app reads the theme again.
      themeLibrary.reset();
      await themeLibrary.load();
      expect(themeLibrary.packageById('dusk')?.name, 'Dusk');

      final json = example()..['name'] = 'Dusk 2';
      final second = await themeLibrary.install(jsonBytes(json));
      expect(second.replaced, isTrue);
      expect(themeLibrary.packages.single.name, 'Dusk 2');

      await themeLibrary.remove('dusk');
      expect(themeLibrary.packages, isEmpty);
      themeLibrary.reset();
      await themeLibrary.load();
      expect(themeLibrary.packages, isEmpty);
    });

    test('a theme that the app refuses now goes out of the list, and the others stay', () async {
      await themeLibrary.install(jsonBytes(example()..['id'] = 'old'));
      await themeLibrary.install(jsonBytes(example()));
      // A newer app, or a damaged folder, refuses the first theme.
      final root = themeLibrary.rootForTests!.path;
      File('$root/old/theme.json').writeAsStringSync(jsonEncode(example()..['id'] = 'old'..['format'] = 9));
      themeLibrary.reset();
      await themeLibrary.load();
      expect(themeLibrary.packages.map((t) => t.id), ['dusk']);
    });

    test('there is a limit to the imported themes', () async {
      for (var i = 0; i < maxImportedThemes; i++) {
        await themeLibrary.install(jsonBytes(example()..['id'] = 'dusk$i'));
      }
      expect(() => themeLibrary.install(jsonBytes(example())), throwsA(isA<ThemeLibraryFullException>()));
      // A theme that is in the list already can still be updated.
      expect((await themeLibrary.install(jsonBytes(example()..['id'] = 'dusk0'))).replaced, isTrue);
    });

    test('the palette in use goes back to the default when its theme goes, and comes back with it', () async {
      final theme = (await themeLibrary.install(jsonBytes(example()))).theme;
      await themeController.load();
      await themeController.setDarkPalette(theme.palettes.first);
      expect(themeController.darkPalette.id, 'theme:dusk/night');

      // The app starts again: the choice resolves to the imported palette.
      themeLibrary.reset();
      await themeController.load();
      expect(themeController.darkPalette.id, 'theme:dusk/night');

      await themeLibrary.remove('dusk');
      expect(themeController.darkPalette, watchfulPalette);
      await themeLibrary.install(jsonBytes(example()));
      expect(themeController.darkPalette.id, 'theme:dusk/night');

      await themeController.setDarkPalette(watchfulPalette);
    });
  });

  group('the images', () {
    setUp(() {
      SharedPreferences.setMockInitialValues({});
      themeLibrary.reset();
      themeLibrary.rootForTests = Directory.systemTemp.createTempSync('themes');
    });
    tearDown(() => themeLibrary.rootForTests!.deleteSync(recursive: true));

    test('the example theme imports with its images, and keeps only them', () async {
      final r = await themeLibrary.install(exampleZip(extra: {'README.md': utf8.encode('# Dusk')}));
      final dir = Directory('${themeLibrary.rootForTests!.path}/dusk');
      final kept = dir.listSync(recursive: true).whereType<File>().map((f) => f.path.substring(dir.path.length + 1));
      expect(kept.toSet(), {'theme.json', ...exampleImages.keys});

      // The images are decoded when the app shows the palette, not at the import.
      final night = r.theme.palettes.first;
      final images = night.assets! as PaletteImages;
      expect(images['images/ufo.webp'], isNull);
      await themeController.load();
      await themeController.setDarkPalette(night);
      expect(themeController.darkPalette, same(night));
      final ufo = images['images/ufo.webp']!;
      expect(ufo.animated, isTrue);
      expect(ufo.frames, hasLength(12));
      expect((ufo.width, ufo.height), (144, 228));
      // The frames follow the clock: 80 ms each, in a loop.
      expect(ufo.frameAt(Duration.zero), same(ufo.frames[0]));
      expect(ufo.frameAt(const Duration(milliseconds: 170)), same(ufo.frames[2]));
      expect(ufo.frameAt(const Duration(milliseconds: 960 + 85)), same(ufo.frames[1]));
      expect(ufo.frameAt(const Duration(milliseconds: 170), animate: false), same(ufo.frames[0]));
      expect(images['images/burst.gif']!.frames, hasLength(8));
      expect(images['images/sky.jpg']!.animated, isFalse);
      await themeController.setDarkPalette(watchfulPalette);
    });

    test('a theme in a folder of the zip finds its images beside its theme.json', () async {
      final zip = zipOf({
        'dusk/theme.json': utf8.encode(exampleText),
        for (final MapEntry(:key, :value) in exampleImages.entries) 'dusk/$key': value,
      });
      expect((await themeLibrary.install(zip)).theme.imagePaths, hasLength(5));
    });

    test('the images draw in place of the rocket, the trail, the burst, the frame and over the sky', () async {
      final theme = (await themeLibrary.install(exampleZip())).theme;
      final night = theme.palettes.first;
      final look = night.look!;
      final recorder = ui.PictureRecorder();
      final canvas = Canvas(recorder);
      // Not decoded yet: the app draws its own rocket.
      expect(look.paintRocket(canvas), isFalse);
      await night.assets!.load();
      expect(look.paintRocket(canvas, animate: true, opacity: 0.5), isTrue);
      expect(look.rocketMoves, isTrue);
      for (final t in const [0.0, 0.35, 1.0]) {
        look.paintRocketTrail(canvas, const Offset(48, 117), t, trim: night.trim, flame: night.accent);
        look.paintRocketBurst(canvas, const Offset(48, 113), t, trim: night.trim, accent: night.accent);
      }
      for (final size in const [Size.zero, Size(10, 10), Size(72, 96), Size(390, 700)]) {
        look.paintOrnaments(canvas, size, night.trim);
        night.art!.paintBack(canvas, size, night.scene, dark: true, light: Offset.zero, strength: 1);
        night.art!.paintFront(canvas, size, night.scene, dark: true, horizon: 0.6, strength: 1);
      }
      recorder.endRecording().dispose();
      // The rounded look stays plain: no edge of the trim round the panels.
      expect(look.edge(night), BorderSide.none);
      expect(argusThemeFor(night).extension<ArgusColors>()!.look, same(look));
    });

    test('a rocket that stands still', () async {
      final json = exampleWithImages();
      json['palettes'][0]['images']['rocket']['motion'] = 'still';
      final night = decodeThemeFile(exampleZip(json: json)).palettes.first;
      expect(night.look!.rocketMoves, isFalse);
    });

    test('the frame draws its corners and edges, not its middle', () async {
      final image = await (() async {
        final bytes = await png(30, 30, const Color(0xFFFF0000));
        final codec = await ui.instantiateImageCodec(bytes);
        return (await codec.getNextFrame()).image;
      })();
      final recorder = ui.PictureRecorder();
      paintFrameImage(Canvas(recorder), const Rect.fromLTWH(0, 0, 100, 60), image, slice: 10, border: 8);
      final picture = recorder.endRecording();
      final out = await picture.toImage(100, 60);
      final data = (await out.toByteData(format: ui.ImageByteFormat.rawStraightRgba))!;
      int alphaAt(int x, int y) => data.getUint8((y * 100 + x) * 4 + 3);
      expect(alphaAt(2, 2), 255, reason: 'a corner');
      expect(alphaAt(50, 3), 255, reason: 'an edge');
      expect(alphaAt(50, 30), 0, reason: 'the middle');
    });

    // What to change in theme.json and the files to add to the zip; the error and its detail.
    final bad = <String, (void Function(Map<String, dynamic>, Map<String, List<int>>), ThemeImportError, String)>{
      'an image that is not in the zip': (
        (j, _) => j['palettes'][0]['images']['trail']['image'] = 'images/nothing.png',
        ThemeImportError.invalid,
        r'$.palettes[0].images.trail.image: "images/nothing.png" is not in the .zip',
      ),
      'a path out of the theme': (
        (j, _) => j['palettes'][0]['images']['trail']['image'] = '../spark.png',
        ThemeImportError.invalid,
        'must be a path in the .zip',
      ),
      'a file that is not an image': (
        (j, x) {
          j['palettes'][0]['images']['trail']['image'] = 'images/text.png';
          x['images/text.png'] = utf8.encode('not an image');
        },
        ThemeImportError.invalid,
        'is not a PNG, JPEG, GIF or WebP image',
      ),
      'an animation behind the scene': (
        (j, _) => j['palettes'][0]['images']['scene']['image'] = 'images/ufo.webp',
        ThemeImportError.invalid,
        'must be a still image',
      ),
      'a slice larger than half the frame': (
        (j, _) => j['palettes'][0]['images']['frame']['slice'] = 70,
        ThemeImportError.invalid,
        '"slice" 70',
      ),
      'a border too wide for the texts of a card': (
        (j, _) => j['palettes'][0]['images']['frame']['border'] = 30,
        ThemeImportError.invalid,
        r'$.palettes[0].images.frame.border',
      ),
      'an unknown motion': (
        (j, _) => j['palettes'][0]['images']['rocket']['motion'] = 'spin',
        ThemeImportError.invalid,
        'motion',
      ),
    };
    for (final MapEntry(key: what, value: (change, error, detail)) in bad.entries) {
      test('refuses $what', () async {
        final json = exampleWithImages();
        final extra = <String, List<int>>{};
        change(json, extra);
        final e = await failureOf(() => themeLibrary.install(exampleZip(json: json, extra: extra)));
        expect(e.error, error);
        expect(e.detail, contains(detail));
        expect(themeLibrary.packages, isEmpty);
      });
    }

    test('refuses images in a theme.json alone', () {
      final e = failure(() => decodeThemeFile(jsonBytes(exampleWithImages())));
      expect(e.detail, contains('needs a .zip'));
    });

    test('refuses an image that is too large, in bytes or in pixels', () async {
      final json = exampleWithImages();
      json['palettes'][0]['images']['trail']['image'] = 'images/big.png';
      final huge = await png(maxStillImageSide + 1, 8, const Color(0xFF000000));
      var e = await failureOf(() => themeLibrary.install(exampleZip(json: json, extra: {'images/big.png': huge})));
      expect(e.detail, contains('is 2049 × 8'));

      final heavy = Uint8List(maxThemeImageBytes + 1)..setAll(0, await png(8, 8, const Color(0xFF000000)));
      final zip = zipOf({'theme.json': utf8.encode(jsonEncode(json)), ...exampleImages, 'images/big.png': heavy},
          compress: false);
      e = await failureOf(() => themeLibrary.install(zip));
      expect(e.error, ThemeImportError.tooLarge);
    });

    test('refuses a scene image that the text cannot be read on', () async {
      final json = exampleWithImages();
      json['palettes'][0]['images']['scene']['image'] = 'images/white.png';
      final white = await png(64, 32, const Color(0xFFFFFFFF));
      final e = await failureOf(() => themeLibrary.install(exampleZip(json: json, extra: {'images/white.png': white})));
      expect(e.error, ThemeImportError.contrast);
      expect(e.detail, contains('ink on the image'));
      // Faint enough, it reads.
      json['palettes'][0]['images']['scene']['opacity'] = 0.05;
      await themeLibrary.install(exampleZip(json: json, extra: {'images/white.png': white}));
    });

    test('the theme reads its images from its folder after a restart, and its folder goes with it', () async {
      await themeLibrary.install(exampleZip());
      themeLibrary.reset();
      await themeLibrary.load();
      final night = themeLibrary.packages.single.palettes.first;
      await night.assets!.load();
      expect((night.assets! as PaletteImages)['images/frame.png'], isNotNull);
      await themeLibrary.remove('dusk');
      expect(Directory('${themeLibrary.rootForTests!.path}/dusk').existsSync(), isFalse);
    });
  });

  testWidgets('the picker: a folder for an imported theme, and its removal', (tester) async {
    SharedPreferences.setMockInitialValues({});
    themeLibrary.reset();
    themeLibrary.rootForTests = Directory.systemTemp.createTempSync('themes');
    addTearDown(() => themeLibrary.rootForTests!.deleteSync(recursive: true));
    await tester.runAsync(() async {
      await themeLibrary.install(jsonBytes(example()));
      await themeController.load();
    });
    tester.view.physicalSize = const Size(412, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(const MaterialApp(
      localizationsDelegates: [
        AppLocalizations.delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ],
      supportedLocales: AppLocalizations.supportedLocales,
      home: PalettePickerPage(brightness: Brightness.light),
    ));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('palette-folder-theme:dusk')));
    await tester.pumpAndSettle();
    expect(find.text('By Celaut · Version 1.0.0'), findsOneWidget);
    expect(find.byType(PaletteTile), findsOneWidget);
    await tester.tap(find.byKey(const Key('palette-theme:dusk/day')));
    await tester.pumpAndSettle();
    expect(themeController.lightPalette.id, 'theme:dusk/day');

    await tester.tap(find.byKey(const Key('palette-theme-remove')));
    await tester.pumpAndSettle();
    await tester.runAsync(() async {
      await tester.tap(find.widgetWithText(FilledButton, 'Remove'));
      await tester.pump();
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pumpAndSettle();
    expect(themeLibrary.packages, isEmpty);
    expect(themeController.lightPalette, ledgerPalette);
    expect(find.byKey(const Key('palette-folder-theme:dusk')), findsNothing);
    // The folder of the palette in use opens.
    expect(find.byKey(const Key('palette-ledger')), findsOneWidget);
  });
}
