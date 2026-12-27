import '../bridge/api/celaut_service.dart' show QuoteView;
import '../bridge/api/celaut_service_info.dart';
import 'launcher.dart' show wouldAskToStart;

/// Where a service can send what it is given, by the networks that it declares
/// (`Service.network`, `docs/celaut/env-variables.md`, section 3.1). The first version is
/// from PR #50 (`egressOf`); the rule of each kind of network follows the node (nodo
/// `network_policy.direct_egress_reason`).
class EgressReport {
  const EgressReport({
    this.anyAddress = false,
    this.hosts = const [],
    this.local = const [],
    this.steered = const {},
  });

  /// A network of the kind `all-addresses`: the instance can connect to every address.
  final bool anyAddress;

  /// The host names (`api.example.com`), `proof-of-work` and the kinds that the app does
  /// not know: what the service can connect to, outside the node. Without repeats, in order.
  final List<String> hosts;

  /// The networks of celaut instances (`celaut-instances`), by their name: the instances
  /// of this node and of the peers that it knows. Without repeats, in order.
  final List<String> local;

  /// The variables that a network parameter takes by `${NAME}` (the node uses their value
  /// to resolve the domain), by name: the destination that the value chooses.
  final Map<String, List<String>> steered;

  /// True if what the service is given can leave the node.
  bool get egress => anyAddress || hosts.isNotEmpty;

  /// True if the service declares any network.
  bool get exposed => egress || local.isNotEmpty;
}

final _variableRef = RegExp(r'\$\{([A-Za-z_][A-Za-z0-9_]*)\}');

/// The value of the line `key=` of the parameters of a network, empty if there is none.
String _valueOf(String value, String key) {
  for (final line in value.split('\n')) {
    if (line.startsWith('$key=')) return line.substring(key.length + 1).trim();
  }
  return '';
}

/// Read the exits of a service from its networks, by the kind of each one. A kind that the
/// app does not know counts as an exit. A node operator can give a network of celaut
/// instances addresses of its own (seeds); the app cannot see that.
EgressReport egressOf(List<NetworkView> networks) {
  var anyAddress = false;
  final hosts = <String>[];
  final local = <String>[];
  final steered = <String, List<String>>{};
  void add(List<String> list, String name) {
    if (!list.contains(name)) list.add(name);
  }

  for (final n in networks) {
    var label = n.kind.isEmpty ? 'unknown' : n.kind;
    switch (n.kind) {
      case 'all-addresses':
        anyAddress = true;
      case 'host-name':
        final host = _valueOf(n.value, 'host');
        if (host.isNotEmpty) label = host;
        add(hosts, label);
      case 'celaut-instances':
        final name = _valueOf(n.value, 'name');
        if (name.isNotEmpty) label = name;
        add(local, label);
      default:
        add(hosts, label);
    }
    // The domain that a variable steers.
    for (final m in _variableRef.allMatches(n.value)) {
      add(steered.putIfAbsent(m.group(1)!, () => []), label);
    }
  }
  return EgressReport(anyAddress: anyAddress, hosts: hosts, local: local, steered: steered);
}

/// A node that can get the start request, and so the values (`launchService`).
class EnvTargetNode {
  const EnvTargetNode({required this.peerId, required this.address, required this.trusted});

  final String peerId;

  /// `host:port`.
  final String address;

  /// True if the user marked the node as fully trusted.
  final bool trusted;
}

/// The nodes of [quotes] that `launchService` can ask to start the service, best first:
/// the ones where the credit of the app is not less than the price. Each of them reads the
/// values if it gets the request, also if it refuses the start.
List<EnvTargetNode> envTargetNodes(List<QuoteView> quotes, Set<String> trustedPeers) => [
      for (final q in quotes)
        if (wouldAskToStart(q))
          EnvTargetNode(
            peerId: q.peerId,
            address: '${q.address.host}:${q.address.port}',
            trusted: trustedPeers.contains(q.peerId.toLowerCase()),
          ),
    ];

/// The warnings before sensitive values go to a service (`docs/celaut/env-variables.md`,
/// section 3.2). A value that is not sensitive is not a credential and warns of nothing, so
/// with no sensitive value there is no warning.
class EnvWarnings {
  const EnvWarnings({
    this.egress = false,
    this.anyAddress = false,
    this.hosts = const [],
    this.local = const [],
    this.untrusted = const [],
  });

  /// From the networks of the service and the nodes that can start it, for the values
  /// that the user gives; [sensitive] is true if any of them is sensitive.
  factory EnvWarnings.of({
    required bool sensitive,
    required EgressReport report,
    required List<EnvTargetNode> nodes,
  }) {
    if (!sensitive) return const EnvWarnings();
    return EnvWarnings(
      egress: report.egress,
      anyAddress: report.anyAddress,
      hosts: report.hosts,
      local: report.local,
      untrusted: [for (final n in nodes) if (!n.trusted) n],
    );
  }

  /// The service can send the values out of the node: the red warning, and Deny is the
  /// default.
  final bool egress;
  final bool anyAddress;
  final List<String> hosts;

  /// Networks that stay on the node: a normal warning.
  final List<String> local;

  /// The nodes that can start the service and that the user did not mark as trusted.
  final List<EnvTargetNode> untrusted;

  bool get any => egress || local.isNotEmpty || untrusted.isNotEmpty;
}
