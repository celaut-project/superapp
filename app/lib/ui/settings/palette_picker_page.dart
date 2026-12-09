import 'dart:math' as math;

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';

import '../../l10n/l10n.dart';
import '../../theme/argus_theme.dart';
import '../../theme/theme_controller.dart';
import '../../theme/theme_library.dart';
import '../../theme/theme_package.dart';
import 'settings_shared.dart';

/// The palettes of one brightness, a folder at a time: a chip for each group of the app and
/// for each imported theme (docs/themes.md), and under it the palettes of the folder as
/// small tiles. A tap applies the palette. The folder of the palette in use opens first.
class PalettePickerPage extends StatefulWidget {
  const PalettePickerPage({super.key, required this.brightness});

  final Brightness brightness;

  @override
  State<PalettePickerPage> createState() => _PalettePickerPageState();
}

/// A folder of the picker: [key] is "group:<name>" or "theme:<id>".
typedef _Folder = ({String key, String label, List<PaletteSpec> palettes, ThemePackage? theme});

class _PalettePickerPageState extends State<PalettePickerPage> {
  String? _folder;

  bool get _dark => widget.brightness == Brightness.dark;

  PaletteSpec get _selected => _dark ? themeController.darkPalette : themeController.lightPalette;

  void _pick(PaletteSpec p) => _dark ? themeController.setDarkPalette(p) : themeController.setLightPalette(p);

  static String _folderOf(PaletteSpec p) => p.themeId != null ? 'theme:${p.themeId}' : 'group:${p.group.name}';

  List<_Folder> _folders(AppLocalizations l) {
    final mine = themeController.palettes.where((p) => p.brightness == widget.brightness).toList();
    return [
      for (final g in PaletteGroup.values)
        if (g != PaletteGroup.imported && mine.any((p) => p.group == g))
          (
            key: 'group:${g.name}',
            label: paletteGroupLabel(l, g),
            palettes: mine.where((p) => p.group == g).toList(),
            theme: null,
          ),
      // An imported theme has its folder even with no palette of this brightness, so that
      // the user can see it and remove it.
      for (final t in themeLibrary.packages)
        (key: 'theme:${t.id}', label: t.name, palettes: mine.where((p) => p.themeId == t.id).toList(), theme: t),
    ];
  }

  Future<void> _import() async {
    final theme = await importThemeFile(context);
    if (theme != null && mounted) setState(() => _folder = 'theme:${theme.id}');
  }

  Future<void> _remove(ThemePackage theme) async {
    final l = context.l10n;
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l.themeRemove),
        content: Text(l.themeRemoveQuestion(theme.name)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l.commonCancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: rust, foregroundColor: bone),
            onPressed: () => Navigator.pop(ctx, true),
            child: Text(l.commonRemove),
          ),
        ],
      ),
    );
    if (ok != true) return;
    await themeLibrary.remove(theme.id);
    if (mounted) setState(() => _folder = null);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([themeController, themeLibrary]),
      builder: (context, _) {
        final l = context.l10n;
        final folders = _folders(l);
        final wanted = _folder ?? _folderOf(_selected);
        final folder = folders.where((f) => f.key == wanted).firstOrNull ?? folders.first;
        final theme = folder.theme;
        final muted = ArgusColors.of(context).muted;
        return SettingsPage(
          title: _dark ? l.displayDarkPalette : l.displayLightPalette,
          actions: [
            IconButton(
              key: const Key('palette-import'),
              tooltip: l.themeImportAction,
              icon: const Icon(Icons.upload_file_outlined),
              onPressed: _import,
            ),
          ],
          children: [
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final f in folders)
                  ChoiceChip(
                    key: Key('palette-folder-${f.key}'),
                    label: Text(f.label),
                    avatar: f.theme != null ? const Icon(Icons.extension_outlined, size: 16) : null,
                    selected: f.key == folder.key,
                    onSelected: (_) => setState(() => _folder = f.key),
                  ),
              ],
            ),
            const SizedBox(height: 16),
            if (theme != null) ...[
              Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          [
                            if (theme.author != null) l.themeByAuthor(theme.author!),
                            if (theme.version != null) l.themeVersion(theme.version!),
                          ].join(' · '),
                          style: TextStyle(fontSize: 12.5, color: muted),
                        ),
                        if (theme.description != null)
                          Text(theme.description!, style: TextStyle(fontSize: 12.5, color: muted)),
                      ],
                    ),
                  ),
                  TextButton.icon(
                    key: const Key('palette-theme-remove'),
                    style: inlineButtonStyle,
                    onPressed: () => _remove(theme),
                    icon: const Icon(Icons.delete_outline, size: 18),
                    label: Text(l.commonRemove),
                  ),
                ],
              ),
              const SizedBox(height: 8),
            ],
            if (folder.palettes.isEmpty)
              Text(l.palettePickerEmpty, style: TextStyle(color: muted))
            else
              PaletteGrid(palettes: folder.palettes, selected: _selected, onPick: _pick),
            const SizedBox(height: 16),
            Text(
              '${_selected.name} · ${_selected.hint}',
              style: TextStyle(fontSize: 12.5, color: muted),
            ),
          ],
        );
      },
    );
  }
}

/// [palettes] as small tiles, as many to a line as the width holds (two at least).
class PaletteGrid extends StatelessWidget {
  const PaletteGrid({super.key, required this.palettes, required this.selected, required this.onPick});

  final List<PaletteSpec> palettes;
  final PaletteSpec selected;
  final ValueChanged<PaletteSpec> onPick;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, constraints) {
          const gap = 10.0;
          final columns = math.max(2, ((constraints.maxWidth + gap) / (108 + gap)).floor());
          final width = (constraints.maxWidth - gap * (columns - 1)) / columns;
          return Wrap(
            spacing: gap,
            runSpacing: gap,
            children: [
              for (final p in palettes)
                SizedBox(
                  width: width,
                  child: PaletteTile(palette: p, selected: p.id == selected.id, onTap: () => onPick(p)),
                ),
            ],
          );
        },
      );
}

/// One palette in its own colours: its page, a panel of its surface with its accent and its
/// trim, its name in its ink, and the outline of its look.
class PaletteTile extends StatelessWidget {
  const PaletteTile({super.key, required this.palette, required this.selected, required this.onTap});

  final PaletteSpec palette;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = palette;
    // A palette with a look shows it: its outline, and its trim as the second dot.
    final side = BorderSide(
      color: selected ? (p.hasLook ? p.trim : p.accent) : p.cardBorder,
      width: selected ? 2 : 1,
    );
    Widget dot(Color c) =>
        Container(width: 14, height: 14, decoration: BoxDecoration(color: c, shape: BoxShape.circle));
    return Semantics(
      button: true,
      selected: selected,
      label: '${p.name}. ${p.hint}',
      excludeSemantics: true,
      child: Material(
        type: MaterialType.transparency,
        child: Ink(
          height: 88,
          decoration: ShapeDecoration(color: p.background, shape: panelShapeFor(p, 12, side: side)),
          child: InkWell(
            key: Key('palette-${p.id}'),
            onTap: onTap,
            customBorder: panelShapeFor(p, 12),
            child: Padding(
              padding: const EdgeInsets.all(8),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Container(
                    height: 28,
                    padding: const EdgeInsets.symmetric(horizontal: 7),
                    decoration: ShapeDecoration(
                      color: p.surface,
                      shape: panelShapeFor(p, 8, side: BorderSide(color: p.hasLook ? p.trim : p.cardBorder)),
                    ),
                    child: Row(
                      children: [
                        dot(p.accent),
                        const SizedBox(width: 4),
                        dot(p.hasLook ? p.trim : p.muted),
                        const Spacer(),
                        if (selected) Icon(Icons.check_circle, size: 16, color: p.accentText),
                      ],
                    ),
                  ),
                  const Spacer(),
                  Text(
                    p.name,
                    style: TextStyle(fontWeight: FontWeight.w600, fontSize: 12.5, height: 1.2, color: p.ink),
                    // The tile is 88 high: with a large text size the name has room for one line only.
                    maxLines: MediaQuery.textScalerOf(context).scale(12) > 15 ? 1 : 2,
                    overflow: TextOverflow.ellipsis,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// A small sample of [palette] for a row of the settings: its page with its accent in it.
class PaletteSwatch extends StatelessWidget {
  const PaletteSwatch({super.key, required this.palette});

  final PaletteSpec palette;

  @override
  Widget build(BuildContext context) => Container(
        width: 30,
        height: 22,
        alignment: Alignment.center,
        decoration: ShapeDecoration(
          color: palette.background,
          shape: panelShapeFor(palette, 6, side: BorderSide(color: palette.outline)),
        ),
        child: Container(
          width: 10,
          height: 10,
          decoration: BoxDecoration(color: palette.accent, shape: BoxShape.circle),
        ),
      );
}

/// Lets the user pick a theme (a .zip, or a theme.json) and imports it. A message tells how
/// it went. The imported theme, or null.
Future<ThemePackage?> importThemeFile(BuildContext context) async {
  final l = context.l10n;
  PlatformFile? file;
  try {
    final result = await FilePicker.platform.pickFiles(
      type: FileType.custom,
      allowedExtensions: const ['zip', 'json'],
      withData: true,
    );
    file = result?.files.singleOrNull;
  } on Object {
    if (context.mounted) await _showImportError(context, const ThemeImportException(ThemeImportError.unreadable));
    return null;
  }
  if (file == null || !context.mounted) return null;
  final bytes = file.bytes;
  try {
    // The picker copies the file to the cache of the app: the bytes are in memory now.
    await FilePicker.platform.clearTemporaryFiles();
  } on Object {
    // The copy stays until the system cleans the cache.
  }
  if (!context.mounted) return null;
  try {
    if (bytes == null) throw const ThemeImportException(ThemeImportError.unreadable);
    final r = await themeLibrary.install(bytes);
    if (context.mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(r.replaced ? l.themeUpdated(r.theme.name) : l.themeImported(r.theme.name))),
      );
    }
    return r.theme;
  } on ThemeImportException catch (e) {
    if (context.mounted) await _showImportError(context, e);
  } on ThemeLibraryFullException {
    if (context.mounted) {
      await _showImportError(context, const ThemeImportException(ThemeImportError.invalid), full: true);
    }
  }
  return null;
}

Future<void> _showImportError(BuildContext context, ThemeImportException e, {bool full = false}) {
  final l = context.l10n;
  final message = full
      ? l.themeImportErrorFull(maxImportedThemes)
      : switch (e.error) {
          ThemeImportError.unreadable => l.themeImportErrorUnreadable,
          ThemeImportError.tooLarge => l.themeImportErrorTooLarge,
          ThemeImportError.noManifest => l.themeImportErrorNoManifest,
          ThemeImportError.newerFormat => l.themeImportErrorNewerFormat(e.detail),
          ThemeImportError.invalid => l.themeImportErrorInvalid,
          ThemeImportError.contrast => l.themeImportErrorContrast,
        };
  // The detail is for the author of the theme, in the words of docs/themes.md.
  final detail = e.error == ThemeImportError.newerFormat ? '' : e.detail;
  return showDialog<void>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l.themeImportFailed),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(message),
            if (detail.isNotEmpty) ...[
              const SizedBox(height: 12),
              Text(l.themeImportDetails, style: Theme.of(ctx).textTheme.bodySmall),
              const SizedBox(height: 4),
              SelectableText(detail, style: monoStyle(ctx, size: 12)),
            ],
          ],
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l.commonClose))],
    ),
  );
}
