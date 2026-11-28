import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'argus_theme.dart';
import 'theme_images.dart';
import 'theme_package.dart';

/// The most themes that the user can import.
const maxImportedThemes = 32;

/// The themes that the user imported (docs/themes.md). Each theme is a folder of the app,
/// `themes/<id>/`, with its theme.json and its images (only the images that theme.json
/// names); the preferences keep the order of the themes. The app reads each theme.json
/// again at each start, so a theme that a newer app refuses goes out of the list, and does
/// not stop the app. The images are decoded only when the app shows a palette that has them.
class ThemeLibrary extends ChangeNotifier {
  static const _key = 'imported_themes';
  static final _idPattern = RegExp(r'^[a-z0-9][a-z0-9._-]{0,63}$');

  List<ThemePackage> _packages = const [];
  Future<void>? _loading;

  /// The folder of the themes in tests, in place of the one of the app.
  @visibleForTesting
  Directory? rootForTests;

  Future<Directory> _root() async =>
      rootForTests ?? Directory('${(await getApplicationSupportDirectory()).path}/themes');

  /// The imported themes, in the order of their import.
  List<ThemePackage> get packages => _packages;

  /// The palettes of all the imported themes.
  List<PaletteSpec> get palettes => [for (final t in _packages) ...t.palettes];

  /// The theme of [themeId], or null.
  ThemePackage? packageById(String? themeId) => _packages.where((t) => t.id == themeId).firstOrNull;

  /// Reads the themes once; a second call waits for the first.
  Future<void> load() => _loading ??= _load();

  Future<void> _load() async {
    final prefs = await SharedPreferences.getInstance();
    final ids = prefs.getStringList(_key) ?? const <String>[];
    final kept = <ThemePackage>[];
    if (ids.isNotEmpty) {
      final root = await _root();
      for (final id in ids) {
        if (!_idPattern.hasMatch(id)) continue;
        final theme = await _open(Directory('${root.path}/$id'));
        if (theme != null && theme.id == id) kept.add(theme);
      }
    }
    _packages = List.unmodifiable(kept);
    notifyListeners();
  }

  /// The theme kept in [dir], or null when this version of the app cannot read it.
  static Future<ThemePackage?> _open(Directory dir) async {
    try {
      final text = await File('${dir.path}/theme.json').readAsString();
      return parseThemeManifest(text, files: DirectoryThemeFiles(dir));
    } on ThemeImportException {
      return null;
    } on FileSystemException {
      return null;
    }
  }

  /// Imports the theme in [bytes] (a .zip or a theme.json): it reads theme.json and every
  /// image as docs/themes.md says, then keeps them. A theme with the id of one in the list
  /// replaces it ([replaced] true). Throws [ThemeImportException] for a bad file, and
  /// [ThemeLibraryFullException] when there are [maxImportedThemes] themes already.
  Future<({ThemePackage theme, bool replaced})> install(Uint8List bytes) async {
    await load();
    final decoded = decodeThemeFile(bytes);
    await verifyThemeImages(decoded);
    final at = _packages.indexWhere((t) => t.id == decoded.id);
    if (at < 0 && _packages.length >= maxImportedThemes) throw const ThemeLibraryFullException();

    // Write the theme to a new folder, then put it in the place of the old one.
    final root = await _root();
    final fresh = Directory('${root.path}/.${decoded.id}.new');
    if (await fresh.exists()) await fresh.delete(recursive: true);
    await fresh.create(recursive: true);
    await File('${fresh.path}/theme.json').writeAsString(decoded.manifest);
    for (final path in decoded.imagePaths) {
      final file = File('${fresh.path}/$path');
      await file.parent.create(recursive: true);
      await file.writeAsBytes(await decoded.files!.read(path));
    }
    final dir = Directory('${root.path}/${decoded.id}');
    if (await dir.exists()) await dir.delete(recursive: true);
    await fresh.rename(dir.path);
    // The theme now reads its images from its folder, not from the .zip in memory.
    final theme = await _open(dir) ?? decoded;

    final next = [..._packages];
    if (at < 0) {
      next.add(theme);
    } else {
      next[at] = theme;
    }
    await _save(next);
    return (theme: theme, replaced: at >= 0);
  }

  /// Removes the theme [themeId] and its folder. A palette of it that is in use goes back to
  /// the default.
  Future<void> remove(String themeId) async {
    await load();
    await _save([for (final t in _packages) if (t.id != themeId) t]);
    final dir = Directory('${(await _root()).path}/$themeId');
    if (_idPattern.hasMatch(themeId) && await dir.exists()) await dir.delete(recursive: true);
  }

  Future<void> _save(List<ThemePackage> next) async {
    _packages = List.unmodifiable(next);
    notifyListeners();
    final prefs = await SharedPreferences.getInstance();
    await prefs.setStringList(_key, [for (final t in next) t.id]);
  }

  /// For tests: forget what [load] read.
  @visibleForTesting
  void reset() {
    _packages = const [];
    _loading = null;
  }
}

/// There are [maxImportedThemes] themes already.
class ThemeLibraryFullException implements Exception {
  const ThemeLibraryFullException();
}

final themeLibrary = ThemeLibrary();
