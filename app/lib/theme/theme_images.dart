import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/painting.dart';

import 'argus_theme.dart';
import 'theme_zip.dart';

// The images of an imported theme (docs/themes.md, "Images"): a picture behind the home
// scene, a rocket of its own (still or animated), what the rocket leaves, its burst at the
// lift-off, and a frame round the cards. The images come from the .zip of the theme at the
// import, and from the folder where the app keeps the theme after it. The app decodes the
// images of a palette only when it shows the palette ([PaletteImages.load]).

/// The largest image file in a theme.
const maxThemeImageBytes = 2 * 1024 * 1024;

/// The largest side of a still image.
const maxStillImageSide = 2048;

/// The largest side of a frame of an animation, its most frames, and the most pixels of all
/// its frames together (32 MiB decoded).
const maxAnimationSide = 512;
const maxAnimationFrames = 120;
const maxAnimationPixels = 8 * 1024 * 1024;

/// The most image files in one theme.
const maxThemeImages = 32;

/// The time of the animations of the themes: they all run on one clock.
final Stopwatch themeClock = Stopwatch()..start();

/// The image formats of a theme, by their first bytes: PNG, JPEG, GIF and WebP.
String? imageFormatOf(Uint8List b) {
  bool at(int i, List<int> s) {
    if (b.length < i + s.length) return false;
    for (var k = 0; k < s.length; k++) {
      if (b[i + k] != s[k]) return false;
    }
    return true;
  }

  if (at(0, const [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])) return 'png';
  if (at(0, const [0xFF, 0xD8, 0xFF])) return 'jpeg';
  if (at(0, const [0x47, 0x49, 0x46, 0x38])) return 'gif';
  if (at(0, const [0x52, 0x49, 0x46, 0x46]) && at(8, const [0x57, 0x45, 0x42, 0x50])) return 'webp';
  return null;
}

/// The files of a theme beside its theme.json, by their path in the theme ("images/sky.jpg").
abstract class ThemeFiles {
  bool contains(String path);

  /// The bytes of [path], [maxThemeImageBytes] or fewer. Throws when it cannot.
  Future<Uint8List> read(String path);
}

/// The files of a .zip in memory, under [root] (the folder of theme.json in the zip, or "").
class ZipThemeFiles implements ThemeFiles {
  ZipThemeFiles(this.zip, this.root) : _entries = {for (final e in listZip(zip)) e.name: e};

  final Uint8List zip;
  final String root;
  final Map<String, ZipEntry> _entries;

  @override
  bool contains(String path) => _entries.containsKey('$root$path');

  @override
  Future<Uint8List> read(String path) async {
    final entry = _entries['$root$path'];
    if (entry == null) throw ZipReadException('no $path');
    return readZipEntry(zip, entry, maxBytes: maxThemeImageBytes);
  }
}

/// The files of a theme that the app keeps in [dir].
class DirectoryThemeFiles implements ThemeFiles {
  DirectoryThemeFiles(this.dir);

  final Directory dir;

  File _file(String path) => File('${dir.path}/$path');

  @override
  bool contains(String path) => _file(path).existsSync();

  @override
  Future<Uint8List> read(String path) async {
    final file = _file(path);
    if (await file.length() > maxThemeImageBytes) throw FileSystemException('too large', file.path);
    return file.readAsBytes();
  }
}

/// A decoded image: one frame, or the frames of an animation that loops.
class ThemeImage {
  ThemeImage._(this.frames, this._ends);

  final List<ui.Image> frames;

  /// The end of each frame in the loop, in milliseconds.
  final List<int> _ends;

  bool get animated => frames.length > 1;
  int get width => frames.first.width;
  int get height => frames.first.height;

  /// The frame at [time] of the loop; the first frame when [animate] is false.
  ui.Image frameAt(Duration time, {bool animate = true}) {
    if (!animate || frames.length == 1) return frames.first;
    final t = time.inMilliseconds % _ends.last;
    for (var i = 0; i < _ends.length; i++) {
      if (t < _ends[i]) return frames[i];
    }
    return frames.last;
  }

  static Future<ThemeImage> decode(Uint8List bytes) async {
    final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
    final descriptor = await ui.ImageDescriptor.encoded(buffer);
    final codec = await descriptor.instantiateCodec();
    try {
      final frames = <ui.Image>[];
      final ends = <int>[];
      var end = 0;
      for (var i = 0; i < codec.frameCount; i++) {
        final frame = await codec.getNextFrame();
        frames.add(frame.image);
        // A frame of 0 or 10 ms is shown 100 ms, as the browsers do.
        final ms = frame.duration.inMilliseconds;
        end += ms <= 10 ? 100 : ms;
        ends.add(end);
      }
      return ThemeImage._(frames, ends);
    } finally {
      codec.dispose();
      descriptor.dispose();
      buffer.dispose();
    }
  }
}

/// The size and the frames of an image, without its pixels.
Future<({int width, int height, int frames})> probeImage(Uint8List bytes) async {
  final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
  final descriptor = await ui.ImageDescriptor.encoded(buffer);
  try {
    final codec = await descriptor.instantiateCodec(targetWidth: 1, targetHeight: 1);
    final frames = codec.frameCount;
    codec.dispose();
    return (width: descriptor.width, height: descriptor.height, frames: frames);
  } finally {
    descriptor.dispose();
    buffer.dispose();
  }
}

/// The colours of the first frame of an image at [width] pixels across or fewer, for the
/// contrast of the text over it.
Future<List<Color>> sampleImage(Uint8List bytes, {int width = 32}) async {
  final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
  final descriptor = await ui.ImageDescriptor.encoded(buffer);
  final w = math.min(width, descriptor.width);
  final h = math.max(1, (descriptor.height * w / descriptor.width).round());
  final codec = await descriptor.instantiateCodec(targetWidth: w, targetHeight: h);
  try {
    final image = (await codec.getNextFrame()).image;
    final data = await image.toByteData(format: ui.ImageByteFormat.rawStraightRgba);
    image.dispose();
    final px = data!.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes);
    return [for (var i = 0; i + 3 < px.length; i += 4) Color.fromARGB(px[i + 3], px[i], px[i + 1], px[i + 2])];
  } finally {
    codec.dispose();
    descriptor.dispose();
    buffer.dispose();
  }
}

/// The picture behind the home scene and the chat: [opacity] over the sky, cut to cover it.
class SceneImageSpec {
  const SceneImageSpec(this.path, {this.opacity = 0.5, this.alignment = Alignment.topCenter});
  final String path;
  final double opacity;
  final Alignment alignment;
}

/// The rocket of the theme, drawn in place of the app's. With [moves] false it stands still
/// and fades out at the lift-off.
class RocketImageSpec {
  const RocketImageSpec(this.path, {this.moves = true});
  final String path;
  final bool moves;
}

/// An image of [size] logical pixels on its longer side: what the rocket leaves, or its
/// burst.
class SpriteImageSpec {
  const SpriteImageSpec(this.path, {required this.size});
  final String path;
  final double size;
}

/// A frame round a card, in nine parts: [slice] pixels of each side of the image are its
/// corners and edges, drawn [border] logical pixels wide. The middle of the image is not
/// drawn.
class FrameImageSpec {
  const FrameImageSpec(this.path, {required this.slice, required this.border});
  final String path;
  final int slice;
  final double border;
}

/// The images of one palette of an imported theme, and those of them that are decoded.
class PaletteImages implements PaletteAssets {
  PaletteImages(this.files, {this.scene, this.rocket, this.trail, this.burst, this.frame});

  final ThemeFiles files;
  final SceneImageSpec? scene;
  final RocketImageSpec? rocket;
  final SpriteImageSpec? trail;
  final SpriteImageSpec? burst;
  final FrameImageSpec? frame;

  final Map<String, ThemeImage> _decoded = {};
  Future<void>? _loading;

  /// The paths of the images, each once.
  Set<String> get paths => {
        if (scene != null) scene!.path,
        if (rocket != null) rocket!.path,
        if (trail != null) trail!.path,
        if (burst != null) burst!.path,
        if (frame != null) frame!.path,
      };

  /// The decoded image of [path], or null while it is not (or cannot be) decoded.
  ThemeImage? operator [](String? path) => path == null ? null : _decoded[path];

  @override
  Future<void> load() => _loading ??= () async {
        for (final path in paths) {
          try {
            _decoded[path] = await ThemeImage.decode(await files.read(path));
          } on Object {
            // The app draws its own in the place of an image that it cannot read.
          }
        }
      }();
}

/// The look of a palette with images: the [base] look (null: the rounded look of the app),
/// and the images of the theme in place of its rocket, what the rocket leaves, its burst
/// and its ornaments.
class ImageLook extends PaletteLook {
  const ImageLook(this.base, this.images);

  final PaletteLook? base;
  final PaletteImages images;

  @override
  OutlinedBorder shape(double radius, {BorderSide side = BorderSide.none}) =>
      base?.shape(radius, side: side) ?? super.shape(radius, side: side);

  @override
  OutlinedBorder sheetShape(double radius, {BorderSide side = BorderSide.none}) =>
      base?.sheetShape(radius, side: side) ?? super.sheetShape(radius, side: side);

  @override
  TextStyle? get buttonText => base?.buttonText;

  /// With the rounded look, no edge of the trim: the frame image is the ornament.
  @override
  BorderSide edge(PaletteSpec p) => base?.edge(p) ?? BorderSide.none;

  @override
  BorderSide buttonEdge(PaletteSpec p) => base?.buttonEdge(p) ?? BorderSide.none;

  @override
  void paintOrnaments(Canvas canvas, Size size, Color trim) {
    final spec = images.frame;
    final image = images[spec?.path];
    if (spec == null || image == null) {
      base?.paintOrnaments(canvas, size, trim);
      return;
    }
    // Inside the outline of the card: its corners are round, or those of the look.
    final rect = Offset.zero & size;
    canvas.save();
    canvas.clipPath(shape(cardRadius).getOuterPath(rect));
    paintFrameImage(canvas, rect, image.frames.first, slice: spec.slice, border: spec.border);
    canvas.restore();
  }

  /// The box of the rocket image in the rocket's frame: 72 by 114, the nose at the top, the
  /// end of the flame at the bottom.
  static const rocketBox = Rect.fromLTRB(-36, -48, 36, 66);

  @override
  bool paintRocket(Canvas canvas, {double? flicker, bool animate = false, double opacity = 1}) {
    final image = images[images.rocket?.path];
    if (image == null) return false;
    paintImage(
      canvas: canvas,
      rect: rocketBox,
      image: image.frameAt(themeClock.elapsed, animate: animate),
      fit: BoxFit.contain,
      opacity: opacity.clamp(0.0, 1.0),
      filterQuality: FilterQuality.medium,
    );
    return true;
  }

  @override
  bool get rocketMoves => images.rocket?.moves ?? base?.rocketMoves ?? true;

  @override
  void paintRocketDetails(Canvas canvas, {required Color trim, required Color accent}) =>
      base?.paintRocketDetails(canvas, trim: trim, accent: accent);

  /// Three of the trail image fall away under the rocket and fade, as the smoke does.
  @override
  void paintRocketTrail(Canvas canvas, Offset tail, double phase, {required Color trim, required Color flame}) {
    final spec = images.trail;
    final image = images[spec?.path];
    if (spec == null || image == null) {
      base?.paintRocketTrail(canvas, tail, phase, trim: trim, flame: flame);
      return;
    }
    final frame = image.frameAt(themeClock.elapsed);
    for (var i = 0; i < 3; i++) {
      final p = (phase + i / 3) % 1;
      final size = spec.size * (0.7 + 0.5 * p);
      paintImage(
        canvas: canvas,
        rect: Rect.fromCenter(center: tail + Offset((i - 1) * 6, p * 26), width: size, height: size),
        image: frame,
        fit: BoxFit.contain,
        opacity: 1 - p,
        filterQuality: FilterQuality.medium,
      );
    }
  }

  /// The burst grows and fades as [t] runs.
  @override
  void paintRocketBurst(Canvas canvas, Offset at, double t, {required Color trim, required Color accent}) {
    final spec = images.burst;
    final image = images[spec?.path];
    if (spec == null || image == null) {
      base?.paintRocketBurst(canvas, at, t, trim: trim, accent: accent);
      return;
    }
    final size = spec.size * (0.6 + 0.8 * t);
    paintImage(
      canvas: canvas,
      rect: Rect.fromCenter(center: at, width: size, height: size),
      image: image.frameAt(themeClock.elapsed),
      fit: BoxFit.contain,
      opacity: (1 - t).clamp(0.0, 1.0),
      filterQuality: FilterQuality.medium,
    );
  }

  @override
  void paintRocketRise(Canvas canvas, Offset from, Offset to, double t, {required Color trim}) =>
      base?.paintRocketRise(canvas, from, to, t, trim: trim);
}

/// The drawing of a palette with a scene image: the image over the sky, then the [base]
/// drawing of the app, if any.
class ImageArt extends SceneArtwork {
  const ImageArt(this.base, this.images);

  final SceneArtwork? base;
  final PaletteImages images;

  @override
  void paintBack(Canvas canvas, Size size, SceneSpec spec,
      {required bool dark, required Offset light, required double strength}) {
    final scene = images.scene;
    final image = images[scene?.path];
    if (scene != null && image != null) {
      paintImage(
        canvas: canvas,
        rect: Offset.zero & size,
        image: image.frames.first,
        fit: BoxFit.cover,
        alignment: scene.alignment,
        opacity: (scene.opacity * strength).clamp(0.0, 1.0),
        filterQuality: FilterQuality.medium,
      );
    }
    base?.paintBack(canvas, size, spec, dark: dark, light: light, strength: strength);
  }

  @override
  void paintFront(Canvas canvas, Size size, SceneSpec spec,
          {required bool dark, required double horizon, required double strength}) =>
      base?.paintFront(canvas, size, spec, dark: dark, horizon: horizon, strength: strength);
}

/// Draws the corners and the edges of [image] round [rect]: [slice] pixels of each side of
/// the image, [border] logical pixels wide. The middle is not drawn, so the card shows
/// through it.
void paintFrameImage(Canvas canvas, Rect rect, ui.Image image, {required int slice, required double border}) {
  if (rect.isEmpty) return;
  final w = image.width.toDouble(), h = image.height.toDouble();
  final s = math.min(slice.toDouble(), math.min(w, h) / 2);
  final b = math.min(border, rect.shortestSide / 2);
  final xs = [0.0, s, w - s, w];
  final ys = [0.0, s, h - s, h];
  final dx = [rect.left, rect.left + b, rect.right - b, rect.right];
  final dy = [rect.top, rect.top + b, rect.bottom - b, rect.bottom];
  final paint = Paint()..filterQuality = FilterQuality.medium;
  for (var r = 0; r < 3; r++) {
    for (var c = 0; c < 3; c++) {
      if (r == 1 && c == 1) continue;
      final src = Rect.fromLTRB(xs[c], ys[r], xs[c + 1], ys[r + 1]);
      final dst = Rect.fromLTRB(dx[c], dy[r], dx[c + 1], dy[r + 1]);
      if (src.isEmpty || dst.isEmpty) continue;
      canvas.drawImageRect(image, src, dst, paint);
    }
  }
}
