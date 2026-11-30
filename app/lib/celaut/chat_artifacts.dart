import 'dart:convert';

import 'package:flutter/foundation.dart';

import 'chat/gen/chat.pb.dart' as pb;
import 'env_store.dart';
import 'service_presets.dart';

/// The look of an artifact: a role, not a colour (`docs/celaut/chat.md`, section 5.9). It is the
/// `Tone` of the cards (`docs/celaut/cards.md`, section 5.4).
enum ArtifactTone { neutral, positive, negative, warning, accent }

ArtifactTone _toneOf(pb.ArtifactTone tone) => switch (tone) {
      pb.ArtifactTone.ARTIFACT_TONE_POSITIVE => ArtifactTone.positive,
      pb.ArtifactTone.ARTIFACT_TONE_NEGATIVE => ArtifactTone.negative,
      pb.ArtifactTone.ARTIFACT_TONE_WARNING => ArtifactTone.warning,
      pb.ArtifactTone.ARTIFACT_TONE_ACCENT => ArtifactTone.accent,
      _ => ArtifactTone.neutral,
    };

/// An artifact of an assistant message: a contract or a service that the user decides on
/// (`docs/celaut/chat.md`, section 5.9). The text of an artifact is plain text from the
/// service. It is not checked, and the app says so on the card.
@immutable
sealed class ChatArtifact {
  const ChatArtifact({required this.artifactId, required this.title, required this.text, required this.tone});

  /// Unique in the message.
  final String artifactId;

  /// One line, 1 to 128 characters.
  final String title;

  /// Plain text, 1024 bytes or less. Empty if the service gave none.
  final String text;
  final ArtifactTone tone;

  /// The most artifacts that one message shows. The ones after them are ignored.
  static const maxPerMessage = 4;

  static const maxTitleChars = 128;
  static const maxTextBytes = 1024;

  static final _id = RegExp(r'^[A-Za-z0-9_-]{1,64}$');
  static final _control = RegExp(r'[\x00-\x1f\x7f\u202a-\u202e\u2066-\u2069]');

  /// The title as one line, or null if it is blank or too long (the part is then dropped:
  /// a cut title could say something else).
  static String? _cleanTitle(String title) {
    final one = title.replaceAll(_control, ' ').replaceAll(RegExp(r' +'), ' ').trim();
    return one.isEmpty || one.length > maxTitleChars ? null : one;
  }

  /// The text with no control characters (a line break stays), or null if it is too long.
  static String? _cleanText(String text) {
    if (utf8.encode(text).length > maxTextBytes) return null;
    return text.replaceAll(RegExp(r'[\x00-\x08\x0b-\x1f\x7f\u202a-\u202e\u2066-\u2069]'), ' ').trim();
  }

  /// The artifacts of [parts] that the app can show, in order, with no repeated id. A part
  /// that breaks a rule is dropped. The caller decides if the message can have artifacts
  /// (only an assistant message that is `COMPLETED` does).
  static List<ChatArtifact> fromParts(Iterable<pb.ContentPart> parts) {
    final out = <ChatArtifact>[];
    for (final part in parts) {
      if (out.length >= maxPerMessage) break;
      final ChatArtifact? artifact = switch (part.whichKind()) {
        pb.ContentPart_Kind.contract => ChatContract.of(part.contract),
        pb.ContentPart_Kind.service => ChatServiceCard.of(part.service),
        _ => null,
      };
      if (artifact != null && !out.any((a) => a.artifactId == artifact.artifactId)) out.add(artifact);
    }
    return out;
  }
}

/// A transaction of Ergo that the service asks the user to sign: a reduced transaction, as
/// ErgoPay reads it. The app never shows what the transaction does from the text of the
/// service: the screen of ErgoPay reads it from the transaction (section 5.9).
@immutable
class ChatContract extends ChatArtifact {
  const ChatContract({
    required super.artifactId,
    required super.title,
    required super.text,
    required super.tone,
    required this.reducedTx,
  });

  /// The most bytes of the transaction.
  static const maxTxBytes = 65536;

  final Uint8List reducedTx;

  /// The contract of [part], or null if a field breaks the rules of section 5.9.
  static ChatContract? of(pb.ContractCard part) {
    final title = ChatArtifact._cleanTitle(part.title);
    final text = ChatArtifact._cleanText(part.text);
    if (!ChatArtifact._id.hasMatch(part.artifactId) || title == null || text == null) return null;
    if (part.reducedTx.isEmpty || part.reducedTx.length > maxTxBytes) return null;
    return ChatContract(
      artifactId: part.artifactId,
      title: title,
      text: text,
      tone: _toneOf(part.tone),
      reducedTx: Uint8List.fromList(part.reducedTx),
    );
  }

  /// The link that the screen of ErgoPay reads for this transaction: `ergopay:` and the
  /// base64 of the bytes, which is the static form of the EIP-20 link.
  String get ergoPayLink => 'ergopay:${base64Url.encode(reducedTx).replaceAll('=', '')}';

  @override
  bool operator ==(Object other) =>
      other is ChatContract &&
      other.artifactId == artifactId &&
      other.title == title &&
      other.text == text &&
      other.tone == tone &&
      listEquals(other.reducedTx, reducedTx);

  @override
  int get hashCode => Object.hash(artifactId, title, text, tone, Object.hashAll(reducedTx));
}

/// A service of Celaut, by its hash, that the service offers to the user. The user saves
/// it as a preset or runs it, with the cost and the confirmation of any run.
@immutable
class ChatServiceCard extends ChatArtifact {
  const ChatServiceCard({
    required super.artifactId,
    required super.title,
    required super.text,
    required super.tone,
    required this.serviceId,
    required this.variables,
  });

  /// The most variables of one service card.
  static const maxVariables = 32;

  /// The hash of the service: 64 hexadecimal characters, in lower case.
  final String serviceId;

  /// The variables of the instance, as text values. No secret is in them.
  final List<PresetVariable> variables;

  /// The type of a SHA3-256 `Hash`: the digest of an empty input (`ChatClient.sha3Type`).
  static final _hash = Uint8List.fromList([
    for (var i = 0; i < 64; i += 2)
      int.parse(
        'a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a'.substring(i, i + 2),
        radix: 16,
      ),
  ]);

  /// The card of [part], or null if a field breaks the rules of section 5.9: a hash that is
  /// not SHA3-256 of 32 bytes, or a variable that the node would refuse.
  static ChatServiceCard? of(pb.ServiceCard part) {
    final title = ChatArtifact._cleanTitle(part.title);
    final text = ChatArtifact._cleanText(part.text);
    if (!ChatArtifact._id.hasMatch(part.artifactId) || title == null || text == null) return null;
    if (!listEquals(part.service.type, _hash) || part.service.value.length != 32) return null;
    if (part.variables.length > maxVariables) return null;
    final names = <String>{};
    final variables = <PresetVariable>[];
    for (final v in part.variables) {
      if (envNameProblem(v.name) != null || envValueProblem(v.value) != null || !names.add(v.name)) return null;
      variables.add(PresetVariable.text(v.name, v.value));
    }
    return ChatServiceCard(
      artifactId: part.artifactId,
      title: title,
      text: text,
      tone: _toneOf(part.tone),
      serviceId: [for (final b in part.service.value) b.toRadixString(16).padLeft(2, '0')].join(),
      variables: List.unmodifiable(variables),
    );
  }

  @override
  bool operator ==(Object other) =>
      other is ChatServiceCard &&
      other.artifactId == artifactId &&
      other.title == title &&
      other.text == text &&
      other.tone == tone &&
      other.serviceId == serviceId &&
      listEquals(
        [for (final v in other.variables) v.toJson().toString()],
        [for (final v in variables) v.toJson().toString()],
      );

  @override
  int get hashCode => Object.hash(artifactId, title, text, tone, serviceId, variables.length);
}
