// The Celaut screens, drawn from sample data on a 390x844 phone in the looks of the gallery (galleryLooks in
// support/render_harness.dart). Each screen fails on a layout error. To also save PNGs under
// <repo>/ui-renders/screens/celaut/:
//
//   ARGUS_UI_RENDERS=1 flutter test test/celaut_render_test.dart

import 'dart:async';
import 'dart:typed_data';

import 'package:argus_wallet/bridge/api/celaut.dart';
import 'package:argus_wallet/bridge/api/celaut_catalog.dart';
import 'package:argus_wallet/bridge/api/celaut_deposit.dart';
import 'package:argus_wallet/bridge/api/celaut_env.dart';
import 'package:argus_wallet/bridge/api/celaut_health.dart';
import 'package:argus_wallet/bridge/api/celaut_home.dart';
import 'package:argus_wallet/bridge/api/celaut_invite.dart';
import 'package:argus_wallet/bridge/api/celaut_network.dart';
import 'package:argus_wallet/bridge/api/celaut_package.dart';
import 'package:argus_wallet/bridge/api/celaut_receipts.dart';
import 'package:argus_wallet/bridge/api/celaut_service.dart';
import 'package:argus_wallet/bridge/api/celaut_service_info.dart';
import 'package:argus_wallet/bridge/api/celaut_support.dart';
import 'package:argus_wallet/bridge/frb_generated.dart';
import 'package:argus_wallet/celaut/attachment_picker.dart';
import 'package:argus_wallet/celaut/auto_top_up.dart';
import 'package:argus_wallet/celaut/cards_client.dart';
import 'package:argus_wallet/celaut/cards_effects.dart';
import 'package:argus_wallet/celaut/chat/gen/cards.pb.dart' as cpb;
import 'package:argus_wallet/celaut/chat_artifacts.dart';
import 'package:argus_wallet/celaut/chat_client.dart';
import 'package:argus_wallet/celaut/chat_corrector.dart' show CorrectorReport;
import 'package:argus_wallet/celaut/chat_done_watcher.dart';
import 'package:argus_wallet/celaut/chat_groups.dart';
import 'package:argus_wallet/celaut/chat_prefs.dart';
import 'package:argus_wallet/celaut/conversation_keep_alive.dart';
import 'package:argus_wallet/celaut/conversations.dart';
import 'package:argus_wallet/celaut/egress.dart';
import 'package:argus_wallet/celaut/env_store.dart';
import 'package:argus_wallet/celaut/incoming_package.dart';
import 'package:argus_wallet/celaut/launcher.dart';
import 'package:argus_wallet/celaut/maintenance_price.dart';
import 'package:argus_wallet/celaut/network_route.dart';
import 'package:argus_wallet/celaut/node_health_monitor.dart';
import 'package:argus_wallet/celaut/overview_cache.dart';
import 'package:argus_wallet/celaut/package_library.dart';
import 'package:argus_wallet/celaut/payers.dart';
import 'package:argus_wallet/celaut/service_presets.dart';
import 'package:argus_wallet/celaut/stopped_filter.dart';
import 'package:argus_wallet/celaut/wallet_money.dart';
import 'package:argus_wallet/l10n/l10n.dart';
import 'package:argus_wallet/ui/celaut/auto_top_up_screen.dart';
import 'package:argus_wallet/ui/celaut/balancer_screen.dart';
import 'package:argus_wallet/ui/celaut/cards_screen.dart';
import 'package:argus_wallet/ui/celaut/chat_screen.dart';
import 'package:argus_wallet/ui/celaut/chats_screen.dart';
import 'package:argus_wallet/ui/celaut/compute_home_screen.dart';
import 'package:argus_wallet/ui/celaut/deposit_screen.dart';
import 'package:argus_wallet/ui/celaut/env_questions_screen.dart';
import 'package:argus_wallet/ui/celaut/env_variables_screen.dart';
import 'package:argus_wallet/ui/celaut/import_sheet.dart';
import 'package:argus_wallet/ui/celaut/instance_actions.dart';
import 'package:argus_wallet/ui/celaut/instance_info_screen.dart';
import 'package:argus_wallet/ui/celaut/instance_list.dart';
import 'package:argus_wallet/ui/celaut/known_nodes_screen.dart';
import 'package:argus_wallet/ui/celaut/launch_failure_sheet.dart';
import 'package:argus_wallet/ui/celaut/move_mu_sheet.dart';
import 'package:argus_wallet/ui/celaut/network_screen.dart';
import 'package:argus_wallet/ui/celaut/node_connect_screen.dart';
import 'package:argus_wallet/ui/celaut/objective_detail_screen.dart';
import 'package:argus_wallet/ui/celaut/run_service_screen.dart';
import 'package:argus_wallet/ui/celaut/run_service_section.dart';
import 'package:argus_wallet/ui/celaut/service_info_screen.dart';
import 'package:argus_wallet/ui/celaut/service_screen.dart';
import 'package:argus_wallet/ui/celaut/support_chat_screen.dart';
import 'package:fixnum/fixnum.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/fake_bitcoin.dart';
import 'support/fake_spending.dart';
import 'support/render_harness.dart';

// ---------------------------------------------------------------------------------------------------------------
// Sample data

const _weights = BalancerWeightsView(price: 1, reputation: 2, onchain: 0.3, donation: 0.3, priority: 2);

final _peerA = 'a4' * 32;
final _peerB = 'b7' * 32;
final _peerC = 'c2' * 32;
final _summarizer = '9b0e4e45d3b078451984895891402a24b24a7f4112522592d7b3e2326aecb4c4';
final _translator = '3f' * 32;
final _reviewer = '5d' * 32;

/// A time on the sample day, in Unix seconds.
int _at(int hour, int minute) => DateTime(2026, 11, 30, hour, minute).millisecondsSinceEpoch ~/ 1000;

InstanceListView _instance(
  String id, {
  required String name,
  required String serviceId,
  String peerId = '',
  String address = 'a.example:8090',
  String alias = '',
  String title = '',
  int startedAt = 0,
  int? stoppedAt,
  String refundMu = '',
  bool chat = true,
}) =>
    InstanceListView(
      instanceId: id,
      peerId: peerId.isEmpty ? _peerA : peerId,
      address: address,
      serviceId: serviceId,
      slots: Uint16List.fromList([8080]),
      chatSlots: Uint16List.fromList(chat ? [8080] : []),
      cardsSlots: Uint16List(0),
      reelsSlots: Uint16List(0),
      webSlots: Uint16List(0),
      startedAt: startedAt == 0 ? _at(9, 0) : startedAt,
      startChargeMu: '1000000',
      name: name,
      alias: alias,
      title: title,
      stoppedAt: stoppedAt,
      refundMu: refundMu,
    );

/// The conversations of the list: running ones, one that does not answer, and a stopped one.
final _conversations = [
  _instance('i-host', name: 'Markdown summarizer', title: 'Hosting for my notes', serviceId: _summarizer,
      startedAt: _at(9, 40)),
  _instance('i-trans', name: 'Translator', serviceId: _translator, startedAt: _at(8, 15),
      address: 'b.example:9000', peerId: _peerB),
  _instance('i-review', name: 'Code reviewer', alias: 'Review of PR 148', serviceId: _reviewer,
      startedAt: _at(7, 5)),
  _instance('i-down', name: 'Echo chat', serviceId: '65' * 32, startedAt: _at(6, 30), address: 'c.example:3',
      peerId: _peerC),
  _instance('i-old', name: 'Image studio', serviceId: '7e' * 32, startedAt: _at(5, 0), stoppedAt: _at(6, 0),
      refundMu: '420000'),
];

/// The last message of each conversation, for the preview of its row.
const _previews = {
  'i-host': ChatMessage(seq: 4, role: 'assistant', text: 'Here is the contract for one month on a.example.'),
  'i-trans': ChatMessage(seq: 2, role: 'user', text: 'Translate the menu into Spanish, please.'),
  'i-review': ChatMessage(seq: 6, role: 'assistant', text: 'Two problems: the loop never ends, and a test fails.'),
  'i-old': ChatMessage(seq: 3, role: 'assistant', text: 'Done. The picture is in the files.'),
};

InstanceStatusView _status(String cost, {String balance = '900000'}) =>
    InstanceStatusView(instanceBalanceMu: balance, costSoFarMu: cost, streamsOpened: BigInt.one);

const _statuses = {'i-host': '125000', 'i-trans': '48200', 'i-review': '1312000'};

ComputeOverviewView _overview() => ComputeOverviewView(
      nodesCounted: 2,
      nodesUnreachable: 1,
      cpuCores: const CoresTotalView(total: 12, known: 12, unknownNodes: 0, atLeast: false),
      memBytes: const BytesTotalView(total: 25769803776, known: 25769803776, unknownNodes: 0, atLeast: false),
      diskBytes: const BytesTotalView(total: null, known: 250000000000, unknownNodes: 1, atLeast: true),
      creditNanoErg: const NanoErgTotalView(total: '19500000', known: '19500000', unknownNodes: 0, atLeast: false),
      paidNanoErg: const NanoErgTotalView(total: '15000000', known: '15000000', unknownNodes: 0, atLeast: false),
      freeNanoErg: const NanoErgTotalView(total: '4500000', known: '4500000', unknownNodes: 0, atLeast: false),
      nodes: [
        NodeComputeView(
          peerId: _peerA,
          address: 'a.example:8090',
          reachable: true,
          cpuCores: 4,
          memBytes: 8589934592,
          diskBytes: 250000000000,
          creditMu: '14500000',
          muPerNanoErg: '1',
          creditNanoErg: '14500000',
          paidMu: '10000000',
          paidNanoErg: '10000000',
          freeMu: '4500000',
          freeNanoErg: '4500000',
          clientUnknown: false,
        ),
        NodeComputeView(
          peerId: _peerB,
          address: 'b.example:9000',
          reachable: true,
          cpuCores: 8,
          memBytes: 17179869184,
          creditMu: '5000000',
          muPerNanoErg: '1',
          creditNanoErg: '5000000',
          paidMu: '5000000',
          paidNanoErg: '5000000',
          freeMu: '0',
          freeNanoErg: '0',
          clientUnknown: false,
        ),
        NodeComputeView(
          peerId: _peerC,
          address: 'c.example:3',
          reachable: false,
          error: 'connection refused',
          clientUnknown: false,
        ),
      ],
      instances: [
        RunningInstanceView(
          instanceId: 'i-host',
          peerId: _peerA,
          serviceId: _summarizer,
          startedAt: _at(9, 40),
          balanceMu: '900000',
          costSoFarMu: '125000',
          costSoFarNanoErg: '125000',
        ),
        RunningInstanceView(
          instanceId: 'i-trans',
          peerId: _peerB,
          serviceId: _translator,
          startedAt: _at(8, 15),
          balanceMu: '450000',
          costSoFarMu: '48200',
          costSoFarNanoErg: '48200',
        ),
      ],
    );

ComputeOverviewView _noNodes() => const ComputeOverviewView(
      nodesCounted: 0,
      nodesUnreachable: 0,
      cpuCores: CoresTotalView(total: null, known: 0, unknownNodes: 0, atLeast: false),
      memBytes: BytesTotalView(total: null, known: 0, unknownNodes: 0, atLeast: false),
      diskBytes: BytesTotalView(total: null, known: 0, unknownNodes: 0, atLeast: false),
      creditNanoErg: NanoErgTotalView(total: null, known: '0', unknownNodes: 0, atLeast: false),
      paidNanoErg: NanoErgTotalView(total: null, known: '0', unknownNodes: 0, atLeast: false),
      freeNanoErg: NanoErgTotalView(total: null, known: '0', unknownNodes: 0, atLeast: false),
      nodes: [],
      instances: [],
    );

KnownNodeView _known(String peer, List<String> addresses, {int deposited = 0, bool trusted = false, int priority = 50}) =>
    KnownNodeView(
      peerId: peer,
      addresses: addresses,
      depositedNanoErg: BigInt.from(deposited),
      trusted: trusted,
      priority: trusted ? 100 : priority,
      setPriority: priority,
    );

final _knownNodes = [
  _known(_peerA, ['a.example:8090'], deposited: 15000000, trusted: true),
  _known(_peerB, ['b.example:9000', 'bxyz4oniontestaddress.onion:9000'], deposited: 5000000, priority: 70),
  _known(_peerC, ['c.example:3']),
];

NodeHealthView _health(String peer, String address, NodeAvailability availability, {int? latency}) =>
    NodeHealthView(
      peerId: peer,
      address: address,
      availability: availability,
      latencyMs: latency,
      checkedAt: _at(9, 50),
      lastOkAt: availability == NodeAvailability.unreachable ? _at(7, 10) : _at(9, 50),
      failures: availability == NodeAvailability.unreachable ? 3 : 0,
      errorKind: availability == NodeAvailability.unreachable ? CelautErrorKind.unreachable : null,
      error: availability == NodeAvailability.unreachable ? 'connection refused' : null,
      nextCheckAt: _at(9, 51),
    );

final _healths = [
  _health(_peerA, 'a.example:8090', NodeAvailability.available, latency: 84),
  _health(_peerB, 'b.example:9000', NodeAvailability.slow, latency: 1450),
  _health(_peerC, 'c.example:3', NodeAvailability.unreachable),
];

final _peerInfo = PeerInfoView(
  peerId: _peerA,
  ts: _at(9, 45),
  uris: [
    NodeUriView(
      ip: '203.0.113.7',
      port: 8090,
      expiryUnixTimestamp: _at(10, 45),
      transport: 'tcp',
      protocols: ['tls', 'http2', 'grpc', 'bee-rpc', 'celaut-gateway'],
    ),
    NodeUriView(ip: '2001:db8::7', port: 8090, expiryUnixTimestamp: 0, transport: 'tcp', protocols: []),
  ],
  rates: [
    KeyValueView(key: 'net_mu_per_gib', value: '2000000'),
    KeyValueView(key: 'tunnel_open_mu', value: '10000'),
    KeyValueView(key: 'modify_deposit_mu', value: '500'),
  ],
  paymentContracts: [
    PaymentContractView(
      ledger: 'ergo, erg',
      muPerUnit: '1',
      details: [
        KeyValueView(key: 'script', value: '0008cd02abab'),
        KeyValueView(key: 'token_id', value: 'ERG'),
      ],
    ),
  ],
  resources: [
    NodeResourcesView(
      architecture: 'linux/amd64',
      cpuCores: 4,
      memLimitBytes: 8 * 1024 * 1024 * 1024,
      diskSpaceBytes: 250000000000,
      benchmark: [KeyValueView(key: 'int_ops_per_sec', value: '123456789')],
    ),
  ],
);

QuoteView _quote(String peer, String host, int port, String cost, {String? compared, String credit = ''}) =>
    QuoteView(
      closesAt: 0,
      onClose: OnCloseView.refuse,
      address: NodeAddress(host: host, port: port),
      peerId: peer,
      costMu: cost,
      initMaintenanceMu: '11990',
      maxMaintenanceMu: '11990',
      maintenanceSecondsLoop: 10,
      priceBounded: false,
      priceVolatility: 0,
      volatilityPeriodSeconds: 0,
      comparedNanoErg: compared,
      clientBalanceMu: credit,
    );

final _quotes = QuotesView(
  quotes: [
    _quote(_peerA, 'a.example', 8090, '1000000', compared: '5316400'),
    _quote(_peerB, 'b.example', 9000, '9000000'),
  ],
  failures: [
    QuoteFailureView(
      opensAt: 0,
      address: const NodeAddress(host: 'c.example', port: 3),
      kind: CelautErrorKind.unreachable,
      message: 'connection refused',
    ),
  ],
);

ObjectiveView _objective(String id, String name, String prose, String domain, List<String> tags, int height,
        int services, double reputation) =>
    ObjectiveView(
      boxId: id,
      name: name,
      prose: prose,
      tags: tags,
      domain: domain,
      height: height,
      serviceIds: [for (var i = 0; i < services; i++) '$id-$i'.padRight(64, '0')],
      publisherReputation: reputation,
    );

/// The catalog of mainnet on 2026-11-05, as the explorer gave it.
final _catalog = [
  _objective('markdown', 'Markdown Summarization', 'Makes a short summary of a long Markdown file.', 'nlp',
      ['summary', 'text'], 1816212, 2, 96e6),
  _objective('satsolver', 'Boolean SAT Solver', 'Decides if a formula can be satisfied.', 'algorithms', ['logic'],
      1816301, 2, 96e6),
  _objective('address', 'Ergo Address Validation', 'Checks that an Ergo address is valid.', 'blockchain', [],
      1816214, 2, 96e6),
  _objective('audit', 'ErgoScript Contract Audit', 'Reads a contract and tells its risks.', 'blockchain-security',
      ['audit'], 1816382, 1, 96e6),
  _objective('market', 'market-strategy', '', 'finance', [], 1844990, 4, 96e6),
  _objective('reserves', 'proof-of-reserves', '', 'finance', [], 1846051, 3, 96e6),
  _objective('satisfiability', 'Boolean Satisfiability Problem Solver', '', 'SAT', [], 1811888, 1, 32e6),
];

List<ObjectiveServiceView> _ranked() => [
      ObjectiveServiceView(serviceId: _summarizer, score: 0.8455, direct: true),
      ObjectiveServiceView(serviceId: 'ab' * 32, score: 0.7, direct: true),
      ObjectiveServiceView(serviceId: 'cd' * 32, score: 0.41, direct: false),
    ];

ProtocolView _p(List<String> tags, [String prose = '']) => ProtocolView(tags: tags, prose: prose);

SysresourcesView _res({double? cores, int? mem, int? disk, List<NamedValueView> bench = const []}) =>
    SysresourcesView(
      cpuCores: cores,
      memBytes: mem == null ? null : BigInt.from(mem),
      diskBytes: disk == null ? null : BigInt.from(disk),
      benchmark: bench,
    );

const _declared = [
  DeclaredVariableView(name: 'OPENAI_API_KEY', tags: ['text'], prose: 'The key of your account at the model API.'),
  DeclaredVariableView(name: 'MODEL', tags: ['text'], prose: 'The model that makes the summaries: small or large.'),
  DeclaredVariableView(name: 'LANGUAGE', tags: ['text'], prose: ''),
];

final _networks = [
  NetworkView(tags: const ['api.openai.com'], prose: 'The model API', formal: '', protocol: [_layer([_p(['https'])])]),
];

/// A service with every part, and a chat port.
ServiceInfoView _serviceInfo() => ServiceInfoView(
      prose: 'Makes a short summary of a long Markdown file. It keeps the headings and the lists.',
      architecture: const ['linux/amd64', 'linux/arm64'],
      filesystemBytes: BigInt.from(536 * 1024 * 1024),
      entryPath: const ['usr', 'bin', 'summarize'],
      resourcesAtInit: _res(
        cores: 1.5,
        mem: 256 * 1024 * 1024,
        disk: 1024 * 1024 * 1024,
        bench: const [NamedValueView(key: 'int_ops_per_sec', value: '1000000')],
      ),
      resourcesAtMost: _res(mem: 512 * 1024 * 1024),
      nodeProtocols: [_layer([_p(['grpc'])])],
      environment: _declared,
      slots: [
        ApiSlotView(
          port: 8080,
          protocol: [_layer([_p(['tcp']), _p(['http2']), _p(['grpc']), _p(['chat'], 'The chat of the summarizer')])],
          rates: [RateView(descriptor: _p(['per-call']), target: [_p(['tcp']), _p(['http2']), _p(['grpc'])],
              scope: 'send', value: '5')],
          chat: true,
        ),
        ApiSlotView(port: 9090, protocol: [_layer([_p(['tcp'])])], rates: [], chat: false),
      ],
      networks: [
        ..._networks,
        const NetworkView(tags: ['*'], prose: '', formal: '', protocol: []),
      ],
      workloads: [
        WorkloadView(initial: false, clause: 0, group: 0, groups: 1, count: 3, resources: _res(cores: 2),
            hasDependency: true),
      ],
      workloadsSkipped: 2,
      partsSkipped: 0,
      apiSkipped: false,
      chat: ChatSupportView.supported,
      chatPort: 8080,
      truncated: false,
    );

ReceiptsView _receipts() => ReceiptsView(
      start: StartReceiptState.valid,
      checkpoints: BigInt.from(12),
      streams: BigInt.from(3),
      droppedStreams: BigInt.zero,
      closed: BigInt.from(2),
      cancelled: BigInt.zero,
      noClose: BigInt.zero,
      faults: const [],
    );

// ---------------------------------------------------------------------------------------------------------------
// Fakes

/// The Rust core in memory: the calls that the screens make by themselves get sample answers. Other calls throw.
class _Api extends RustLibApi {
  @override
  List<KnownNodeView> crateApiCelautHomeCelautKnownNodes() => _knownNodes;

  @override
  String? crateApiCelautHomeCelautClientId({required String peerId}) => '0123456789abcdef0123456789abcdef';

  @override
  List<NodeHealthView> crateApiCelautHealthCelautNodesHealth() => _healths;

  @override
  Future<List<NodeHealthView>> crateApiCelautHealthCelautCheckNodes({required bool force}) async => _healths;

  @override
  List<InstanceListView> crateApiCelautServiceCelautInstances() => const [];

  @override
  List<DepositSentView> crateApiCelautDepositCelautSentDeposits() => const [];

  @override
  Future<DepositNodeView> crateApiCelautDepositCelautDepositNode({required NodeAddress node}) async =>
      DepositNodeView(
        peerId: _peerA,
        payToAddress: '9fRAWhdxEsTcdb8PhGNrZfwqa65zfkuYHAMmkQLcic1gdLSV5vA',
        muPerNanoErg: '1',
        clientBalanceMu: '4500000',
        limitNanoErg: BigInt.from(1000000000),
        depositedNanoErg: BigInt.from(15000000),
      );

  @override
  Future<PeerInfoView> crateApiCelautCelautPeerInfo({
    required String host,
    required int port,
    String? expectedPeerId,
    String? storePath,
  }) async =>
      _peerInfo;

  @override
  Future<QuotesView> crateApiCelautServiceCelautQuoteService({
    required List<NodeAddress> nodes,
    required String serviceIdHex,
    String? initialMu,
  }) async =>
      _quotes;

  @override
  Future<InstanceStatusView> crateApiCelautServiceCelautInstanceStatus({required String instanceId}) async =>
      _status('125000', balance: '875000');

  @override
  Future<String> crateApiCelautServiceCelautInstanceCredit({required String instanceId}) async => '4500000';

  @override
  InstancePlanView crateApiCelautServiceCelautInstancePlan({required String instanceId}) => InstancePlanView(
        keepAlive: false,
        budgetMu: '',
        spentMu: '0',
        maintenanceMu: '11990',
        maintenanceSeconds: 600,
        volatility: 0,
        volatilityPeriodSeconds: 0,
        startedAt: _at(9, 40),
        hibernated: false,
        diskOnly: false,
        wakeFeeMu: '',
        closesAt: 0,
        onClose: OnCloseView.refuse,
      );

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _Wallets implements FullWallets {
  @override
  Future<List<PayerWallet>> payers() async =>
      const [PayerWallet(walletId: 'w1', name: 'Main', balanceNano: 2500000000, open: true)];

  @override
  Future<bool> unlock(BuildContext context, PayerWallet wallet) async => true;
}

class _DepositWallets implements DepositWallets {
  @override
  Future<List<PayerWallet>> payers() async => const [
        PayerWallet(walletId: 'w1', name: 'Main', balanceNano: 2500000000, open: true),
        PayerWallet(walletId: 'w2', name: 'Savings', balanceNano: null, open: false),
      ];

  @override
  Future<bool> unlock(BuildContext context, PayerWallet wallet) async => true;

  @override
  Future<DepositPreparedView> prepare(PayerWallet payer, NodeAddress node, int amountNanoErg) =>
      throw UnimplementedError();

  @override
  Future<String> send(int preparationId) => throw UnimplementedError();
}

class _Weights implements BalancerWeights {
  @override
  BalancerWeightsView current() => _weights;

  @override
  BalancerWeightsView defaults() => _weights;

  @override
  void save(BalancerWeightsView weights) {}
}

/// A chat client with no network: it shows [history] and echoes what the user sends.
class _Chat extends ChatClient {
  _Chat(List<ChatMessage> history, {this.fakeTitle})
      : _messages = [...history],
        super(port: 0);

  final List<ChatMessage> _messages;
  final String? fakeTitle;

  @override
  List<ChatMessage> get messages => List.unmodifiable(_messages);

  @override
  int get count => _messages.length;

  @override
  bool get streaming => false;

  @override
  String? get title => fakeTitle;

  @override
  bool get titleKnown => true;

  @override
  bool get awaitingAnswer => false;

  @override
  bool get canPin => true;

  @override
  Set<String> get accepts => const {'image', 'audio'};

  @override
  Future<void> sync() async {}

  @override
  Future<void> syncWhenStarted({Duration limit = const Duration(minutes: 2), Future<void> Function(Duration)? wait}) =>
      Future.value();

  @override
  Future<Uint8List> readAttachment(int seq, int index) async => Uint8List(0);

  @override
  Future<void> send(String text, {List<OutgoingAttachment> attachments = const [], CorrectorReport? corrector}) async {
    _messages.add(ChatMessage(seq: _messages.length + 1, role: 'user', text: text));
    notifyListeners();
  }
}

class _KeepAlive implements ConversationKeepAlive {
  @override
  Future<void> start() async {}

  @override
  Future<void> waiting(bool on) async {}

  @override
  Future<void> stop() async {}
}

class _NoTimer implements Timer {
  @override
  void cancel() {}

  @override
  bool get isActive => false;

  @override
  int get tick => 0;
}

/// A watcher with no network and no timers.
ChatDoneWatcher _idleWatcher() => ChatDoneWatcher(
      holds: ForegroundHolds(isAndroid: false),
      isMuted: (_) => false,
      timer: (d, f) => _NoTimer(),
      connect: (_) async => throw Exception('no tunnel in a render'),
    );

/// The automatic top-up with no node and no timer.
AutoTopUp _topUp() => AutoTopUp(
      topUp: (id, mu) async => const TopUpView(instanceBalanceMu: '0', clientBalanceMu: '0'),
      instances: () => const [],
      status: (id) async => _status('0'),
      plan: (id) => throw StateError('no plan'),
      setKeepAlive: (id, enabled, budget) {},
      periodic: false,
    );

/// A node of the support chat that keeps [messages].
class _Support implements SupportApi {
  _Support(this.messages);

  final List<SupportMessageView> messages;

  @override
  Future<SupportThreadView> thread(NodeAddress node, int afterSequence) async => SupportThreadView(
        supported: true,
        messages: messages.where((m) => m.sequence.toInt() > afterSequence).toList(),
        latest: messages.isEmpty ? BigInt.zero : messages.last.sequence,
      );

  @override
  Future<SupportSendView> send(NodeAddress node, String body) async =>
      const SupportSendView(supported: true, stored: true, reason: '');
}

SupportMessageView _support(int seq, String body, int minute, {bool operator = false}) => SupportMessageView(
      sequence: BigInt.from(seq),
      ts: _at(9, minute),
      fromOperator: operator,
      body: body,
    );

/// The container of variables in memory.
EnvStore _envStore(Map<String, String> values, {Set<String> plain = const {}}) => EnvStore(
      names: () => [
        for (final n in values.keys.toList()..sort()) EnvNameView(name: n, changedAt: _at(9, 0), sensitive: !plain.contains(n)),
      ],
      get: (n) => values[n],
      set: (n, v, sensitive) => values[n] = v,
      setSensitive: (n, sensitive) {},
      delete: values.remove,
    );

LibraryPackageView _package(String id, String name) => LibraryPackageView(
      serviceId: id,
      name: name,
      path: '/data/packages/library/$id.bee',
      bytes: BigInt.from(562036736),
      importedAt: _at(8, 0),
      nodoExport: true,
      present: true,
      filesystemKept: true,
    );

PackageLibrary _library({bool empty = false}) => PackageLibrary(
      importPackage: (path, name, dir) async => throw UnimplementedError(),
      list: () => empty ? const [] : [_package(_summarizer, 'markdown-summarizer')],
      remove: (_) async {},
      privateDir: () async => '/data',
      storageUsage: (_) async => throw UnimplementedError(),
      keepsNoFilesystem: () => false,
    );

/// A deck of cards that the service shows at once, and that stays open.
CardsClient _cards() {
  final events = StreamController<cpb.DeckEvent>()
    ..add(cpb.DeckEvent(version: Int64(1), deckId: 'shopping-list', deck: _deck()));
  return CardsClient(port: 0, watchOverride: () => events.stream, sendOverride: (_) async {});
}

cpb.Deck _deck() => cpb.Deck(
      deckId: 'shopping-list',
      title: 'Shopping list',
      showProgress: true,
      endText: 'All done. See you at the checkout.',
      actions: [
        cpb.DeckAction(
          actionId: 'later',
          label: 'Not yet',
          icon: cpb.Icon.ICON_LATER,
          direction: cpb.Direction.DIRECTION_LEFT,
        ),
        cpb.DeckAction(
          actionId: 'basket',
          label: 'In the basket',
          icon: cpb.Icon.ICON_CART,
          tone: cpb.Tone.TONE_POSITIVE,
          direction: cpb.Direction.DIRECTION_RIGHT,
        ),
      ],
      cards: [
        cpb.Card(itemId: 'milk', title: 'Milk', text: '2 litres, semi-skimmed', group: 'Dairy'),
        cpb.Card(itemId: 'bread', title: 'Bread', group: 'Bakery', detail: 'Whole grain, sliced.'),
        cpb.Card(
          itemId: 'eggs',
          title: 'Eggs',
          text: 'A box of 12',
          buttons: [cpb.CardButton(actionId: 'remove', label: 'Remove', tone: cpb.Tone.TONE_NEGATIVE)],
        ),
        cpb.Card(itemId: 'apples', title: 'Apples', text: '1 kg', group: 'Fruit'),
      ],
    );

// ---------------------------------------------------------------------------------------------------------------
// Screens

/// The list of conversations, with [instances] in it.
Widget _chats(List<InstanceListView> instances, ConversationNotes notes, StoppedFilter filter) {
  final groups = ChatGroups();
  final topUp = _topUp();
  return ChatsScreen(
    notes: notes,
    groups: groups,
    topUp: topUp,
    presets: ServicePresets(),
    wallets: _Wallets(),
    list: (key, empty) => InstanceList(
      key: key,
      chats: true,
      empty: empty,
      wallets: _Wallets(),
      notes: notes,
      groups: groups,
      topUp: topUp,
      filter: filter,
      bottomPadding: 88,
      load: () => instances,
      loadStatus: (id) async {
        final cost = _statuses[id];
        if (cost == null) throw const CelautError(kind: CelautErrorKind.unreachable, message: 'connection refused');
        return _status(cost);
      },
    ),
  );
}

final _contract = ChatContract(
  artifactId: 'c1',
  title: 'One month of hosting on a.example',
  text: '1.2 ERG to the node, paid once. The instance runs until 30 December.',
  tone: ArtifactTone.warning,
  reducedTx: Uint8List.fromList([1, 2, 3]),
);

final _serviceCard = ChatServiceCard(
  artifactId: 's1',
  title: 'Markdown summarizer',
  text: 'Summarizes long Markdown files with the small model.',
  tone: ArtifactTone.accent,
  serviceId: _summarizer,
  variables: const [PresetVariable.text('MODEL', 'small'), PresetVariable.text('LANGUAGE', 'en')],
);

int _ms(int hour, int minute) => _at(hour, minute) * 1000;

/// A conversation with messages of both sides, a contract and a service.
final _history = [
  ChatMessage(
    seq: 1,
    role: 'user',
    text: 'I need a place to run my Markdown summarizer. Something under 2 ERG a month.',
    id: 'm1',
    createdAt: _ms(9, 41),
  ),
  ChatMessage(
    seq: 2,
    role: 'assistant',
    text: 'I asked **3 nodes** for you:\n\n'
        '- *a.example*: 1.2 ERG a month, 4 cores\n'
        '- *b.example*: 1.8 ERG a month, 8 cores\n'
        '- *c.example*: no answer\n\n'
        'The first one is the cheapest, and it has room now.',
    id: 'm2',
    replyTo: 1,
    createdAt: _ms(9, 41),
  ),
  ChatMessage(seq: 3, role: 'user', text: 'Good. Book the first one, please.', id: 'm3', createdAt: _ms(9, 43)),
  ChatMessage(
    seq: 4,
    role: 'assistant',
    text: 'Here is the contract for one month on a.example, and the service that it runs.',
    id: 'm4',
    replyTo: 3,
    createdAt: _ms(9, 43),
    artifacts: [_contract, _serviceCard],
  ),
];

Widget _chat(List<ChatMessage> history) => ChatScreen(
      instance: _conversations.first,
      port: 1,
      chat: _Chat(history, fakeTitle: history.isEmpty ? null : 'Hosting for my notes'),
      wallets: _Wallets(),
      keepAlive: _KeepAlive(),
      typewriter: false,
      watcher: _idleWatcher(),
      notes: ConversationNotes(),
      saveTitle: (id, title) {},
      pickFiles: (kinds, existing) async => selectAttachments(const [], existing),
      loadStatus: (_) async => _status('125000'),
      stopInstance: (id) async => const StopView(refundMu: '900', clientBalanceMu: '5000'),
    );

Widget _compute(ComputeOverviewView overview) => ComputeHomeScreen(
      money: const WalletMoney(full: WalletSum(count: 2, unknown: 0, knownNano: 2500000000), gate: FullWalletGate.open),
      usdPerErg: 1.84,
      onWallets: () {},
      onNodes: () {},
      spending: FakeSpendingApi(),
      load: () async => overview,
      sections: [
        ListTile(
          leading: const Icon(Icons.hub_outlined),
          title: Text(appL10n.celautNodesTitle),
          subtitle: Text(appL10n.chatsNodesRowSubtitle),
          trailing: const Icon(Icons.chevron_right),
        ),
        ListTile(
          leading: const Icon(Icons.widgets_outlined),
          title: Text(appL10n.chatsServicesTitle),
          subtitle: Text(appL10n.chatsServicesRowSubtitle),
          trailing: const Icon(Icons.chevron_right),
        ),
      ],
    );

/// The node list in memory.
class _Nodes implements KnownNodes {
  _Nodes(this.nodes);

  final List<KnownNodeView> nodes;

  @override
  List<KnownNodeView> list() => nodes;

  @override
  Future<KnownNodeView> add(NodeAddress node) async => throw UnimplementedError();

  @override
  void remove(String peerId) {}

  @override
  void setTrusted(String peerId, bool value) {}

  @override
  void setPriority(String peerId, int priority) {}

  @override
  Future<InviteConnectView> connectInvite(Uint8List invite) async => throw UnimplementedError();

  @override
  InviteReadView readInvite(Uint8List invite) => throw UnimplementedError();
}

Widget _knownNodesScreen(List<KnownNodeView> nodes) => KnownNodesScreen(
      nodes: _Nodes(nodes),
      scan: (_) async => null,
      healthMonitor: NodeHealthMonitor(
        check: (force) async => _healths,
        read: () => _healths,
        timer: (interval, tick) => _NoTimer(),
      ),
    );

Widget _run({List<ObjectiveView>? objectives}) => RunServiceScreen(
      section: RunServiceSection(
        showTitle: false,
        wallets: _Wallets(),
        presets: ServicePresets(),
        loadObjectives: () async => objectives ?? _catalog,
        loadServices: (_) async => _ranked(),
        previewQuote: (_) async => _quotes.quotes.first,
        library: _library(empty: objectives != null),
        incoming: IncomingPackages(),
        trustedNodes: () => const {},
      ),
    );

Widget _instanceInfo() => InstanceInfoScreen(
      instance: _conversations.first,
      state: InstanceState.running,
      costMu: '125000',
      wallets: _Wallets(),
      presets: ServicePresets(),
      loadInfo: (id, node) async => _serviceInfo(),
      loadReceipts: (_) => _receipts(),
      exportReceipts: (_) async => true,
    );

final _openKey = UniqueKey();

/// A plain page with one button that opens a sheet: [open] shows the sheet.
Widget _sheetHost(String title, Future<void> Function(BuildContext context) open) => Scaffold(
      appBar: AppBar(title: Text(title)),
      body: Builder(
        builder: (context) => Center(
          child: TextButton(key: _openKey, onPressed: () => open(context), child: const Text('Open')),
        ),
      ),
    );

Future<void> _tapOpen(WidgetTester tester) => tester.tap(find.byKey(_openKey));

LaunchFailure _failure() => LaunchFailure(
      LaunchFailureKind.allFailed,
      quoteFailures: [
        QuoteFailureView(
          opensAt: 0,
          address: const NodeAddress(host: 'q.example', port: 9),
          kind: CelautErrorKind.serviceMissing,
          message: 'This node does not have the service',
        ),
      ],
      skipped: [
        LaunchSkip(
          _quote(_peerA, 'a.example', 8090, '1000000', credit: '2500'),
          const CelautError(kind: CelautErrorKind.insufficientCredit, message: 'credit 2500 MU, price 1000000 MU'),
        ),
        LaunchSkip(
          _quote(_peerB, 'b.example', 9000, '9000000'),
          const CelautError(kind: CelautErrorKind.nodeClosed, message: 'This node is not accepting new work.'),
        ),
      ],
      leftOut: const [LeftOutNode(address: 'd.example:4', peerId: 'd', kind: CelautErrorKind.timeout)],
    );

Future<void> _moveMu(BuildContext context, {required bool takeBack}) => showMoveMuSheet(
      context,
      instanceId: 'i-host',
      takeBack: takeBack,
      node: 'a.example:8090',
      balance: BigInt.from(875000),
      credit: BigInt.from(4500000),
      autoTopUp: true,
      price: MaintenancePrice.of(perPeriodMu: '11990', periodSeconds: 600),
      move: (id, mu, back) async => const TopUpView(instanceBalanceMu: '0', clientBalanceMu: '0'),
      fee: (_) async => '500',
      openDeposit: () {},
    );

void main() {
  setUpAll(() async {
    RustLib.initMock(api: _Api());
    await loadAppFonts();
  });

  // Most screens keep a choice or two in the preferences, and the secure storage holds the window flag of a
  // sensitive value.
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
      const MethodChannel('com.argus.wallet/secure_storage'),
      (call) async => switch (call.method) {
        'listWalletIds' => const <String>[],
        'setSecureFlag' => true,
        _ => null,
      },
    );
  });

  renderScreen('celaut/balancer', () => BalancerScreen(weights: _Weights()), fullPage: true);
  renderScreen(
    'celaut/balancer-advanced',
    () => BalancerScreen(weights: _Weights()),
    fullPage: true,
    act: (tester) async {
      await tester.scrollUntilVisible(find.byKey(const Key('balancer-advanced')), 300,
          scrollable: find.byType(Scrollable).first);
      await tester.tap(find.byKey(const Key('balancer-advanced')));
    },
  );

  // The Chats tab.
  late ConversationNotes notes;
  late StoppedFilter filter;
  Future<void> chatsSetUp(WidgetTester tester) async {
    notes = ConversationNotes();
    _previews.forEach((id, m) => notes.saw(id, [m]));
    filter = StoppedFilter();
    await filter.set(false);
  }

  renderScreen('celaut/chats', () => _chats(_conversations, notes, filter), setUp: chatsSetUp, fullPage: true);
  renderScreen('celaut/chats-empty', () => _chats(const [], notes, filter), setUp: chatsSetUp);

  // A conversation. The keyboard of the app shows under the input by default.
  renderScreen('celaut/chat', () => _chat(_history), setUp: (_) async {
    final system = chatPrefs.systemKeyboard;
    chatPrefs.systemKeyboard = true;
    addTearDown(() => chatPrefs.systemKeyboard = system);
  });
  renderScreen('celaut/chat-keyboard', () => _chat(_history));
  renderScreen('celaut/chat-empty', () => _chat(const []), setUp: (_) async {
    final system = chatPrefs.systemKeyboard;
    chatPrefs.systemKeyboard = true;
    addTearDown(() => chatPrefs.systemKeyboard = system);
  });

  // The deck of cards of a service.
  renderScreen(
    'celaut/cards',
    () => CardsScreen(
      title: 'Shopping list',
      client: _cards(),
      settings: CardsSettings(device: const CardsDevice(hasGyroscope: false, hasVibrator: false)),
      haptics: (_) {},
      sounds: (sound, volume) {},
    ),
  );

  // The Compute tab.
  Future<void> noCache(WidgetTester tester) async {
    overviewCache.value = null;
    addTearDown(() => overviewCache.value = null);
  }

  renderScreen('celaut/compute', () => _compute(_overview()), setUp: noCache, fullPage: true);
  renderScreen('celaut/compute-empty', () => _compute(_noNodes()), setUp: noCache, fullPage: true);

  // Deposit: the empty form, then the node checked.
  renderScreen(
    'celaut/deposit',
    () => DepositScreen(wallets: _DepositWallets(), bitcoin: FakeBitcoin()),
    fullPage: true,
  );
  renderScreen(
    'celaut/deposit-checked',
    () => DepositScreen(wallets: _DepositWallets(), bitcoin: FakeBitcoin()),
    fullPage: true,
    act: (tester) async {
      await tester.enterText(find.byKey(const Key('deposit-node')), 'a.example:8090');
      await tester.tap(find.byKey(const Key('deposit-check')));
      await tester.pumpAndSettle();
    },
  );

  // The route of the connections: the Tor client of the app, ready.
  renderScreen(
    'celaut/network',
    () => NetworkScreen(
      route: NetworkRoute(
        push: (choice, socks, dir) async {},
        readStatus: () =>
            const NetworkStatusView(choice: NetworkChoice.embedded, state: NetworkState.ready, percent: 100, error: ''),
        privateDir: () async => '/private',
      ),
    ),
    setUp: (_) async => SharedPreferences.setMockInitialValues({NetworkRoute.modeKey: NetworkMode.embedded.name}),
  );

  // The node list, and one node.
  Future<void> withOverview(WidgetTester tester) async {
    overviewCache.value = _overview();
    addTearDown(() => overviewCache.value = null);
  }

  renderScreen('celaut/nodes', () => _knownNodesScreen(_knownNodes), setUp: withOverview, fullPage: true);
  renderScreen('celaut/nodes-empty', () => _knownNodesScreen(const []), setUp: noCache);
  renderScreen(
    'celaut/node',
    () => NodeConnectScreen(
      address: 'a.example:8090',
      expectedPeerId: _peerA,
      overview: _overview(),
      clientIdOf: (_) => '0123456789abcdef0123456789abcdef',
      spending: FakeSpendingApi(
        views: {
          _peerA: nodeSpending(
            peerId: _peerA,
            address: 'a.example:8090',
            account: readAccount(balance: '4500000', spent: '10500000', received: '15000000'),
          ),
        },
      ),
      nodeInvite: (_) => Uint8List(0),
    ),
    fullPage: true,
  );
  renderScreen('celaut/node-form', () => const NodeConnectScreen());

  // Run a service by its id on a list of nodes, with the quotes.
  renderScreen(
    'celaut/service',
    () => ServiceScreen(wallets: _Wallets(), loadObjectives: () async => _catalog),
    fullPage: true,
    act: (tester) async {
      await tester.enterText(find.byKey(const Key('service-nodes')), 'a.example:8090\nb.example:9000\nc.example:3');
      await tester.enterText(find.byKey(const Key('service-id')), _summarizer);
      await tester.scrollUntilVisible(find.byKey(const Key('service-quote')), 300,
          scrollable: find.byType(Scrollable).first);
      await tester.tap(find.byKey(const Key('service-quote')));
      await tester.pumpAndSettle();
    },
  );

  renderScreen(
    'celaut/service-info',
    () => ServiceInfoScreen(serviceIdHex: _summarizer, name: 'Markdown summarizer', info: _serviceInfo()),
    fullPage: true,
  );

  // The picker of a service: the catalog of objectives and the files of the library.
  renderScreen('celaut/run', _run, fullPage: true);
  renderScreen('celaut/run-empty', () => _run(objectives: const []));

  renderScreen('celaut/instance-info', _instanceInfo, fullPage: true);

  renderScreen(
    'celaut/objective',
    () => ObjectiveDetailScreen(
      objective: _catalog.first,
      loadServices: (_) async => _ranked(),
      previewQuote: (_) async => _quotes.quotes.first,
      wallets: _Wallets(),
      rank: 1,
    ),
    fullPage: true,
  );

  // The support chat of a node.
  renderScreen(
    'celaut/support',
    () => SupportChatScreen(
      node: const NodeAddress(host: 'a.example', port: 8090),
      peerId: _peerA,
      api: _Support([
        _support(1, 'My instance stopped at 9:00, but it had credit for two more hours.', 2),
        _support(2, 'We look at it. Can you send the id of the instance?', 5, operator: true),
        _support(3, 'Yes: i-host, on the summarizer service.', 6),
        _support(4, 'Thank you. The node restarted for an update. We gave the MU back to your credit.', 12,
            operator: true),
      ]),
    ),
  );
  renderScreen(
    'celaut/support-empty',
    () => SupportChatScreen(node: const NodeAddress(host: 'a.example', port: 8090), peerId: _peerA, api: _Support([])),
  );

  renderScreen('celaut/auto-top-up', () => AutoTopUpScreen(topUp: _topUp()));

  // The variables of a service before its launch, and the container of variables.
  renderScreen(
    'celaut/env-questions',
    () => EnvQuestionsScreen(
      declared: _declared,
      networks: _networks,
      nodes: [
        EnvTargetNode(peerId: _peerA, address: 'a.example:8090', trusted: true),
        EnvTargetNode(peerId: _peerB, address: 'b.example:9000', trusted: false),
      ],
      store: _envStore({'OPENAI_API_KEY': 'sk-test-1234'}),
      scanner: (_) async => null,
    ),
    fullPage: true,
  );
  renderScreen(
    'celaut/env-variables',
    () => EnvVariablesScreen(
      store: _envStore(
        {'OPENAI_API_KEY': 'sk-test-1234', 'MODEL': 'small', 'LANGUAGE': 'en', 'GITHUB_TOKEN': 'ghp_test'},
        plain: {'MODEL', 'LANGUAGE'},
      ),
      scanner: (_) async => null,
    ),
    fullPage: true,
  );
  renderScreen('celaut/env-variables-empty', () => EnvVariablesScreen(store: _envStore({}), scanner: (_) async => null));

  // The sheets.
  renderScreen(
    'celaut/import-sheet',
    () => _sheetHost(
      appL10n.celautRunTitle,
      (context) => showModalBottomSheet<ImportRequest>(
        context: context,
        isScrollControlled: true,
        showDragHandle: true,
        builder: (_) => ImportSheet(
          pending: () async => PendingLinkView(
            url: 'https://files.example.org/markdown-summarizer.celaut.bee',
            bytes: BigInt.from(201326592),
          ),
          discard: () async {},
          scan: (_) async => null,
        ),
      ),
    ),
    act: _tapOpen,
  );
  renderScreen(
    'celaut/launch-failure',
    () => _sheetHost(
      appL10n.celautRunTitle,
      (context) => showLaunchFailureSheet(context, _failure(), onDeposit: () {}, onSendService: (_) {}),
    ),
    act: _tapOpen,
  );
  renderScreen(
    'celaut/move-mu',
    () => _sheetHost('Markdown summarizer', (context) => _moveMu(context, takeBack: false)),
    act: (tester) async {
      await _tapOpen(tester);
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('move-mu-amount')), '500000');
    },
  );
  renderScreen(
    'celaut/move-mu-take-back',
    () => _sheetHost('Markdown summarizer', (context) => _moveMu(context, takeBack: true)),
    act: _tapOpen,
  );
}

LayerView _layer(List<ProtocolView> path) => LayerView(protocol: path.first,
    above: path.length == 1 ? [] : [_layer(path.sublist(1))]);
