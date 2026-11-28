import 'dart:async';

import 'package:flutter/material.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'argus_theme.dart';
import 'theme_library.dart';

/// Legacy single choice, kept for the stored preference and the old
/// Display rows: system follows the OS, the other two force a brightness.
enum ArgusPalette { system, watchful, ledger }

enum ArgusThemeMode { system, light, dark }

/// True while the Ergo part of the app is open (the page of the wallet and everything
/// that opens from it): the app then shows [ergoPalette] whatever the user chose.
final ValueNotifier<bool> ergoThemeActive = ValueNotifier<bool>(false);

/// True while the Bitcoin wallet is open (issue #92): the app then shows [bitcoinPalette].
/// It wins over [ergoThemeActive], because the Bitcoin pages open over the Ergo part.
final ValueNotifier<bool> bitcoinThemeActive = ValueNotifier<bool>(false);

class ThemeController extends ChangeNotifier {
  ThemeController() {
    // A theme that the user removes, or imports again with other colours.
    themeLibrary.addListener(() => unawaited(_resolve()));
  }

  static const _key = 'argus_palette';
  static const _modeKey = 'argus_theme_mode';
  static const _darkKey = 'argus_palette_dark';
  static const _lightKey = 'argus_palette_light';

  ArgusThemeMode mode = ArgusThemeMode.system;
  PaletteSpec darkPalette = watchfulPalette;
  PaletteSpec lightPalette = ledgerPalette;

  /// The ids that the user chose. They stay when the theme of a palette goes out of the
  /// app, so that the palette comes back when the user imports the theme again.
  String? _darkId;
  String? _lightId;

  /// The palettes that the user can pick: those of the app, then the imported ones.
  List<PaletteSpec> get palettes => [...allPalettes, ...themeLibrary.palettes];

  /// The palette of [id] for [brightness], or the default palette of that brightness.
  PaletteSpec _find(String? id, Brightness brightness) {
    for (final p in palettes) {
      if (p.id == id && p.brightness == brightness) return p;
    }
    return brightness == Brightness.dark ? watchfulPalette : ledgerPalette;
  }

  /// Loads what [p] needs (the images of an imported theme) before the app shows it: the
  /// home scene is kept as an image, which must not be made without them.
  static Future<void> _ready(PaletteSpec p) async {
    try {
      await p.assets?.load();
    } on Object {
      // The palette draws the app's own in the place of its images.
    }
  }

  Future<void> _resolve() async {
    final dark = _find(_darkId, Brightness.dark);
    final light = _find(_lightId, Brightness.light);
    if (identical(dark, darkPalette) && identical(light, lightPalette)) return;
    await Future.wait([_ready(dark), _ready(light)]);
    // A later change of the library or of the choice wins.
    if (!identical(dark, _find(_darkId, Brightness.dark)) || !identical(light, _find(_lightId, Brightness.light))) {
      return;
    }
    darkPalette = dark;
    lightPalette = light;
    notifyListeners();
  }

  /// Kept so existing callers keep compiling; derived from [mode].
  ArgusPalette get palette => switch (mode) {
        ArgusThemeMode.system => ArgusPalette.system,
        ArgusThemeMode.dark => ArgusPalette.watchful,
        ArgusThemeMode.light => ArgusPalette.ledger,
      };

  ThemeMode get themeMode => switch (mode) {
        ArgusThemeMode.system => ThemeMode.system,
        ArgusThemeMode.dark => ThemeMode.dark,
        ArgusThemeMode.light => ThemeMode.light,
      };

  ThemeData get lightTheme => argusThemeFor(lightPalette);
  ThemeData get darkTheme => argusThemeFor(darkPalette);

  Future<void> load() async {
    final prefs = await SharedPreferences.getInstance();
    final modeRaw = prefs.getString(_modeKey);
    if (modeRaw != null) {
      mode = ArgusThemeMode.values.firstWhere((m) => m.name == modeRaw, orElse: () => ArgusThemeMode.system);
    } else {
      // Migrate the old single palette preference.
      mode = switch (prefs.getString(_key)) {
        'watchful' => ArgusThemeMode.dark,
        'ledger' => ArgusThemeMode.light,
        _ => ArgusThemeMode.system,
      };
    }
    _darkId = prefs.getString(_darkKey);
    _lightId = prefs.getString(_lightKey);
    // The imported palettes, before the choice is resolved.
    await themeLibrary.load().catchError((_) {});
    final dark = _find(_darkId, Brightness.dark);
    final light = _find(_lightId, Brightness.light);
    await Future.wait([_ready(dark), _ready(light)]);
    darkPalette = dark;
    lightPalette = light;
    notifyListeners();
  }

  Future<void> setMode(ArgusThemeMode next) async {
    mode = next;
    notifyListeners();
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(_modeKey, next.name);
  }

  /// Old API: system / watchful / ledger.
  Future<void> setPalette(ArgusPalette next) => setMode(switch (next) {
        ArgusPalette.system => ArgusThemeMode.system,
        ArgusPalette.watchful => ArgusThemeMode.dark,
        ArgusPalette.ledger => ArgusThemeMode.light,
      });

  Future<void> setDarkPalette(PaletteSpec p) async {
    _darkId = p.id;
    await _ready(p);
    if (_darkId != p.id) return;
    darkPalette = p;
    notifyListeners();
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(_darkKey, p.id);
  }

  Future<void> setLightPalette(PaletteSpec p) async {
    _lightId = p.id;
    await _ready(p);
    if (_lightId != p.id) return;
    lightPalette = p;
    notifyListeners();
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(_lightKey, p.id);
  }
}

final themeController = ThemeController();
