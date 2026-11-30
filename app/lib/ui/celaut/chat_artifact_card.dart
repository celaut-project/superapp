import 'package:flutter/material.dart';

import '../../celaut/cards_effects.dart' show cardsSettings;
import '../../celaut/chat_artifacts.dart';
import '../../celaut/chat/gen/cards.pbenum.dart' as cpb;
import '../../l10n/l10n.dart';
import '../../theme/argus_theme.dart' show LookOrnaments;
import 'cards_look.dart';
import 'cards_screen.dart' show toneColor;

/// What the user decided on an artifact, to show on its card in place of the buttons.
class ArtifactDecision {
  const ArtifactDecision(this.label, {this.icon = Icons.check_circle_outline, this.detail});

  /// A short word: "Spent", "Rejected", "Saved".
  final String label;
  final IconData icon;

  /// A line under it, for example the id of the transaction. Plain text.
  final String? detail;
}

/// A contract or a service that an assistant message presents to the user, in the look of
/// the cards of the deck (`docs/celaut/cards.md`, section 13): the same frame, the same
/// tones, taken from the theme. The service chooses only the tone. Nothing on the card runs
/// by itself: each button is a decision of the user (`docs/celaut/chat.md`, section 5.9).
class ChatArtifactCard extends StatelessWidget {
  const ChatArtifactCard({
    super.key,
    required this.artifact,
    this.decision,
    this.busy = false,
    this.onSpend,
    this.onReject,
    this.onSave,
    this.onRun,
  });

  final ChatArtifact artifact;

  /// What the user already decided, or null while the card waits for a decision.
  final ArtifactDecision? decision;

  /// A decision is on its way: the buttons are off.
  final bool busy;

  /// The buttons of a contract.
  final VoidCallback? onSpend;
  final VoidCallback? onReject;

  /// The buttons of a service. A null [onSave] hides Save (the service is saved already).
  final VoidCallback? onSave;
  final VoidCallback? onRun;

  static cpb.Tone _tone(ArtifactTone tone) => switch (tone) {
        ArtifactTone.positive => cpb.Tone.TONE_POSITIVE,
        ArtifactTone.negative => cpb.Tone.TONE_NEGATIVE,
        ArtifactTone.warning => cpb.Tone.TONE_WARNING,
        ArtifactTone.accent => cpb.Tone.TONE_ACCENT,
        ArtifactTone.neutral => cpb.Tone.TONE_NEUTRAL,
      };

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final l10n = context.l10n;
    final a = artifact;
    final tone = _tone(a.tone);
    final toneColored = tone == cpb.Tone.TONE_NEUTRAL ? null : toneColor(context, tone);
    final frame = cardFrameOf(theme, toneColored, cardsSettings.frames);
    final isContract = a is ChatContract;
    final kind = isContract ? l10n.artifactContract : l10n.artifactService;
    final id = a.artifactId;
    return Semantics(
      container: true,
      label: '$kind: ${a.title}',
      child: DecoratedBox(
        key: Key('chat-artifact-$id'),
        decoration: frame.decoration(scheme.surfaceContainerHigh),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(frame.radius),
          child: Material(
            type: MaterialType.transparency,
            child: Stack(
              children: [
                Padding(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Row(
                        children: [
                          Icon(
                            isContract ? Icons.description_outlined : Icons.memory_outlined,
                            size: 16,
                            color: scheme.primary,
                          ),
                          const SizedBox(width: 6),
                          Text(
                            kind.toUpperCase(),
                            key: Key('chat-artifact-kind-$id'),
                            style: theme.textTheme.labelSmall?.copyWith(color: scheme.primary, letterSpacing: 1.2),
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      Text(
                        a.title,
                        key: Key('chat-artifact-title-$id'),
                        style: theme.textTheme.titleLarge?.copyWith(color: scheme.onSurface),
                      ),
                      if (a.text.isNotEmpty) ...[
                        const SizedBox(height: 6),
                        Text(a.text, style: theme.textTheme.bodyMedium?.copyWith(color: scheme.onSurfaceVariant)),
                      ],
                      const SizedBox(height: 8),
                      if (a case ChatServiceCard(:final serviceId, :final variables)) ...[
                        Text(
                          l10n.artifactServiceId('${serviceId.substring(0, 8)}…${serviceId.substring(56)}'),
                          key: Key('chat-artifact-hash-$id'),
                          style: theme.textTheme.bodySmall?.copyWith(
                            color: scheme.onSurfaceVariant,
                            fontFamily: 'monospace',
                          ),
                        ),
                        if (variables.isNotEmpty)
                          Text(
                            l10n.artifactVariables(variables.length),
                            style: theme.textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
                          ),
                      ],
                      // What the service wrote is not checked, and the card says so. For a
                      // contract, the numbers come from the transaction (ErgoPay), not from here.
                      Text(
                        isContract
                            ? '${l10n.artifactFromService} ${l10n.artifactContractNote}'
                            : l10n.artifactFromService,
                        key: Key('chat-artifact-note-$id'),
                        style: theme.textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
                      ),
                      const SizedBox(height: 12),
                      if (decision != null)
                        _Decided(id: id, decision: decision!)
                      else
                        Wrap(
                          spacing: 8,
                          runSpacing: 8,
                          children: [
                            if (isContract) ...[
                              OutlinedButton(
                                key: Key('chat-artifact-reject-$id'),
                                style: OutlinedButton.styleFrom(minimumSize: const Size(88, 44)),
                                onPressed: busy ? null : onReject,
                                child: Text(l10n.artifactReject),
                              ),
                              FilledButton(
                                key: Key('chat-artifact-spend-$id'),
                                style: FilledButton.styleFrom(minimumSize: const Size(88, 44)),
                                onPressed: busy ? null : onSpend,
                                child: Text(l10n.artifactSpend),
                              ),
                            ] else ...[
                              if (onSave != null)
                                OutlinedButton(
                                  key: Key('chat-artifact-save-$id'),
                                  style: OutlinedButton.styleFrom(minimumSize: const Size(88, 44)),
                                  onPressed: busy ? null : onSave,
                                  child: Text(l10n.artifactSave),
                                ),
                              FilledButton(
                                key: Key('chat-artifact-run-$id'),
                                style: FilledButton.styleFrom(minimumSize: const Size(88, 44)),
                                onPressed: busy ? null : onRun,
                                child: Text(l10n.artifactRun),
                              ),
                            ],
                          ],
                        ),
                    ],
                  ),
                ),
                if (frame.look != null && frame.ornament != null)
                  Positioned.fill(child: LookOrnaments(look: frame.look!, color: frame.ornament!)),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Decided extends StatelessWidget {
  const _Decided({required this.id, required this.decision});

  final String id;
  final ArtifactDecision decision;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    return Row(
      key: Key('chat-artifact-decision-$id'),
      children: [
        Icon(decision.icon, size: 18, color: scheme.primary),
        const SizedBox(width: 8),
        Flexible(
          child: Text.rich(
            TextSpan(
              children: [
                TextSpan(text: decision.label, style: theme.textTheme.titleSmall),
                if (decision.detail != null)
                  TextSpan(
                    text: '  ${decision.detail}',
                    style: theme.textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant, fontFamily: 'monospace'),
                  ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}
