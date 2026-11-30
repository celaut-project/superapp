import 'dart:typed_data';

import 'package:argus_wallet/celaut/chat/gen/chat.pbgrpc.dart' as pb;
import 'package:argus_wallet/celaut/chat_artifacts.dart';
import 'package:argus_wallet/celaut/chat_client.dart';
import 'package:argus_wallet/celaut/service_presets.dart';
import 'package:argus_wallet/l10n/l10n.dart';
import 'package:argus_wallet/services/ergopay_service.dart';
import 'package:argus_wallet/ui/celaut/chat_artifact_card.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/fake_chat_service.dart';

pb.ContractCard contract({String id = 'c1', String title = 'Pay the hosting', Uint8List? tx, String text = ''}) =>
    pb.ContractCard(artifactId: id, title: title, text: text, reducedTx: tx ?? Uint8List.fromList([1, 2, 3, 4]));

pb.ServiceCard service({
  String id = 's1',
  String title = 'Echo chat',
  List<int>? hash,
  List<int>? type,
  List<pb.ServiceVariable> variables = const [],
}) =>
    pb.ServiceCard(
      artifactId: id,
      title: title,
      service: pb.Hash(type: type ?? ChatClient.sha3Type, value: hash ?? List.filled(32, 0xab)),
      variables: variables,
    );

void main() {
  group('ChatContract.of', () {
    test('reads a contract', () {
      final c = ChatContract.of(contract(text: 'Monthly fee'))!;
      expect(c.artifactId, 'c1');
      expect(c.title, 'Pay the hosting');
      expect(c.text, 'Monthly fee');
      expect(c.reducedTx, [1, 2, 3, 4]);
    });

    test('drops a contract that breaks a rule', () {
      expect(ChatContract.of(contract(tx: Uint8List(0))), isNull);
      expect(ChatContract.of(contract(tx: Uint8List(ChatContract.maxTxBytes + 1))), isNull);
      expect(ChatContract.of(contract(id: '')), isNull);
      expect(ChatContract.of(contract(id: 'a b')), isNull);
      expect(ChatContract.of(contract(title: '   ')), isNull);
      expect(ChatContract.of(contract(title: 'x' * 129)), isNull);
      expect(ChatContract.of(contract(text: 'x' * 1025)), isNull);
    });

    test('makes the title one line and removes the characters that change the direction', () {
      final c = ChatContract.of(contract(title: 'Pay\n\u202ethe\u2066 hosting'))!;
      expect(c.title, 'Pay the hosting');
    });

    test('the ErgoPay link gives back the same bytes', () {
      final bytes = Uint8List.fromList([for (var i = 0; i < 200; i++) (i * 37) & 255]);
      final c = ChatContract.of(contract(tx: bytes))!;
      final link = parseErgoPayLink(c.ergoPayLink);
      expect(link, isA<StaticErgoPayLink>());
      expect((link! as StaticErgoPayLink).reducedTx, bytes);
    });
  });

  group('ChatServiceCard.of', () {
    test('reads a service by its hash, with its variables', () {
      final s = ChatServiceCard.of(service(variables: [pb.ServiceVariable(name: 'MODEL', value: 'small')]))!;
      expect(s.serviceId, 'ab' * 32);
      expect(s.variables, hasLength(1));
      expect(s.variables.single.name, 'MODEL');
      expect(s.variables.single.value, 'small');
      expect(s.variables.single.kind, PresetValueKind.text);
    });

    test('drops a hash that is not SHA3-256 of 32 bytes', () {
      expect(ChatServiceCard.of(service(hash: List.filled(31, 1))), isNull);
      expect(ChatServiceCard.of(service(hash: List.filled(33, 1))), isNull);
      expect(ChatServiceCard.of(service(type: List.filled(32, 7))), isNull);
      expect(ChatServiceCard.of(pb.ServiceCard(artifactId: 's', title: 'x')), isNull);
    });

    test('drops a card with a variable that the node would refuse', () {
      expect(ChatServiceCard.of(service(variables: [pb.ServiceVariable(name: 'bad name', value: 'x')])), isNull);
      expect(ChatServiceCard.of(service(variables: [pb.ServiceVariable(name: '', value: 'x')])), isNull);
      expect(
        ChatServiceCard.of(
          service(variables: [pb.ServiceVariable(name: 'A', value: '1'), pb.ServiceVariable(name: 'A', value: '2')]),
        ),
        isNull,
      );
      expect(
        ChatServiceCard.of(
          service(variables: [for (var i = 0; i < 33; i++) pb.ServiceVariable(name: 'V$i', value: 'x')]),
        ),
        isNull,
      );
    });
  });

  group('ChatArtifact.fromParts', () {
    test('keeps the order, skips other parts and repeated ids', () {
      final parts = [
        pb.ContentPart(text: pb.TextContent(text: 'Here')),
        pb.ContentPart(contract: contract(id: 'a')),
        pb.ContentPart(service: service(id: 'b')),
        pb.ContentPart(contract: contract(id: 'a', title: 'Other')),
        pb.ContentPart(contract: contract(id: 'bad id')),
      ];
      final out = ChatArtifact.fromParts(parts);
      expect([for (final a in out) a.artifactId], ['a', 'b']);
      expect(out[0], isA<ChatContract>());
      expect(out[1], isA<ChatServiceCard>());
    });

    test('keeps at most four', () {
      final out = ChatArtifact.fromParts([for (var i = 0; i < 6; i++) pb.ContentPart(contract: contract(id: 'c$i'))]);
      expect(out, hasLength(ChatArtifact.maxPerMessage));
    });
  });

  group('ServicePresets.saveFromCard', () {
    setUp(() => SharedPreferences.setMockInitialValues({}));

    final vars = [const PresetVariable.text('MODEL', 'small')];

    test('saves a preset with the variables of the card', () async {
      final presets = ServicePresets();
      final p = await presets.saveFromCard(serviceId: 'AB' * 32, name: ' Echo  chat ', variables: vars);
      expect(p, isNotNull);
      expect(p!.serviceId, 'ab' * 32);
      expect(p.name, 'Echo chat');
      expect(p.known, isTrue);
      expect(p.variables.single.value, 'small');
      expect(presets.savedFromCard('ab' * 32, vars), p);
    });

    test('the same card saved twice gives the same preset; other variables make another', () async {
      final presets = ServicePresets();
      final a = await presets.saveFromCard(serviceId: 'ab' * 32, name: 'A', variables: vars);
      final b = await presets.saveFromCard(serviceId: 'ab' * 32, name: 'B', variables: vars);
      expect(b!.id, a!.id);
      final c = await presets.saveFromCard(
        serviceId: 'ab' * 32,
        name: 'C',
        variables: [const PresetVariable.text('MODEL', 'large')],
      );
      expect(c!.id, isNot(a.id));
      expect(presets.presets, hasLength(2));
    });

    test('a blank name or a full wheel saves nothing', () async {
      final presets = ServicePresets();
      expect(await presets.saveFromCard(serviceId: 'ab' * 32, name: '  ', variables: vars), isNull);
      for (var i = 0; i < ServicePresets.maxPresets; i++) {
        await presets.saveFromCard(
          serviceId: 'ab' * 32,
          name: 'P$i',
          variables: [PresetVariable.text('V', '$i')],
        );
      }
      expect(presets.full, isTrue);
      expect(await presets.saveFromCard(serviceId: 'cd' * 32, name: 'More', variables: const []), isNull);
    });

    test('survives a restart', () async {
      final first = ServicePresets();
      await first.saveFromCard(serviceId: 'ab' * 32, name: 'Echo', variables: vars);
      final second = ServicePresets();
      await second.load();
      expect(second.presets, hasLength(1));
      expect(second.savedFromCard('ab' * 32, vars), isNotNull);
    });
  });

  group('on the wire', () {
    late FakeChatService svc;
    late TcpProxy proxy;
    late ChatClient chat;

    setUp(() async {
      svc = FakeChatService();
      proxy = TcpProxy(await svc.start());
      await proxy.start();
      chat = ChatClient(port: proxy.port, callTimeout: const Duration(seconds: 5));
    });

    tearDown(() async {
      await chat.close();
      await proxy.stop();
      await svc.stop();
    });

    test('only a done answer of the service has artifacts', () async {
      svc.user('go');
      svc.assistant('here', extra: [
        pb.ContentPart(contract: contract()),
        pb.ContentPart(service: service()),
      ]);
      svc.assistant('open', status: pb.MessageStatus.MESSAGE_STATUS_IN_PROGRESS, extra: [
        pb.ContentPart(contract: contract(id: 'c2')),
      ]);
      svc.user('', extra: [pb.ContentPart(contract: contract(id: 'c3'))]);
      svc.assistant('bad', extra: [pb.ContentPart(contract: contract(tx: Uint8List(0)))]);
      await chat.sync();
      final m = chat.messages;
      expect([for (final a in m[1].artifacts) a.artifactId], ['c1', 's1']);
      expect(m[2].artifacts, isEmpty);
      expect(m[3].artifacts, isEmpty);
      expect(m[4].artifacts, isEmpty);
      // The text of the message is only the text part: an artifact is not text.
      expect(m[1].text, 'here');
    });
  });

  group('ChatArtifactCard', () {
    Future<void> show(WidgetTester tester, ChatArtifact a, {ArtifactDecision? decision, Map<String, int>? taps}) {
      void tap(String name) => taps?.update(name, (n) => n + 1, ifAbsent: () => 1);
      return tester.pumpWidget(MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(
          body: ChatArtifactCard(
            artifact: a,
            decision: decision,
            onSpend: () => tap('spend'),
            onReject: () => tap('reject'),
            onSave: () => tap('save'),
            onRun: () => tap('run'),
          ),
        ),
      ));
    }

    testWidgets('a contract shows its title, says that the text is not checked, and has two buttons', (tester) async {
      final taps = <String, int>{};
      await show(tester, ChatContract.of(contract(text: 'Monthly fee'))!, taps: taps);
      expect(find.text('Pay the hosting'), findsOneWidget);
      expect(find.text('Monthly fee'), findsOneWidget);
      expect(find.byKey(const Key('chat-artifact-note-c1')), findsOneWidget);
      await tester.tap(find.byKey(const Key('chat-artifact-spend-c1')));
      await tester.tap(find.byKey(const Key('chat-artifact-reject-c1')));
      expect(taps, {'spend': 1, 'reject': 1});
      expect(find.byKey(const Key('chat-artifact-run-c1')), findsNothing);
    });

    testWidgets('a service shows a short hash and its variables, and can be saved or run', (tester) async {
      final taps = <String, int>{};
      final s = ChatServiceCard.of(service(variables: [pb.ServiceVariable(name: 'MODEL', value: 'small')]))!;
      await show(tester, s, taps: taps);
      expect(find.byKey(const Key('chat-artifact-hash-s1')), findsOneWidget);
      expect(find.textContaining('abababab…abababab'), findsOneWidget);
      expect(find.text('1 variable'), findsOneWidget);
      await tester.tap(find.byKey(const Key('chat-artifact-save-s1')));
      await tester.tap(find.byKey(const Key('chat-artifact-run-s1')));
      expect(taps, {'save': 1, 'run': 1});
      expect(find.byKey(const Key('chat-artifact-spend-c1')), findsNothing);
    });

    testWidgets('after a decision, the buttons are gone and the decision shows', (tester) async {
      final taps = <String, int>{};
      await show(
        tester,
        ChatContract.of(contract())!,
        decision: const ArtifactDecision('Spent', detail: 'abcd…1234'),
        taps: taps,
      );
      expect(find.byKey(const Key('chat-artifact-decision-c1')), findsOneWidget);
      expect(find.textContaining('Spent', findRichText: true), findsOneWidget);
      expect(find.byKey(const Key('chat-artifact-spend-c1')), findsNothing);
      expect(find.byKey(const Key('chat-artifact-reject-c1')), findsNothing);
    });
  });
}
