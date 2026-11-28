import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../l10n/l10n.dart';
import 'arcane.dart' show arcaneLook;
import 'argus_theme.dart';
import 'groups/christmas_art.dart';
import 'groups/christmas_look.dart';
import 'groups/cyberpunk_art.dart';
import 'groups/cyberpunk_look.dart';
import 'groups/gta_art.dart';
import 'groups/gta_look.dart';
import 'groups/marvel_art.dart';
import 'groups/marvel_look.dart';
import 'scene_art.dart';
import 'theme_contrast.dart';
import 'theme_images.dart';
import 'theme_zip.dart';

// A theme that the user imports: a .zip with a theme.json, or the theme.json alone. The
// format is in docs/themes.md; keep the two the same. A theme has no code: its palettes are
// colours, they take a look and a drawing of the app by their ids ([themeLooks],
// [themeArts]), and images of the .zip in some places of the app (lib/theme/theme_images.dart).

/// The version of the format of theme.json that the app reads.
const themeFormatVersion = 1;

/// The largest file that the app imports (the .zip or the theme.json).
const maxThemeFileBytes = 8 * 1024 * 1024;

/// The largest theme.json.
const maxThemeManifestBytes = 64 * 1024;

/// The most palettes in one theme.
const maxThemePalettes = 16;

/// The looks that a palette of a theme can take, by id: the app's rounded look, or the look
/// of one of the groups of the app (lib/theme/groups/).
const Map<String, PaletteLook?> themeLooks = {
  'rounded': null,
  'harryPotter': arcaneLook,
  'christmas': christmasLook,
  'gta': streetLook,
  'marvel': comicLook,
  'cyberpunk': neonLook,
};

/// The drawings over the home scene that a palette of a theme can take, by id: none, or a
/// scene of a group, as "group.scene" ("cyberpunk.netrunner").
final Map<String, SceneArtwork?> themeArts = {
  'none': null,
  for (final s in HogwartsScene.values) 'harryPotter.${s.name}': HogwartsArt(s),
  for (final s in ChristmasScene.values) 'christmas.${s.name}': ChristmasArt(s),
  for (final s in GtaScene.values) 'gta.${s.name}': GtaArt(s),
  for (final s in MarvelScene.values) 'marvel.${s.name}': MarvelArt(s),
  for (final s in CyberScene.values) 'cyberpunk.${s.name}': CyberArt(s),
};

/// The colours of a palette in theme.json, in the order of docs/themes.md; the last two are
/// optional.
const themeColorKeys = [
  'background', 'surface', 'surfaceHigh', 'ink', 'muted', 'outline', 'cardBorder', 'chip', 'accent', 'onAccent',
  'accentText', 'heading', 'trim',
];
const _optionalColors = {'heading', 'trim'};

/// Why a theme could not be imported.
enum ThemeImportError {
  /// Not a .zip or a JSON file, or a damaged one.
  unreadable,

  /// Larger than [maxThemeFileBytes], or a theme.json larger than [maxThemeManifestBytes].
  tooLarge,

  /// A .zip without a theme.json.
  noManifest,

  /// A newer "format" than [themeFormatVersion].
  newerFormat,

  /// theme.json does not agree with docs/themes.md: the detail tells where.
  invalid,

  /// A palette does not have the contrast of the app: the detail tells which colours.
  contrast,
}

class ThemeImportException implements Exception {
  const ThemeImportException(this.error, [this.detail = '']);
  final ThemeImportError error;

  /// For the author of the theme, in English: the path in theme.json and what is wrong.
  final String detail;

  @override
  String toString() => 'ThemeImportException(${error.name}): $detail';
}

/// An imported theme: its palettes, and theme.json as the app keeps it.
class ThemePackage {
  const ThemePackage({
    required this.id,
    required String name,
    this.localNames = const {},
    this.author,
    this.version,
    this.description,
    required this.palettes,
    required this.manifest,
    this.files,
  }) : _name = name;

  final String id;
  final String _name;
  final Map<String, String> localNames;
  final String? author;
  final String? version;
  final String? description;
  final List<PaletteSpec> palettes;

  /// The text of theme.json, which the app keeps and reads again at the next start.
  final String manifest;

  /// The files beside theme.json (null for a theme.json alone).
  final ThemeFiles? files;

  /// The paths of the images of all the palettes, each once.
  Set<String> get imagePaths => {
        for (final p in palettes)
          if (p.assets case final PaletteImages images) ...images.paths,
      };

  /// The name in the language of the app.
  String get name => localNames[appL10n.localeName.split('_').first] ?? _name;
}

/// The id in the app of the palette [paletteId] of the theme [themeId]: no palette of the app
/// has a ":", so the two cannot be the same.
String importedPaletteId(String themeId, String paletteId) => 'theme:$themeId/$paletteId';

final _idPattern = RegExp(r'^[a-z0-9][a-z0-9._-]{0,63}$');
final _colorPattern = RegExp(r'^#[0-9A-Fa-f]{6}$');
final _languagePattern = RegExp(r'^[a-z]{2,3}$');

/// The theme in [bytes]: a .zip with a theme.json at its root (or in its one folder), or a
/// theme.json. Throws [ThemeImportException]. It does not read the images: see
/// [verifyThemeImages].
ThemePackage decodeThemeFile(Uint8List bytes) {
  if (bytes.length > maxThemeFileBytes) throw const ThemeImportException(ThemeImportError.tooLarge);
  if (!looksLikeZip(bytes)) return parseThemeManifest(_utf8(bytes));
  try {
    final entries = listZip(bytes).where((e) => !e.isDirectory && !e.name.startsWith('__MACOSX/')).toList();
    final manifest = entries.where((e) => e.name == 'theme.json').firstOrNull ??
        switch (entries.where((e) => RegExp(r'^[^/]+/theme\.json$').hasMatch(e.name)).toList()) {
          [final only] => only,
          _ => null,
        };
    if (manifest == null) throw const ThemeImportException(ThemeImportError.noManifest);
    final root = manifest.name.substring(0, manifest.name.length - 'theme.json'.length);
    return parseThemeManifest(
      _utf8(readZipEntry(bytes, manifest, maxBytes: maxThemeManifestBytes)),
      files: ZipThemeFiles(bytes, root),
    );
  } on ZipReadException catch (e) {
    throw ThemeImportException(e.tooLarge ? ThemeImportError.tooLarge : ThemeImportError.unreadable, e.message);
  } on RangeError {
    throw const ThemeImportException(ThemeImportError.unreadable, 'a damaged zip');
  }
}

String _utf8(Uint8List bytes) {
  if (bytes.length > maxThemeManifestBytes) throw const ThemeImportException(ThemeImportError.tooLarge);
  try {
    // A byte order mark is allowed, as some editors write one.
    final text = utf8.decode(bytes);
    return text.startsWith('﻿') ? text.substring(1) : text;
  } on FormatException {
    throw const ThemeImportException(ThemeImportError.unreadable, 'theme.json is not UTF-8');
  }
}

/// The theme of the text of theme.json, with its images in [files] (null: a theme.json
/// alone, which cannot have images). Throws [ThemeImportException].
ThemePackage parseThemeManifest(String text, {ThemeFiles? files}) {
  final Object? json;
  try {
    json = jsonDecode(text);
  } on FormatException catch (e) {
    throw ThemeImportException(ThemeImportError.unreadable, 'theme.json is not JSON: ${e.message}');
  }
  final root = _Reader(json, r'$');
  final format = root.field('format').integer();
  if (format > themeFormatVersion) throw ThemeImportException(ThemeImportError.newerFormat, '$format');
  if (format < 1) root.field('format').fail('must be 1');
  final id = root.field('id').id();
  final palettesJson = root.field('palettes').list();
  if (palettesJson.isEmpty) root.field('palettes').fail('must have one palette or more');
  if (palettesJson.length > maxThemePalettes) {
    root.field('palettes').fail('must have $maxThemePalettes palettes or fewer');
  }

  final palettes = <PaletteSpec>[];
  final seen = <String>{};
  final allImages = <String>{};
  for (final (i, json) in palettesJson.indexed) {
    final p = _Reader(json, r'$.palettes' '[$i]');
    final paletteId = p.field('id').id();
    if (!seen.add(paletteId)) p.field('id').fail('"$paletteId" is the id of another palette');
    final brightness = switch (p.field('brightness').string()) {
      'dark' => Brightness.dark,
      'light' => Brightness.light,
      _ => p.field('brightness').fail('must be "dark" or "light"'),
    };
    final colors = p.field('colors');
    colors.object();
    Color? color(String key) {
      final f = colors.field(key);
      if (_optionalColors.contains(key) && f.absent) return null;
      final s = f.string();
      if (!_colorPattern.hasMatch(s)) f.fail('"$s" is not a colour "#RRGGBB"');
      return Color(0xFF000000 | int.parse(s.substring(1), radix: 16));
    }

    final lookId = p.field('look').optionalString() ?? 'rounded';
    if (!themeLooks.containsKey(lookId)) p.field('look').fail('"$lookId" is not a look of the app');
    final artId = p.field('art').optionalString() ?? 'none';
    if (!themeArts.containsKey(artId)) p.field('art').fail('"$artId" is not a drawing of the app');
    final glow = p.field('sceneGlow').optionalNumber() ?? 1;
    if (glow < 0 || glow > 1) p.field('sceneGlow').fail('must be from 0 to 1');
    final images = _images(p.field('images'), files, allImages);
    final look = images != null && (images.rocket ?? images.trail ?? images.burst ?? images.frame) != null
        ? ImageLook(themeLooks[lookId], images)
        : themeLooks[lookId];
    final art = images?.scene != null ? ImageArt(themeArts[artId], images!) : themeArts[artId];

    final spec = PaletteSpec(
      id: importedPaletteId(id, paletteId),
      name: p.field('name').text(40),
      hint: p.field('hint').optionalText(80) ?? '',
      localNames: p.field('names').localized(40),
      localHints: p.field('hints').localized(80),
      brightness: brightness,
      background: color('background')!,
      surface: color('surface')!,
      surfaceHigh: color('surfaceHigh')!,
      ink: color('ink')!,
      muted: color('muted')!,
      outline: color('outline')!,
      cardBorder: color('cardBorder')!,
      chip: color('chip')!,
      accent: color('accent')!,
      onAccent: color('onAccent')!,
      accentText: color('accentText')!,
      heading: color('heading'),
      trim: color('trim'),
      sceneGlow: glow.toDouble(),
      look: look,
      art: art,
      group: PaletteGroup.imported,
      themeId: id,
      assets: images,
    );
    final problems = paletteContrastProblems(spec);
    if (problems.isNotEmpty) {
      throw ThemeImportException(ThemeImportError.contrast, '${p.path} "$paletteId": ${problems.join('; ')}');
    }
    palettes.add(spec);
  }

  return ThemePackage(
    id: id,
    name: root.field('name').text(40),
    localNames: root.field('names').localized(40) ?? const {},
    author: root.field('author').optionalText(80),
    version: root.field('version').optionalText(20),
    description: root.field('description').optionalText(280),
    palettes: palettes,
    manifest: text,
    files: files,
  );
}

final _pathPattern = RegExp(r'^[A-Za-z0-9_-][A-Za-z0-9._-]*(/[A-Za-z0-9_-][A-Za-z0-9._-]*)*$');
final _imageExtension = RegExp(r'\.(png|jpe?g|gif|webp)$', caseSensitive: false);

/// The images of a palette ("images" of docs/themes.md), or null for none.
PaletteImages? _images(_Reader field, ThemeFiles? files, Set<String> all) {
  if (field.absent) return null;
  field.object();
  if (files == null) field.fail('needs a .zip: a theme.json alone has no images');

  _Reader? slot(String key) {
    final f = field.field(key);
    if (f.absent) return null;
    f.object();
    return f;
  }

  String path(_Reader slot) {
    final f = slot.field('image');
    final s = f.string();
    if (s.length > 128 || !_pathPattern.hasMatch(s) || !_imageExtension.hasMatch(s)) {
      f.fail('"$s" must be a path in the .zip ("images/sky.jpg") to a .png, .jpg, .gif or .webp file');
    }
    if (!files.contains(s)) f.fail('"$s" is not in the .zip, beside theme.json');
    all.add(s);
    if (all.length > maxThemeImages) f.fail('a theme has $maxThemeImages images or fewer');
    return s;
  }

  double number(_Reader slot, String key, double fallback, double min, double max) {
    final v = slot.field(key).optionalNumber() ?? fallback;
    if (v < min || v > max) slot.field(key).fail('must be from $min to $max');
    return v.toDouble();
  }

  final scene = slot('scene');
  final rocket = slot('rocket');
  final trail = slot('trail');
  final burst = slot('burst');
  final frame = slot('frame');
  if ((scene ?? rocket ?? trail ?? burst ?? frame) == null) return null;
  return PaletteImages(
    files,
    scene: scene == null
        ? null
        : SceneImageSpec(
            path(scene),
            opacity: number(scene, 'opacity', 0.5, 0, 1),
            alignment: switch (scene.field('align').optionalString() ?? 'top') {
              'top' => Alignment.topCenter,
              'center' => Alignment.center,
              'bottom' => Alignment.bottomCenter,
              _ => scene.field('align').fail('must be "top", "center" or "bottom"'),
            },
          ),
    rocket: rocket == null
        ? null
        : RocketImageSpec(
            path(rocket),
            moves: switch (rocket.field('motion').optionalString() ?? 'hover') {
              'hover' => true,
              'still' => false,
              _ => rocket.field('motion').fail('must be "hover" or "still"'),
            },
          ),
    trail: trail == null ? null : SpriteImageSpec(path(trail), size: number(trail, 'size', 12, 4, 32)),
    burst: burst == null ? null : SpriteImageSpec(path(burst), size: number(burst, 'size', 64, 16, 128)),
    frame: frame == null
        ? null
        : FrameImageSpec(
            path(frame),
            slice: switch (frame.field('slice').integer()) {
              final n when n >= 1 && n <= 1024 => n,
              _ => frame.field('slice').fail('must be from 1 to 1024'),
            },
            border: number(frame, 'border', 16, 1, 20),
          ),
  );
}

/// Reads the images of [theme] as the import does: each a PNG, JPEG, GIF or WebP file of
/// [maxThemeImageBytes] or fewer, of the sizes of docs/themes.md, still where an animation
/// cannot go, and a scene image under which the text of the palette keeps its contrast.
/// Throws [ThemeImportException].
Future<void> verifyThemeImages(ThemePackage theme) async {
  final probes = <String, ({int width, int height, int frames})>{};
  for (final (i, palette) in theme.palettes.indexed) {
    final images = palette.assets;
    if (images is! PaletteImages) continue;
    final slots = <String, (String, bool)>{
      if (images.scene case final s?) 'scene': (s.path, false),
      if (images.rocket case final s?) 'rocket': (s.path, true),
      if (images.trail case final s?) 'trail': (s.path, true),
      if (images.burst case final s?) 'burst': (s.path, true),
      if (images.frame case final s?) 'frame': (s.path, false),
    };
    for (final MapEntry(key: slot, value: (path, mayAnimate)) in slots.entries) {
      final where = '\$.palettes[$i].images.$slot.image "$path"';
      Never bad(String why) => throw ThemeImportException(ThemeImportError.invalid, '$where: $why');
      final Uint8List bytes;
      try {
        bytes = await images.files.read(path);
      } on ZipReadException catch (e) {
        if (e.tooLarge) throw ThemeImportException(ThemeImportError.tooLarge, '$where: more than 2 MiB');
        bad('cannot be read (${e.message})');
      }
      if (imageFormatOf(bytes) == null) bad('is not a PNG, JPEG, GIF or WebP image');
      final ({int width, int height, int frames}) probe;
      try {
        probe = probes[path] ??= await probeImage(bytes);
      } on Object {
        bad('cannot be decoded');
      }
      final (w, h, frames) = (probe.width, probe.height, probe.frames);
      if (frames <= 1) {
        if (w > maxStillImageSide || h > maxStillImageSide) {
          bad('is $w × $h; an image is $maxStillImageSide × $maxStillImageSide or smaller');
        }
      } else {
        if (!mayAnimate) bad('must be a still image, not an animation');
        if (w > maxAnimationSide || h > maxAnimationSide) {
          bad('is $w × $h; an animation is $maxAnimationSide × $maxAnimationSide or smaller');
        }
        if (frames > maxAnimationFrames) bad('has $frames frames; an animation has $maxAnimationFrames or fewer');
        if (frames * w * h > maxAnimationPixels) {
          final most = maxAnimationPixels ~/ (1024 * 1024);
          bad('has $frames frames of $w × $h; the frames together have $most M pixels or fewer');
        }
      }
      if (slot == 'frame' && images.frame!.slice * 2 > (w < h ? w : h)) {
        bad('is $w × $h; "slice" ${images.frame!.slice} must be half of its shorter side or less');
      }
      if (slot == 'scene') {
        final problems = sceneImageContrastProblems(palette, await sampleImage(bytes), images.scene!.opacity);
        if (problems.isNotEmpty) {
          throw ThemeImportException(ThemeImportError.contrast, '$where: ${problems.join('; ')}');
        }
      }
    }
  }
}

/// A value of theme.json at [path] ("$.palettes[0].colors.ink"), for the messages.
class _Reader {
  _Reader(this.value, this.path, {this.absent = false});
  final Object? value;
  final String path;
  final bool absent;

  Never fail(String why) => throw ThemeImportException(ThemeImportError.invalid, '$path: $why');

  Map<String, Object?> object() =>
      value is Map<String, Object?> ? value as Map<String, Object?> : fail(absent ? 'is missing' : 'must be an object');

  _Reader field(String key) {
    final map = object();
    return _Reader(map[key], '$path.$key', absent: !map.containsKey(key) || map[key] == null);
  }

  String string() => value is String ? value as String : fail(absent ? 'is missing' : 'must be a string');

  String? optionalString() => absent ? null : string();

  int integer() => value is int ? value as int : fail(absent ? 'is missing' : 'must be a whole number');

  num? optionalNumber() => absent ? null : (value is num ? value as num : fail('must be a number'));

  List<Object?> list() => value is List ? value as List<Object?> : fail(absent ? 'is missing' : 'must be a list');

  String id() {
    final s = string();
    if (!_idPattern.hasMatch(s)) fail('"$s" must be 1 to 64 of a-z, 0-9, ".", "_" and "-", and start with a-z or 0-9');
    return s;
  }

  /// A text of one line, not empty, of [max] characters or fewer.
  String text(int max) {
    final s = string().trim();
    if (s.isEmpty) fail('must not be empty');
    if (s.characters.length > max) fail('must be $max characters or fewer');
    if (s.contains('\n')) fail('must be one line');
    return s;
  }

  String? optionalText(int max) => absent ? null : text(max);

  /// A text by language code: {"es": "…"}.
  Map<String, String>? localized(int max) {
    if (absent) return null;
    final map = object();
    return {
      for (final key in map.keys)
        if (_languagePattern.hasMatch(key))
          key: field(key).text(max)
        else
          key: field(key).fail('is not a language code'),
    };
  }
}
