import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:argus_wallet/l10n/l10n.dart';
import 'package:argus_wallet/theme/argus_theme.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// Screenshots of real screens for a person to look at, written under
/// `<repo>/ui-renders/` (never committed: the folder ignores itself). Off
/// unless ARGUS_RENDER or ARGUS_UI_RENDERS is set, so an ordinary test run
/// writes nothing. ARGUS_UI_RENDERS may also name another directory.
final renderEnabled =
    Platform.environment['ARGUS_RENDER'] != null || (Platform.environment['ARGUS_UI_RENDERS'] ?? '').isNotEmpty;

const renderBoundaryKey = ValueKey('render-boundary');

/// The phone the renders are drawn for, in logical pixels.
const renderSize = Size(390, 844);
const renderPixelRatio = 2.0;

/// A status bar's worth of inset, as on a real phone.
const _statusBar = 24.0;

final _boundary = GlobalKey();

bool _fontsLoaded = false;

/// The app's own fonts, plus the Material icon font, so renders show text
/// and icons as the phone does rather than test boxes. Also loads Roboto
/// from the Flutter SDK to stand in for the phone's system fallback: the
/// brand fonts have no ≈ or Σ.
Future<void> loadAppFonts() async {
  if (_fontsLoaded) return;
  _fontsLoaded = true;
  final manifest = json.decode(await rootBundle.loadString('FontManifest.json')) as List<dynamic>;
  for (final entry in manifest.cast<Map<String, dynamic>>()) {
    final loader = FontLoader(entry['family'] as String);
    for (final font in (entry['fonts'] as List<dynamic>).cast<Map<String, dynamic>>()) {
      loader.addFont(rootBundle.load(font['asset'] as String));
    }
    await loader.load();
  }
  final roboto = FontLoader('Roboto');
  var any = false;
  for (final name in ['Roboto-Regular.ttf', 'Roboto-Medium.ttf']) {
    final file = _sdkFont(name);
    if (file == null) continue;
    roboto.addFont(Future.value(ByteData.sublistView(file.readAsBytesSync())));
    any = true;
  }
  if (any) await roboto.load();
}

/// The home screens' render tests call it by this name.
Future<void> loadRenderFonts() => loadAppFonts();

File? _sdkFont(String name) {
  final starts = <Directory>[
    if (Platform.environment['FLUTTER_ROOT'] case final root?) Directory('$root/bin/cache'),
    File(Platform.resolvedExecutable).parent,
  ];
  for (final start in starts) {
    for (Directory? dir = start; dir != null; dir = dir.parent.path == dir.path ? null : dir.parent) {
      final candidate = File('${dir.path}/artifacts/material_fonts/$name');
      if (candidate.existsSync()) return candidate;
    }
  }
  return null;
}

/// The app's theme for [palette], with Roboto behind the brand fonts for
/// the glyphs they lack, as the phone's own fallback would be.
ThemeData renderTheme(PaletteSpec palette) => withRenderFallback(argusThemeFor(palette));

/// [theme] with Roboto behind its fonts, for a render of a screen that
/// takes its theme from elsewhere.
ThemeData withRenderFallback(ThemeData theme) =>
    theme.copyWith(textTheme: theme.textTheme.apply(fontFamilyFallback: const ['Roboto']));

/// Pumps [screen] as the whole app on a [renderSize] phone, or [height]
/// tall, with text at [textScale]. Settles every animation unless
/// [settle] is false, for a render of the motion itself; with
/// [reduceMotion], as with the system setting to remove animations.
Future<void> pumpRender(
  WidgetTester tester,
  Widget screen, {
  required PaletteSpec palette,
  double textScale = 1,
  double? height,
  bool settle = true,
  bool reduceMotion = false,
  Locale? locale,
}) async {
  if (locale != null) {
    setAppLocale(locale);
    addTearDown(() => setAppLocale(const Locale('en')));
  }
  tester.view.physicalSize = Size(renderSize.width, height ?? renderSize.height) * renderPixelRatio;
  tester.view.devicePixelRatio = renderPixelRatio;
  tester.view.padding = const FakeViewPadding(top: _statusBar * renderPixelRatio);
  tester.view.viewPadding = const FakeViewPadding(top: _statusBar * renderPixelRatio);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    RepaintBoundary(
      key: _boundary,
      child: MaterialApp(
        debugShowCheckedModeBanner: false,
        locale: locale,
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        theme: renderTheme(palette),
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context).copyWith(textScaler: TextScaler.linear(textScale), disableAnimations: reduceMotion),
          child: child!,
        ),
        home: screen,
      ),
    ),
  );
  if (settle) await tester.pumpAndSettle();
}

/// Re-pumps [screen] tall enough that the scrolling list under [listKey]
/// shows everything, for a render of the whole page. Without [listKey], the
/// first list that scrolls up and down.
Future<void> pumpFullLength(
  WidgetTester tester,
  Widget screen, {
  Key? listKey,
  required PaletteSpec palette,
  double textScale = 1,
  Locale? locale,
}) async {
  final scrollable = listKey != null
      ? find.descendant(of: find.byKey(listKey), matching: find.byType(Scrollable)).first
      : find.byWidgetPredicate((w) => w is Scrollable && axisDirectionToAxis(w.axisDirection) == Axis.vertical).first;
  // The view grows and does not scroll. A scroll would remove the rows that go out of a lazy list, and with them
  // their state (an open section). A lazy list only estimates the extent of the rows that it did not build, thus the
  // view grows by one screen or less at a time, until nothing is left to scroll.
  var height = tester.view.physicalSize.height / tester.view.devicePixelRatio;
  for (var i = 0; i < 40; i++) {
    final position = tester.state<ScrollableState>(scrollable).position;
    final extra = position.maxScrollExtent - position.minScrollExtent;
    if (extra <= 0) break;
    height += extra < renderSize.height ? extra : renderSize.height;
    await pumpRender(tester, screen, palette: palette, textScale: textScale, height: height, locale: locale);
  }
}

/// The looks of the screen gallery ([renderScreen]): the default dark and light palettes, Harbor for a teal
/// accent, and the default dark palette with text at 1.6x, the largest text that the app permits.
/// ARGUS_RENDER_PALETTES can name other palettes by their ids, separated by commas
/// (`ARGUS_RENDER_PALETTES=nord,dracula`). Then the gallery shows each of them at normal text.
final List<(PaletteSpec, double)> galleryLooks = _galleryLooks(Platform.environment['ARGUS_RENDER_PALETTES'] ?? '');

List<(PaletteSpec, double)> _galleryLooks(String setting) {
  final ids = setting.split(',').map((s) => s.trim()).where((s) => s.isNotEmpty).toList();
  if (ids.isEmpty) return const [(watchfulPalette, 1), (ledgerPalette, 1), (harborPalette, 1), (watchfulPalette, 1.6)];
  const known = [...allPalettes, ergoPalette, bitcoinPalette];
  return [
    for (final id in ids)
      (
        known.where((p) => p.id == id).firstOrNull ??
            (throw ArgumentError('ARGUS_RENDER_PALETTES: no palette "$id". The palettes: '
                '${known.map((p) => p.id).join(', ')}')),
        1.0,
      ),
  ];
}

/// The part of a render's file name that tells the look: `watchful-1x`, `harbor-1x`, `watchful-1.6x`.
String lookTag(PaletteSpec palette, double textScale) {
  final scale = textScale == textScale.roundToDouble() ? textScale.toStringAsFixed(0) : '$textScale';
  return '${palette.id}-${scale}x';
}

/// Adds one test for each of [looks] (the [galleryLooks] if null). Each test draws the screen that [build] makes on
/// a [renderSize] phone and saves it as `screens/<name>-<look>.png` ([lookTag]). [name] can have slashes for
/// subfolders: `celaut/chats`.
///
/// [setUp] runs before the screen is pumped: use it to give sample data to fakes and stores. [act] runs after the
/// screen settles: use it to scroll, to open a sheet or to type, before the render. With [fullPage], the test also
/// pumps the screen again, tall enough to show all of its list ([pumpFullLength]; [list] is the key of the list if
/// the first list that scrolls up and down is not the correct one), and saves it as `<name>-<look>-full.png`. With
/// [settle] false, the test pumps some frames and does not wait for the animations to stop, for a screen that
/// animates without end.
///
/// Without ARGUS_RENDER or ARGUS_UI_RENDERS, the tests write nothing. They still fail on a layout error (an
/// overflow), at phone size and at large text. A test with a layout error saves its renders, and then fails with a
/// list of the errors and of the widgets that cause them (`lib/...dart:line`).
void renderScreen(
  String name,
  Widget Function() build, {
  Future<void> Function(WidgetTester tester)? setUp,
  Future<void> Function(WidgetTester tester)? act,
  bool fullPage = false,
  Key? list,
  bool settle = true,
  Locale? locale,
  List<(PaletteSpec, double)>? looks,
}) {
  for (final (palette, textScale) in looks ?? galleryLooks) {
    final tag = lookTag(palette, textScale);
    testWidgets('$name, $tag', (tester) async {
      await setUp?.call(tester);
      final screen = build();
      // The test keeps the errors of the framework (an overflow) until the end. Thus it saves all its renders, and a
      // person can see each error (the yellow and black bar).
      final errors = <FlutterErrorDetails>[];
      final reportError = FlutterError.onError;
      FlutterError.onError = errors.add;
      try {
        await pumpRender(tester, screen, palette: palette, textScale: textScale, settle: settle, locale: locale);
        if (!settle) await tester.pump(const Duration(milliseconds: 500));
        await act?.call(tester);
        if (settle) await tester.pumpAndSettle();
        await saveRender(tester, 'screens/$name-$tag');
        if (fullPage) {
          await pumpFullLength(tester, screen, listKey: list, palette: palette, textScale: textScale, locale: locale);
          await saveRender(tester, 'screens/$name-$tag-full');
        }
        // Removes the screen, so that its timers stop before the test ends.
        await tester.pumpWidget(const SizedBox());
        await tester.pump(const Duration(seconds: 1));
      } finally {
        FlutterError.onError = reportError;
      }
      if (errors.isNotEmpty) fail('Layout errors in $name, $tag:\n${describeLayoutErrors(errors)}');
    });
  }
}

/// One line for each different error in [errors]: the first line of the error, and the place in `lib/` of the widget
/// that causes it, if the error tells it (`lib/ui/celaut/balancer_screen.dart:387`).
String describeLayoutErrors(List<FlutterErrorDetails> errors) {
  final source = RegExp(r'package:argus_wallet/(\S+?\.dart):(\d+)|/app/(lib/\S+?\.dart):(\d+)');
  final lines = <String>{};
  for (final details in errors) {
    final text = details.toString();
    final first = details.exceptionAsString().split('\n').first.trim();
    final cause = text.indexOf('error-causing widget was');
    final match = cause < 0 ? null : source.firstMatch(text.substring(cause));
    final place = match == null
        ? ''
        : match[1] != null
            ? ' (lib/${match[1]}:${match[2]})'
            : ' (${match[3]}:${match[4]})';
    lines.add('- $first$place');
  }
  return lines.join('\n');
}

/// Where renders go, or null when they weren't asked for.
Directory? renderDirectory() {
  if (!renderEnabled) return null;
  final setting = Platform.environment['ARGUS_UI_RENDERS'] ?? '';
  final custom = setting.isNotEmpty && setting != '1' && setting != 'true' && setting != '0';
  final dir = Directory(custom ? setting : '${Directory.current.parent.path}/ui-renders');
  dir.createSync(recursive: true);
  final ignore = File('${dir.path}/.gitignore');
  if (!ignore.existsSync()) ignore.writeAsStringSync('# Screenshots from the render tests\n*\n');
  return dir;
}

Future<void> _writePng(WidgetTester tester, RenderRepaintBoundary boundary, String name, double pixelRatio) async {
  final dir = renderDirectory();
  if (dir == null) return;
  await tester.runAsync(() async {
    final image = await boundary.toImage(pixelRatio: pixelRatio);
    final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
    image.dispose();
    final file = File('${dir.path}/$name.png');
    await file.parent.create(recursive: true);
    await file.writeAsBytes(bytes!.buffer.asUint8List());
  });
}

/// Saves the frame [pumpRender] drew, modal sheets included, as
/// [name].png; a name with slashes lands in subfolders.
Future<void> saveRender(WidgetTester tester, String name) async {
  final boundary = _boundary.currentContext?.findRenderObject();
  if (boundary is! RenderRepaintBoundary || renderDirectory() == null) return;
  // Tests draw shadows as hard solid shapes, so a render would show a
  // ledge under every soft shadow. A render is for a person, so for the
  // one frame it saves, shadows are drawn as the phone draws them. The flag
  // is back before the test ends, as the test binding requires.
  debugDisableShadows = false;
  try {
    _repaintAll(boundary);
    await tester.pump();
    await _writePng(tester, boundary, name, renderPixelRatio);
  } finally {
    debugDisableShadows = true;
    _repaintAll(boundary);
    await tester.pump();
  }
}

void _repaintAll(RenderObject node) {
  node.markNeedsPaint();
  node.visitChildren(_repaintAll);
}

/// The frame on screen now, shadows drawn as on the phone, at [pixelRatio].
Future<ui.Image?> _grab(WidgetTester tester, double pixelRatio) async {
  final boundary = _boundary.currentContext?.findRenderObject();
  if (boundary is! RenderRepaintBoundary) return null;
  debugDisableShadows = false;
  try {
    _repaintAll(boundary);
    await tester.pump();
    return await tester.runAsync(() => boundary.toImage(pixelRatio: pixelRatio));
  } finally {
    debugDisableShadows = true;
    _repaintAll(boundary);
    await tester.pump();
  }
}

/// The frame [pumpRender] drew, beside the part [crop] (in the image's own
/// pixels) of a reference image at [referencePath], scaled to the same
/// height, saved as [name].png: for comparing a screen with the look it is
/// meant to have. Does nothing unless renders were asked for, or when the
/// reference is not on this machine.
Future<void> saveBesideReference(
  WidgetTester tester,
  String name, {
  required String referencePath,
  required Rect crop,
  Color background = const Color(0xFF111111),
}) async {
  final dir = renderDirectory();
  final file = File(referencePath);
  if (dir == null || !file.existsSync()) return;
  final frame = await _grab(tester, renderPixelRatio);
  if (frame == null) return;
  final reference = await tester.runAsync(() async {
    final codec = await ui.instantiateImageCodec(await file.readAsBytes());
    return (await codec.getNextFrame()).image;
  });
  if (reference == null) return;
  const gap = 32.0;
  final height = frame.height.toDouble();
  final refWidth = crop.width * height / crop.height;
  final width = refWidth + frame.width + gap * 3;
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  canvas.drawRect(Rect.fromLTWH(0, 0, width, height + gap * 2), Paint()..color = background);
  canvas.drawImageRect(reference, crop, Rect.fromLTWH(gap, gap, refWidth, height), Paint()..filterQuality = FilterQuality.high);
  canvas.drawImage(frame, Offset(gap * 2 + refWidth, gap), Paint());
  final picture = recorder.endRecording();
  await tester.runAsync(() async {
    final image = await picture.toImage(width.ceil(), (height + gap * 2).ceil());
    final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
    image.dispose();
    final out = File('${dir.path}/$name.png');
    await out.parent.create(recursive: true);
    await out.writeAsBytes(bytes!.buffer.asUint8List());
  });
  picture.dispose();
  frame.dispose();
  reference.dispose();
}

/// A strip of frames of a motion, side by side and captioned with their
/// times, saved as [name].png: one frame at each of [at] (times from now,
/// in order), after [start] sets the motion going. Frames are drawn at
/// half the render's scale, so a strip of six stays a sensible width.
/// Does nothing unless renders were asked for.
Future<void> saveFrameStrip(
  WidgetTester tester,
  String name, {
  required List<Duration> at,
  required Color background,
  required Color caption,
  Future<void> Function()? start,
  Rect? crop,
}) async {
  final dir = renderDirectory();
  if (dir == null) return;
  await start?.call();
  const scale = 1.0;
  final frames = <(Duration, ui.Image)>[];
  var now = Duration.zero;
  for (final time in at) {
    await tester.pump(time - now);
    now = time;
    final image = await _grab(tester, scale);
    if (image != null) frames.add((time, image));
  }
  if (frames.isEmpty) return;
  final source = crop ?? Offset.zero & Size(frames.first.$2.width / scale, frames.first.$2.height / scale);
  const gap = 12.0, label = 28.0;
  final width = frames.length * source.width + (frames.length + 1) * gap;
  final height = source.height + label + gap;
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  canvas.drawRect(Rect.fromLTWH(0, 0, width, height), Paint()..color = background);
  for (final (i, (time, image)) in frames.indexed) {
    final x = gap + i * (source.width + gap);
    canvas.drawImageRect(
      image,
      Rect.fromLTWH(source.left * scale, source.top * scale, source.width * scale, source.height * scale),
      Rect.fromLTWH(x, gap, source.width, source.height),
      Paint()..filterQuality = FilterQuality.high,
    );
    final text = TextPainter(
      text: TextSpan(text: '${time.inMilliseconds} ms', style: TextStyle(fontFamily: bodyFont, fontSize: 14, color: caption)),
      textDirection: TextDirection.ltr,
    )..layout();
    text.paint(canvas, Offset(x + (source.width - text.width) / 2, gap + source.height + 6));
    text.dispose();
  }
  final picture = recorder.endRecording();
  await tester.runAsync(() async {
    final strip = await picture.toImage(width.ceil(), height.ceil());
    final bytes = await strip.toByteData(format: ui.ImageByteFormat.png);
    strip.dispose();
    for (final (_, image) in frames) {
      image.dispose();
    }
    final file = File('${dir.path}/$name.png');
    await file.parent.create(recursive: true);
    await file.writeAsBytes(bytes!.buffer.asUint8List());
  });
  picture.dispose();
}

/// Writes what [renderBoundaryKey] shows to `ui-renders/<name>.png`.
Future<void> renderPng(WidgetTester tester, String name) async {
  if (!renderEnabled) return;
  final boundary = tester.renderObject<RenderRepaintBoundary>(find.byKey(renderBoundaryKey));
  await _writePng(tester, boundary, name, 2);
}
