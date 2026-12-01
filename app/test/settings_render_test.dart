// The settings screens, drawn from sample data on a 390x844 phone in the looks of the gallery (galleryLooks in
// support/render_harness.dart). Each screen fails on a layout error. To also save PNGs under
// <repo>/ui-renders/screens/settings/:
//
//   ARGUS_UI_RENDERS=1 flutter test test/settings_render_test.dart

import 'package:argus_wallet/bridge/api/celaut_package.dart';
import 'package:argus_wallet/bridge/frb_generated.dart';
import 'package:argus_wallet/build_info.dart';
import 'package:argus_wallet/celaut/cards_effects.dart';
import 'package:argus_wallet/celaut/chat_prefs.dart';
import 'package:argus_wallet/services/address_label_service.dart';
import 'package:argus_wallet/services/contacts_service.dart';
import 'package:argus_wallet/services/linux_app.dart';
import 'package:argus_wallet/services/motion_cues.dart';
import 'package:argus_wallet/services/network_controller.dart';
import 'package:argus_wallet/services/preview/preview_service.dart';
import 'package:argus_wallet/services/privacy_service.dart';
import 'package:argus_wallet/services/update_service.dart';
import 'package:argus_wallet/ui/settings/about_page.dart';
import 'package:argus_wallet/ui/settings/address_book_page.dart';
import 'package:argus_wallet/ui/settings/cards_settings_page.dart';
import 'package:argus_wallet/ui/settings/chat_settings_page.dart';
import 'package:argus_wallet/ui/settings/display_settings_page.dart';
import 'package:argus_wallet/ui/settings/network_settings_page.dart';
import 'package:argus_wallet/ui/settings/palette_picker_page.dart';
import 'package:argus_wallet/ui/settings/preview_settings_page.dart';
import 'package:argus_wallet/ui/settings/registry_settings_page.dart';
import 'package:argus_wallet/ui/settings/security_settings_page.dart';
import 'package:argus_wallet/ui/settings/wallet_settings_page.dart';
import 'package:argus_wallet/ui/settings_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/apk_fixture.dart';
import 'support/home_harness.dart';
import 'support/render_harness.dart';
import 'support/update_fakes.dart';

const _wallet = 'w-main';
const _vanity = '9evoke9Rk4VQ7pMfXa1nG2sT8wLcYe3HdJ5uBq6ZhNv0xKmPoW';
const _zero = '9fRAxbQ2mTe8LwZk5Ny7cVh3PdG6uJs1BqX4aKoHnYtMv9WEeR';
const _alice = '9eatpGQdYNjTi5ZZLK7Bo7C3ms6oECPnxbQTRn6sDcBNLMYSCa8';
const _bob = '9hY16vzHmmfyVBwKeFGHvb2bMFsG94A1u7To1QWtUokACyFVENQ';
const _shop = '9gNvAv97W71Wm33GoXgSQBFJxinFubKvE6wh2dEhFTSgYEe783j';

const _contacts = '[{"id":"c1","name":"Alice","address":"$_alice"},'
    '{"id":"c2","name":"Bob (mining pool)","address":"$_bob"},'
    '{"id":"c3","name":"Coffee shop","address":"$_shop"}]';
const _labels = '[{"address":"$_vanity","label":"Savings"},'
    '{"address":"$_zero","label":"Change"},'
    '{"address":"$_alice","label":"Cold storage"}]';

/// The native stand-in: the home stand-in, plus the space that the Celaut services take.
class _Api extends HomeApi {
  @override
  Future<PackagesStorageView> crateApiCelautPackageCelautPackagesStorage({required String dir}) async =>
      PackagesStorageView(
        services: 3,
        withoutFilesystem: 1,
        libraryBytes: BigInt.from(184 * 1024 * 1024),
        downloadsBytes: BigInt.from(12 * 1024 * 1024),
        incomingBytes: BigInt.zero,
      );
}

/// The keystore of the phone: one wallet, and the path of the Celaut database.
void _keystore(WidgetTester tester, {List<String> wallets = const [_wallet]}) {
  final messenger = tester.binding.defaultBinaryMessenger;
  messenger.setMockMethodCallHandler(secureStorageChannel, (call) async {
    switch (call.method) {
      case 'listWalletIds':
        return wallets;
      case 'hasEncryptedSeed':
        return wallets.isNotEmpty;
      case 'celautDbPath':
        return '/data/user/0/celaut/files/celaut.db';
      default:
        return null;
    }
  });
  addTearDown(() => messenger.setMockMethodCallHandler(secureStorageChannel, null));
}

/// The wallet of the app, with a pinned vanity address.
Future<void> _seedWallet(WidgetTester tester) async {
  _keystore(tester);
  await tester.runAsync(
    () => saveWallet(_wallet, name: 'Main', address0: _zero, pinnedIndex: 275, pinnedAddress: _vanity),
  );
}

/// The nodes as after a probe: one in use, one off, and two more that a search found.
void _network() {
  final c = networkController;
  c.nodes = [for (final url in NetworkController.defaultNodes) NodeEntry(url: url)];
  c.nodes[3].enabled = false;
  c.preferredUrl = null;
  c.activeUrl = NetworkController.defaultNodes.first;
  c.height = 1623456;
  c.probing = false;
  c.discovering = false;
  final urls = NetworkController.defaultNodes;
  c.probes
    ..clear()
    ..[urls[0]] = NodeProbe(url: urls[0], ok: true, height: 1623456, extraIndex: true, indexedHeight: 1623456)
    ..[urls[1]] = NodeProbe(url: urls[1], ok: true, height: 1623455, extraIndex: true, indexedHeight: 1623440)
    ..[urls[2]] = NodeProbe(url: urls[2], ok: true, height: 1623456, extraIndex: false)
    ..[urls[4]] = NodeProbe(url: urls[4], ok: false, error: 'timeout');
  c.discovered = [
    NodeProbe(url: 'https://peer-one.example', ok: true, height: 1623456, extraIndex: true, indexedHeight: 1623456),
    NodeProbe(url: 'https://peer-two.example', ok: true, height: 1623454, extraIndex: false),
  ];
  c.lastSearch = const NodeSearchResult(nodesAsked: 4, nodesAnswered: 4, candidates: 9, checked: 6, reachable: 2);
}

/// A release newer than this build, with notes and an APK for each kind of phone.
ReleaseInfo _release() {
  final parts = appVersion.split('.');
  final next = '${parts[0]}.${parts[1]}.${int.parse(parts[2]) + 1}';
  Uri url(String name) => Uri.parse('https://github.com/celaut-project/superapp/releases/download/v$next/$name');
  return ReleaseInfo(
    version: AppVersion.tryParse(next)!,
    notes: 'Chat: contracts and services as cards.\nThemes: a compact picker.\nFixes for the Linux app.',
    publishedAt: DateTime.utc(2026, 11, 28, 12),
    assets: [
      ReleaseAsset(name: 'superapp-$next-arm64-v8a.apk', size: 50254123, url: url('superapp-$next-arm64-v8a.apk')),
      ReleaseAsset(name: 'superapp-$next-universal.apk', size: 101372707, url: url('superapp-$next-universal.apk')),
    ],
  );
}

/// An update service with a signing certificate, as on a phone.
UpdateService _updates() => UpdateService(
      platform: FakePlatform(null)..certificates = [fakeCertificate(7)],
      current: AppVersion.tryParse(appVersion),
    );

void main() {
  late UpdateService about;

  setUpAll(() async {
    RustLib.initMock(api: _Api());
    await loadAppFonts();
  });

  // The app-wide services are shared by all the tests of this file: each test starts from the same state.
  setUp(() async {
    SharedPreferences.setMockInitialValues({'argus_contacts': _contacts, 'argus_address_labels': _labels});
    await contactsService.load();
    await addressLabelService.load();
    await chatPrefs.load();
    await motionCues.load();
    await privacyService.load();
    await previewSettings.load();
    await updateService.ensureLoaded();
    updateService.available = null;
    _network();
  });

  renderScreen('settings/hub', SettingsScreen.new, setUp: _seedWallet, fullPage: true);
  renderScreen(
    'settings/hub-update',
    SettingsScreen.new,
    setUp: (tester) async {
      await _seedWallet(tester);
      updateService.available = _release();
      addTearDown(() => updateService.available = null);
    },
  );

  renderScreen(
    'settings/about',
    () => AboutPage(updates: about),
    setUp: (tester) async => about = _updates(),
    fullPage: true,
  );
  renderScreen(
    'settings/about-update',
    () => AboutPage(updates: about),
    setUp: (tester) async {
      about = _updates();
      await about.ensureLoaded();
      about
        ..enabled = true
        ..lastChecked = DateTime.now().subtract(const Duration(hours: 3))
        ..available = _release();
    },
    fullPage: true,
  );

  renderScreen('settings/address-book', AddressBookPage.new);
  renderScreen(
    'settings/address-book-empty',
    AddressBookPage.new,
    setUp: (tester) async {
      SharedPreferences.setMockInitialValues({'argus_contacts': '[]', 'argus_address_labels': '[]'});
      await tester.runAsync(() async {
        await contactsService.load();
        await addressLabelService.load();
      });
    },
  );

  const phone = CardsDevice(hasGyroscope: true, hasVibrator: true);
  renderScreen('settings/cards', () => CardsSettingsPage(settings: CardsSettings(device: phone)), fullPage: true);
  renderScreen(
    'settings/cards-all-on',
    () => CardsSettingsPage(
      settings: CardsSettings(device: phone)
        ..sounds = true
        ..gestures = true,
    ),
    fullPage: true,
  );

  renderScreen('settings/chat', ChatSettingsPage.new, fullPage: true);

  renderScreen('settings/display', DisplaySettingsPage.new, fullPage: true);
  renderScreen(
    'settings/display-motion-automatic',
    DisplaySettingsPage.new,
    setUp: (tester) async {
      SharedPreferences.setMockInitialValues({'argus_vehicle_motion_cues_mode': 'automatic'});
      await tester.runAsync(motionCues.load);
    },
    fullPage: true,
  );

  renderScreen('settings/network', NetworkSettingsPage.new, fullPage: true);

  renderScreen('settings/palette-picker', () => const PalettePickerPage(brightness: Brightness.dark), fullPage: true);
  renderScreen(
    'settings/palette-picker-light',
    () => const PalettePickerPage(brightness: Brightness.light),
    fullPage: true,
  );
  renderScreen(
    'settings/palette-picker-harry-potter',
    () => const PalettePickerPage(brightness: Brightness.dark),
    act: (tester) => tester.tap(find.byKey(const Key('palette-folder-group:harryPotter'))),
    fullPage: true,
  );

  renderScreen(
    'settings/preview',
    PreviewSettingsPage.new,
    setUp: (tester) async {
      SharedPreferences.setMockInitialValues({'preview_gateway': 'https://ipfs.io'});
      await tester.runAsync(previewSettings.load);
    },
  );

  renderScreen('settings/registry', RegistrySettingsPage.new, fullPage: true);
  renderScreen(
    'settings/registry-invalid',
    RegistrySettingsPage.new,
    act: (tester) async {
      await tester.enterText(find.byKey(const Key('registry-type-objective')), 'abc123');
      FocusManager.instance.primaryFocus?.unfocus();
    },
    fullPage: true,
  );

  renderScreen('settings/security', () => const SecuritySettingsPage(walletId: _wallet), fullPage: true);
  renderScreen(
    'settings/security-linux',
    () => const SecuritySettingsPage(walletId: _wallet),
    setUp: (tester) async {
      debugLinuxAppOverride = true;
      addTearDown(() => debugLinuxAppOverride = null);
    },
    fullPage: true,
  );
  renderScreen(
    'settings/security-auto-lock',
    () => const SecuritySettingsPage(walletId: _wallet),
    act: (tester) => tester.tap(find.byIcon(Icons.timer_outlined)),
  );

  renderScreen('settings/wallet', () => const WalletSettingsPage(walletId: _wallet), setUp: _seedWallet);
  renderScreen(
    'settings/wallet-remove',
    () => const WalletSettingsPage(walletId: _wallet),
    setUp: _seedWallet,
    act: (tester) async {
      final remove = find.byIcon(Icons.delete_outline);
      await tester.scrollUntilVisible(remove, 300, scrollable: find.byType(Scrollable).first);
      await tester.tap(remove);
    },
  );
}
