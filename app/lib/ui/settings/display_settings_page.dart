import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../../l10n/l10n.dart';
import '../../services/linux_app.dart';
import '../../services/motion_cues.dart';
import '../../services/network_controller.dart';
import '../../services/privacy_service.dart';
import '../../services/token_pricer.dart';
import '../../services/token_pricing.dart';
import '../../theme/argus_theme.dart';
import '../../theme/theme_controller.dart';
import 'palette_picker_page.dart';
import 'settings_shared.dart';

class DisplaySettingsPage extends StatelessWidget {
  const DisplaySettingsPage({super.key});

  Widget _radio(bool on) => Builder(
        builder: (context) => Container(
          width: 14,
          height: 14,
          decoration: BoxDecoration(
            color: on ? accentOf(context) : Colors.transparent,
            border: Border.all(color: accentOf(context), width: 1.2),
          ),
        ),
      );

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([themeController, networkController, privacyService, tokenPricer, motionCues]),
      builder: (context, _) => SettingsPage(
        title: context.l10n.displayTitle,
        children: [
          SettingsGroup(
            title: context.l10n.displayAppearance,
            scope: context.l10n.settingsScopeAppWide,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 14, 16, 14),
                child: SizedBox(
                  width: double.infinity,
                  child: SegmentedButton<ArgusThemeMode>(
                    key: const Key('display-theme-mode'),
                    showSelectedIcon: false,
                    segments: [
                      for (final m in ArgusThemeMode.values)
                        ButtonSegment(
                          value: m,
                          icon: Icon(switch (m) {
                            ArgusThemeMode.system => Icons.brightness_auto_outlined,
                            ArgusThemeMode.dark => Icons.dark_mode_outlined,
                            ArgusThemeMode.light => Icons.light_mode_outlined,
                          }),
                          label: Text(switch (m) {
                            ArgusThemeMode.system => context.l10n.displayModeSystem,
                            ArgusThemeMode.dark => context.l10n.displayModeDark,
                            ArgusThemeMode.light => context.l10n.displayModeLight,
                          }),
                        ),
                    ],
                    selected: {themeController.mode},
                    onSelectionChanged: (v) => themeController.setMode(v.single),
                  ),
                ),
              ),
              for (final dark in const [true, false])
                SettingsRow(
                  key: Key(dark ? 'display-dark-palette' : 'display-light-palette'),
                  icon: dark ? Icons.dark_mode_outlined : Icons.light_mode_outlined,
                  title: dark ? context.l10n.displayDarkPalette : context.l10n.displayLightPalette,
                  subtitle: (dark ? themeController.darkPalette : themeController.lightPalette).name,
                  trailing: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      PaletteSwatch(palette: dark ? themeController.darkPalette : themeController.lightPalette),
                      const SizedBox(width: 6),
                      Icon(Icons.chevron_right, size: 18, color: ArgusColors.of(context).muted),
                    ],
                  ),
                  onTap: () => Navigator.push(
                    context,
                    fadeRoute(PalettePickerPage(brightness: dark ? Brightness.dark : Brightness.light)),
                  ),
                ),
              SettingsRow(
                key: const Key('display-import-theme'),
                icon: Icons.upload_file_outlined,
                title: context.l10n.themeImportAction,
                subtitle: context.l10n.themeImportSubtitle,
                onTap: () => importThemeFile(context),
              ),
            ],
          ),
          // A Mac (issue #154) and the computer of the Linux app (issue #153) have no motion
          // sensors: no motion cues.
          if (defaultTargetPlatform != TargetPlatform.macOS && !isLinuxApp) ...[
            SettingsGroup(
              title: context.l10n.displayVehicleMotionCues,
              scope: context.l10n.settingsScopeAppWide,
              children: [
                for (final m in MotionCuesMode.values)
                  SettingsRow(
                    icon: switch (m) {
                      MotionCuesMode.off => Icons.block_outlined,
                      MotionCuesMode.automatic => Icons.directions_car_outlined,
                      MotionCuesMode.always => Icons.blur_on_outlined,
                    },
                    title: switch (m) {
                      MotionCuesMode.off => context.l10n.displayMotionCuesOff,
                      MotionCuesMode.automatic => context.l10n.displayMotionCuesAutomatic,
                      MotionCuesMode.always => context.l10n.displayMotionCuesAlways,
                    },
                    subtitle: switch (m) {
                      MotionCuesMode.off => null,
                      MotionCuesMode.automatic => context.l10n.displayMotionCuesAutomaticSubtitle,
                      MotionCuesMode.always => context.l10n.displayMotionCuesAlwaysSubtitle,
                    },
                    trailing: _radio(motionCues.mode == m),
                    onTap: () => motionCues.setMode(m),
                  ),
                if (motionCues.mode == MotionCuesMode.automatic)
                  SettingsRow(
                    icon: Icons.speed_outlined,
                    title: context.l10n.displayMotionCuesGps,
                    subtitle: context.l10n.displayMotionCuesGpsSubtitle,
                    trailing: Switch(
                      value: motionCues.useGps,
                      onChanged: (v) async {
                        final ok = await motionCues.setUseGps(v);
                        if (!ok && context.mounted) {
                          ScaffoldMessenger.of(context)
                              .showSnackBar(SnackBar(content: Text(context.l10n.displayMotionCuesGpsDenied)));
                        }
                      },
                    ),
                  ),
              ],
            ),
            SettingsNote(context.l10n.displayVehicleMotionCuesNote),
          ],
          SettingsGroup(
            title: context.l10n.displayMoney,
            scope: context.l10n.settingsScopeAppWide,
            children: [
              SettingsRow(
                icon: Icons.price_change_outlined,
                title: context.l10n.displayPricesInUsd,
                subtitle: tokenPricer.sourceLine,
              ),
              SettingsRow(
                icon: Icons.visibility_off_outlined,
                title: context.l10n.displayHideBalances,
                subtitle: context.l10n.displayHideBalancesSubtitle,
                trailing: Switch(
                  value: privacyService.hideBalances,
                  onChanged: (v) => privacyService.setHideBalances(v),
                ),
              ),
            ],
          ),
          SettingsNote(priceSourceBlurb),
        ],
      ),
    );
  }
}
