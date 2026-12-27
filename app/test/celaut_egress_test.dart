import 'package:argus_wallet/bridge/api/celaut_service.dart';
import 'package:argus_wallet/bridge/api/celaut_service_info.dart';
import 'package:argus_wallet/celaut/egress.dart';
import 'package:flutter_test/flutter_test.dart';

NetworkView _net(String kind, [String value = '']) => NetworkView(kind: kind, value: value, protocol: const []);

NetworkView _all() => _net('all-addresses');
NetworkView _host(String host) => _net('host-name', 'host=$host');
NetworkView _group(String name) => _net('celaut-instances', 'name=$name');

QuoteView _quote(String peer, {String credit = '', String cost = '10'}) => QuoteView(
  closesAt: 0,
  onClose: OnCloseView.refuse,
  address: NodeAddress(host: '$peer.example', port: 1),
  peerId: peer,
  costMu: cost,
  initMaintenanceMu: '1',
  maxMaintenanceMu: '1',
  maintenanceSecondsLoop: 10,
  priceBounded: false,
  priceVolatility: 0,
  volatilityPeriodSeconds: 0,
  comparedNanoErg: '1',
  clientBalanceMu: credit,
);

void main() {
  group('egressOf', () {
    test('no network: nothing leaves', () {
      expect(egressOf(const []).egress, isFalse);
    });

    test('the exits and the groups, each once, in order', () {
      final r = egressOf([
        _all(),
        _host('api.example.com'),
        _net('proof-of-work', 'pow.first_block=aa'),
        _host('api.example.com'),
        _group('postgres'),
        _group('postgres'),
      ]);
      expect(r.anyAddress, isTrue);
      expect(r.hosts, ['api.example.com', 'proof-of-work']);
      expect(r.instances, ['postgres']);
      expect(r.egress, isTrue);
    });

    test('a network of celaut instances is an exit: its members can be outside the node', () {
      final r = egressOf([_group('db.example.org')]);
      expect(r.egress, isTrue);
      expect(r.anyAddress, isFalse);
      expect(r.hosts, isEmpty);
      expect(r.instances, ['db.example.org']);
    });

    test('a kind that the app does not know counts as an exit', () {
      final r = egressOf([_net('unknown 0123456789ab', 'name=postgres'), _net('')]);
      expect(r.hosts, ['unknown 0123456789ab', 'unknown']);
      expect(r.instances, isEmpty);
    });

    test('a variable that a network takes by name steers that network', () {
      final r = egressOf([_net('host-name', 'host=\${API_HOST}\nport=443')]);
      expect(r.steered, {
        'API_HOST': [r'${API_HOST}'],
      });
    });
  });

  group('the nodes that can read the values', () {
    test('a node where the credit is less than the price is never asked', () {
      final nodes = envTargetNodes([
        _quote('aa', credit: '5', cost: '10'),
        // nodo#636: the least start is the cost plus one maintenance period (1 MU).
        _quote('bb', credit: '11', cost: '10'),
        _quote('dd', credit: '10', cost: '10'),
        _quote('cc'),
      ], {'cc'});
      expect(nodes.map((n) => (n.address, n.trusted)), [('bb.example:1', false), ('cc.example:1', true)]);
    });
  });

  group('EnvWarnings', () {
    final report = egressOf([_all(), _group('postgres')]);
    const untrusted = EnvTargetNode(peerId: 'aa', address: 'a:1', trusted: false);
    const trusted = EnvTargetNode(peerId: 'bb', address: 'b:1', trusted: true);

    test('with no sensitive value there is no warning at all', () {
      final w = EnvWarnings.of(sensitive: false, report: report, nodes: [untrusted]);
      expect(w.any, isFalse);
      expect(w.egress, isFalse);
      expect(w.untrusted, isEmpty);
    });

    test('a sensitive value: the exits, the groups and the untrusted nodes', () {
      final w = EnvWarnings.of(sensitive: true, report: report, nodes: [trusted, untrusted]);
      expect(w.egress, isTrue);
      expect(w.anyAddress, isTrue);
      expect(w.instances, ['postgres']);
      expect(w.untrusted.map((n) => n.address), ['a:1']);
    });

    test('a trusted node and no network: nothing to warn of', () {
      final w = EnvWarnings.of(sensitive: true, report: egressOf(const []), nodes: [trusted]);
      expect(w.any, isFalse);
    });
  });
}
