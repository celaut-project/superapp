import 'dart:async';
import 'dart:typed_data';

import 'package:argus_wallet/bridge/api/celaut_service.dart';
import 'package:argus_wallet/celaut/chat_client.dart';
import 'package:argus_wallet/celaut/chat_done_watcher.dart';
import 'package:argus_wallet/celaut/conversation_keep_alive.dart';
import 'package:argus_wallet/celaut/conversations.dart';
import 'package:argus_wallet/celaut/payers.dart';
import 'package:argus_wallet/l10n/l10n.dart';
import 'package:argus_wallet/ui/celaut/cards_screen.dart';
import 'package:argus_wallet/ui/celaut/chat_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

InstanceListView _instance({List<int> reels = const [8082], List<int> cards = const [], List<int> web = const []}) =>
    InstanceListView(
      instanceId: 'i1',
      peerId: 'aa' * 32,
      address: 'node.example:53460',
      serviceId: '65' * 32,
      slots: Uint16List.fromList([8080, ...reels, ...cards, ...web]),
      chatSlots: Uint16List.fromList([8080]),
      cardsSlots: Uint16List.fromList(cards),
      reelsSlots: Uint16List.fromList(reels),
      webSlots: Uint16List.fromList(web),
      startedAt: 1760000000,
      startChargeMu: '1000',
      refundMu: '',
      name: 'Echo',
      alias: '',
      title: '',
    );

Future<void> _openChat(
  WidgetTester tester,
  InstanceListView instance,
  List<int> opened, {
  ChatClient? chat,
}) async {
  SharedPreferences.setMockInitialValues({});
  await tester.pumpWidget(MaterialApp(
    localizationsDelegates: AppLocalizations.localizationsDelegates,
    supportedLocales: AppLocalizations.supportedLocales,
    home: ChatScreen(
      instance: instance,
      port: 1,
      chat: chat ?? _LinkChat(),
      wallets: _Wallets(),
      keepAlive: _KeepAlive(),
      typewriter: false,
      watcher: ChatDoneWatcher(
        holds: ForegroundHolds(isAndroid: false),
        isMuted: (_) => false,
        timer: (d, f) => _NoTimer(),
        connect: (_) async => throw Exception('no tunnel in this test'),
      ),
      notes: ConversationNotes(),
      loadStatus: (_) async =>
          InstanceStatusView(instanceBalanceMu: '900', costSoFarMu: '100', streamsOpened: BigInt.one),
      // The tunnel never opens in this test: the feed page waits.
      openTunnel: (id, slot) {
        opened.add(slot);
        return Completer<int>().future;
      },
    ),
  ));
  await tester.pumpAndSettle();
}

void main() {
  test('a button only for a reels slot of the instance', () {
    final i = _instance(cards: [8081], web: [3000]);
    expect(slotKindOf(i, 8082), SlotKind.reels);
    expect(slotLinkButtonKind(i, const ChatSlotLink(port: 8082)), SlotKind.reels);
    expect(slotLinkButtonKind(i, const ChatSlotLink(port: 8081)), SlotKind.cards);
    expect(slotLinkButtonKind(i, const ChatSlotLink(port: 3000)), SlotKind.web);
    // The conversation itself, and a port that is not a slot of the instance.
    expect(slotLinkButtonKind(i, const ChatSlotLink(port: 8080)), isNull);
    expect(slotLinkButtonKind(i, const ChatSlotLink(port: 9999)), isNull);
  });

  testWidgets('the message shows a button; the feed opens only after a tap', (tester) async {
    final opened = <int>[];
    await _openChat(tester, _instance(), opened);
    expect(find.byKey(const Key('chat-slot-link-2-8082')), findsOneWidget);
    expect(find.text('Open the feed'), findsOneWidget);
    // No button for a port that is not a slot of the instance.
    expect(find.byKey(const Key('chat-slot-link-2-9999')), findsNothing);
    expect(opened, isEmpty);
    expect(find.byKey(const Key('reels-screen')), findsNothing);
    await tester.tap(find.byKey(const Key('chat-slot-link-2-8082')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    expect(opened, [8082]);
    expect(find.byKey(const Key('reels-screen')), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a link with no label shows the text of the reels slot', (tester) async {
    await _openChat(tester, _instance(), [], chat: _LinkChat(label: ''));
    expect(find.text('Open reels'), findsWidgets);
    expect(find.byKey(const Key('chat-slot-link-2-8082')), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the menu has "Open reels" only when the instance has a reels slot; it opens the feed',
      (tester) async {
    final opened = <int>[];
    await _openChat(tester, _instance(), opened);
    await tester.tap(find.byKey(const Key('chat-menu')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-menu-reels')), findsOneWidget);
    expect(find.byKey(const Key('chat-menu-cards')), findsNothing);
    await tester.tap(find.byKey(const Key('chat-menu-reels')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    expect(opened, [8082]);
    expect(find.byKey(const Key('reels-screen')), findsOneWidget);
    await tester.pumpWidget(const SizedBox());

    await _openChat(tester, _instance(reels: const [], cards: [8081]), []);
    await tester.tap(find.byKey(const Key('chat-menu')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-menu-reels')), findsNothing);
    expect(find.byKey(const Key('chat-menu-cards')), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });
}

/// A chat client with no network: one answer that points to the reels slot 8082, and to a
/// port that is not a slot.
class _LinkChat extends ChatClient {
  _LinkChat({String label = 'Open the feed'}) : super(port: 0) {
    _messages = [
      const ChatMessage(seq: 1, role: 'user', text: '/reels', id: 'm1'),
      ChatMessage(
        seq: 2,
        role: 'assistant',
        text: 'Your feed is ready.',
        id: 'm2',
        slotLinks: [ChatSlotLink(port: 8082, label: label), const ChatSlotLink(port: 9999)],
      ),
    ];
  }

  late final List<ChatMessage> _messages;

  @override
  List<ChatMessage> get messages => List.unmodifiable(_messages);
  @override
  int get count => _messages.length;
  @override
  bool get streaming => true;
  @override
  bool get awaitingAnswer => false;
  @override
  Future<void> sync() async {}
  @override
  Future<void> syncWhenStarted({Duration limit = const Duration(minutes: 2), Future<void> Function(Duration)? wait}) async {}
}

class _KeepAlive implements ConversationKeepAlive {
  @override
  Future<void> start() async {}
  @override
  Future<void> waiting(bool on) async {}
  @override
  Future<void> stop() async {}
}

class _Wallets implements FullWallets {
  @override
  Future<List<PayerWallet>> payers() async => const [];
  @override
  Future<bool> unlock(BuildContext context, PayerWallet wallet) async => true;
}

class _NoTimer implements Timer {
  @override
  void cancel() {}
  @override
  bool get isActive => false;
  @override
  int get tick => 0;
}
