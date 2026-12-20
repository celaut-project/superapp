import 'dart:async';
import 'dart:io';
import 'dart:math';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart' show RenderProxyBox;
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';

import '../../bridge/api/celaut.dart';
import '../../bridge/api/celaut_service.dart';
import '../../celaut/celaut_strings.dart';
import '../../celaut/chat/gen/reels.pb.dart' as rpb;
import '../../celaut/reels_client.dart';
import '../../celaut/reels_session.dart';
import '../../l10n/l10n.dart';
import '../../theme/argus_theme.dart' show rustFor;
import '../../theme/argus_tones.dart' show mossFor;
import 'reel_video_player.dart';

/// The sessions of the app, one for each instance (`docs/celaut/reels.md`, section 7). They live
/// in memory while the app runs.
final ReelsSessions reelsSessions = ReelsSessions();

/// Draws the video [file] of a page. The screen tells it what to do: [playing] is true only when
/// the page is the current page, the feed is on the screen and the user wants the video to play.
/// [muted] and [loop] are the sound and the loop that the screen wants.
///
/// The player is `video_player` ([ReelVideoPlayer]), on the platforms that have it (Android, iOS and
/// macOS). On the others the builder shows a short text that no player is installed, over the
/// poster, and never plays ([defaultReelVideoBuilder]). A test can give its own builder to
/// [ReelsScreen.videoBuilder].
typedef ReelVideoBuilder = Widget Function(
  BuildContext context,
  File file, {
  required bool playing,
  required bool muted,
  required bool loop,
});

/// Open the feed of the reels slot [slot] of [instance] on the full screen. The page shows at
/// once; the tunnel opens under it. It returns null: a feed sends nothing to the chat.
Future<String?> openReels(
  BuildContext context,
  InstanceListView instance,
  int slot, {
  required String title,
  Future<int> Function(String instanceId, int slot)? openTunnel,
}) async {
  final tunnel = (openTunnel ?? (id, s) => celautOpenTunnel(instanceId: id, slot: s))(instance.instanceId, slot);
  final result = await Navigator.of(context).push<Object>(
    MaterialPageRoute(
      builder: (_) => ReelsScreen(title: title, tunnel: tunnel, sessionKey: instance.instanceId),
    ),
  );
  if (result is CelautError && context.mounted) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(CelautStrings.errorText(result.kind))));
  }
  return null;
}

/// The color of a [rpb.ReelTone] in the theme: the frame of a reel and the background of its
/// text pages (`docs/celaut/reels.md`, section 5.4). A tone that is not known is neutral.
Color reelToneColor(BuildContext context, rpb.ReelTone tone) {
  final scheme = Theme.of(context).colorScheme;
  return switch (tone) {
    rpb.ReelTone.REEL_TONE_POSITIVE => mossFor(context),
    rpb.ReelTone.REEL_TONE_NEGATIVE => rustFor(context),
    rpb.ReelTone.REEL_TONE_WARNING => Theme.of(context).brightness == Brightness.dark
        ? const Color(0xFFFFCC80)
        : const Color(0xFF8A5A00),
    rpb.ReelTone.REEL_TONE_ACCENT => scheme.primary,
    _ => scheme.onSurfaceVariant,
  };
}

/// The words for a screen reader for the counter, for example "23 reels, 14 minutes, attention
/// 62 percent" (`docs/celaut/reels.md`, section 7, "Format").
String reelsCounterWords(AppLocalizations l, {required int reels, required Duration elapsed, required int? attention}) {
  final s = elapsed.inSeconds;
  final h = s ~/ 3600;
  final m = (s % 3600) ~/ 60;
  final time = h > 0
      ? [l.reelsHoursWords(h), if (m > 0) l.reelsMinutesWords(m)].join(' ')
      : m > 0
          ? l.reelsMinutesWords(m)
          : l.reelsSecondsWords(s % 60);
  final a = attention == null ? l.reelsAttentionNone : l.reelsAttentionWords(attention);
  return l.reelsCounterSemantics(l.reelsCountWords(reels), time, a);
}

/// The full-screen feed of a reels slot (`docs/celaut/reels.md`, section 7).
///
/// Give it the [tunnel] to the slot (a page that opens a [ReelsClient] on the local port), or a
/// [client] (tests). On a pop, the page closes the client after the queue of votes is sent, and
/// pops a [CelautError] if the tunnel failed.
///
/// The session counter comes from [session], or from the session of [sessionKey] in [sessions]
/// (the sessions of the app by default). [videoBuilder] draws the videos (see [ReelVideoBuilder]).
class ReelsScreen extends StatefulWidget {
  const ReelsScreen({
    super.key,
    required this.title,
    this.tunnel,
    this.client,
    this.session,
    this.sessions,
    this.sessionKey = 'reels',
    this.videoBuilder = platformReelVideoBuilder,
  }) : assert(tunnel != null || client != null);

  final String title;
  final Future<int>? tunnel;
  final ReelsClient? client;
  final ReelsSession? session;
  final ReelsSessions? sessions;
  final String sessionKey;
  final ReelVideoBuilder videoBuilder;

  @override
  State<ReelsScreen> createState() => _ReelsScreenState();
}

/// The builder of the app: the player of the platform if there is one, if not the text of
/// [defaultReelVideoBuilder].
Widget platformReelVideoBuilder(
  BuildContext context,
  File file, {
  required bool playing,
  required bool muted,
  required bool loop,
}) {
  if (!reelVideoPlayerAvailable) {
    return defaultReelVideoBuilder(context, file, playing: playing, muted: muted, loop: loop);
  }
  return ReelVideoPlayer(key: ValueKey(file.path), file: file, playing: playing, muted: muted, loop: loop);
}

/// The builder for a platform with no player. It shows a short text, and it never plays.
Widget defaultReelVideoBuilder(
  BuildContext context,
  File file, {
  required bool playing,
  required bool muted,
  required bool loop,
}) {
  return Center(
    key: const Key('reels-no-player'),
    child: Container(
      // The side margin keeps the text away from the sound button.
      margin: const EdgeInsets.symmetric(horizontal: 72),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.7), borderRadius: BorderRadius.circular(12)),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        const Icon(Icons.videocam_off_outlined, color: Colors.white),
        const SizedBox(width: 12),
        Flexible(
          child: Text(context.l10n.reelsNoPlayer, style: const TextStyle(color: Colors.white, fontSize: 14)),
        ),
      ]),
    ),
  );
}

const _scrim = Color(0xE6000000);
const _fieldBackground = Color(0xFF101010);

class _ReelsScreenState extends State<ReelsScreen> with WidgetsBindingObserver {
  ReelsClient? _client;
  late final ReelsSession _session;
  Timer? _timer;
  final _focus = FocusNode();
  final _vertical = PageController();
  final Map<String, PageController> _horizontal = {};

  bool _resumed = true;
  bool _muted = true;

  String _feedId = '';

  /// The position of the user: the current reel by its id (null at the end of the feed), its
  /// index in the vertical list (the list has one more item than the feed: the end), and the
  /// current page.
  String? _reelId;
  int _index = 0;
  int _page = 0;
  bool _atEnd = false;

  /// The height of the block at the bottom: the text pages keep their text above it.
  final _bottomHeight = ValueNotifier<double>(180);

  @override
  void initState() {
    super.initState();
    _session = widget.session ?? (widget.sessions ?? reelsSessions).open(widget.sessionKey);
    _session.setActive(true);
    // The time of the counter shows each second.
    _timer = Timer.periodic(const Duration(seconds: 1), (_) => _session.tick());
    WidgetsBinding.instance.addObserver(this);
    final given = widget.client;
    if (given != null) {
      _use(given);
    } else {
      widget.tunnel!.then((port) {
        if (mounted) setState(() => _use(ReelsClient(port: port)));
      }, onError: (Object e) {
        if (!mounted) return;
        Navigator.of(context).pop(
          e is CelautError ? e : CelautError(kind: CelautErrorKind.protocol, message: '$e'),
        );
      });
    }
  }

  void _use(ReelsClient client) {
    _client = client;
    client.addListener(_changed);
    client.start();
    _reconcile();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final on = state == AppLifecycleState.resumed;
    if (on == _resumed) return;
    // The time and the video stop when the app goes to the background.
    _session.setActive(on);
    setState(() => _resumed = on);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _timer?.cancel();
    _session.setActive(false);
    _focus.dispose();
    _bottomHeight.dispose();
    _vertical.dispose();
    for (final c in _horizontal.values) {
      c.dispose();
    }
    final client = _client;
    if (client != null) {
      client.removeListener(_changed);
      // A screen of a test owns nothing: its client is closed by the test.
      if (widget.client == null) unawaited(client.closeWhenSent());
    }
    super.dispose();
  }

  void _changed() {
    if (!mounted) return;
    setState(_reconcile);
  }

  // --- Position ----------------------------------------------------------------------

  List<ReelData> get _reels => _client?.feed.reels ?? const [];

  /// Keep the position of the user after a change of the feed (section 6.1): an event never
  /// moves the user, by the `reel_id` of the current reel.
  void _reconcile() {
    final client = _client;
    if (client == null) return;
    final feed = client.feed;
    final reels = feed.reels;
    final oldReel = _reelId;
    var index = _index;
    if (feed.id != _feedId) {
      // A new feed: it shows from its first reel.
      _feedId = feed.id;
      _atEnd = false;
      _reelId = null;
      index = 0;
      for (final c in _horizontal.values) {
        c.dispose();
      }
      _horizontal.clear();
    } else if (_reelId != null) {
      final at = reels.indexWhere((r) => r.id == _reelId);
      // A reel that is removed: the next reel is at the same index.
      if (at >= 0) index = at;
    }
    if (reels.isEmpty) {
      index = 0;
    } else if (!_atEnd && index >= reels.length) {
      index = reels.length - 1;
    }
    // At the end, a reel that the service adds is the next reel.
    _atEnd = reels.isEmpty ? true : (_atEnd && index >= reels.length);
    if (_atEnd) index = reels.length;
    _index = index;
    _reelId = _atEnd ? null : reels[index].id;
    if (_reelId != oldReel) _page = 0;
    if (!_atEnd) _page = min(_page, reels[index].pages.length - 1);
    _horizontal.removeWhere((id, c) {
      final gone = !reels.any((r) => r.id == id);
      if (gone) c.dispose();
      return gone;
    });
    _effects();
    if (_vertical.hasClients && (_vertical.page?.round() ?? index) != index) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _vertical.hasClients) _vertical.jumpToPage(_index);
      });
    }
    final h = _reelId == null ? null : _horizontal[_reelId];
    if (h != null && h.hasClients && (h.page?.round() ?? _page) != _page) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && h.hasClients) h.jumpToPage(_page);
      });
    }
  }

  /// The session and the files follow the position.
  void _effects() {
    _session.showReel(_reelId);
    _client?.prefetch(_index, _page);
  }

  void _announce() {
    final l = context.l10n;
    final reels = _reels;
    final String text;
    if (_atEnd || _index >= reels.length) {
      text = l.reelsEnd;
    } else {
      final reel = reels[_index];
      final position = reel.pages.length > 1
          ? l.reelsPosition(_index + 1, _page + 1, reel.pages.length)
          : l.reelsPositionOnePage(_index + 1);
      final name = reel.title.isNotEmpty ? reel.title : reel.author;
      text = name.isEmpty ? position : l.reelsPositionTitled(name, position);
    }
    unawaited(SemanticsService.sendAnnouncement(View.of(context), text, Directionality.of(context)));
  }

  /// The vertical list shows another item (a swipe, a button, a key).
  void _onReelPage(int i) {
    final reels = _reels;
    if (i == _index) return;
    setState(() {
      _index = i;
      _atEnd = i >= reels.length;
      _reelId = _atEnd ? null : reels[i].id;
      _page = 0;
    });
    _effects();
    _announce();
  }

  void _onPage(String reelId, int page) {
    if (reelId != _reelId || page == _page) return;
    setState(() => _page = page);
    _effects();
    _announce();
  }

  bool get _still => MediaQuery.disableAnimationsOf(context);

  void _moveReel(int delta) {
    final to = _index + delta;
    if (to < 0 || to > _reels.length || !_vertical.hasClients) return;
    _goTo(_vertical, to);
  }

  void _movePage(int delta) {
    final id = _reelId;
    final c = id == null ? null : _horizontal[id];
    if (id == null || c == null || !c.hasClients) return;
    final to = _page + delta;
    if (to < 0 || to >= _reels[_index].pages.length) return;
    _goTo(c, to);
  }

  void _goTo(PageController c, int page) {
    if (_still) {
      c.jumpToPage(page);
    } else {
      unawaited(c.animateToPage(page, duration: const Duration(milliseconds: 250), curve: Curves.easeOut));
    }
  }

  KeyEventResult _key(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent || _client == null) return KeyEventResult.ignored;
    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowDown || LogicalKeyboardKey.pageDown:
        _moveReel(1);
      case LogicalKeyboardKey.arrowUp || LogicalKeyboardKey.pageUp:
        _moveReel(-1);
      case LogicalKeyboardKey.arrowRight:
        _movePage(1);
      case LogicalKeyboardKey.arrowLeft:
        _movePage(-1);
      default:
        return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  // --- Build -------------------------------------------------------------------------

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final client = _client;
    final feed = client?.feed;
    final reel = client != null && !_atEnd && _index < _reels.length ? _reels[_index] : null;
    return Focus(
      focusNode: _focus,
      autofocus: true,
      onKeyEvent: _key,
      child: Scaffold(
        key: const Key('reels-screen'),
        backgroundColor: _fieldBackground,
        body: Stack(fit: StackFit.expand, children: [
          if (client == null || !client.loaded)
            _centered(const Key('reels-loading'), const CircularProgressIndicator(), l.reelsLoading)
          else if (feed!.id.isEmpty)
            _centered(const Key('reels-none'), const Icon(Icons.video_library_outlined, color: Colors.white, size: 48),
                l.reelsNoFeed)
          else
            _feed(context, client),
          Positioned(left: 0, right: 0, top: 0, child: _topBar(context, feed?.title ?? '')),
          if (reel != null)
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: _MeasureHeight(onHeight: (h) {
                if (mounted) _bottomHeight.value = h;
              }, child: _bottom(context, client!, reel)),
            ),
        ]),
      ),
    );
  }

  Widget _centered(Key key, Widget top, String text) {
    return Center(
      key: key,
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          top,
          const SizedBox(height: 16),
          Text(text, textAlign: TextAlign.center, style: const TextStyle(color: Colors.white, fontSize: 16)),
        ]),
      ),
    );
  }

  Widget _topBar(BuildContext context, String feedTitle) {
    final title = feedTitle.isNotEmpty ? feedTitle : widget.title;
    const style = TextStyle(color: Colors.white, fontSize: 14, fontWeight: FontWeight.w500);
    return DecoratedBox(
      decoration: const BoxDecoration(
        // The shade is strong where the text is, so that it keeps the contrast on a light page.
        gradient: LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          stops: [0, 0.7, 1],
          colors: [_scrim, Color(0xB3000000), Color(0x00000000)],
        ),
      ),
      child: SafeArea(
        bottom: false,
        child: SizedBox(
          height: 56,
          child: Row(children: [
            IconButton(
              key: const Key('reels-close'),
              tooltip: context.l10n.reelsCloseTooltip,
              iconSize: 28,
              constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
              color: Colors.white,
              icon: const Icon(Icons.close),
              onPressed: () => Navigator.of(context).pop(),
            ),
            Expanded(
              child: Text(
                title,
                key: const Key('reels-title'),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: style,
              ),
            ),
            const SizedBox(width: 8),
            // The counter shrinks before it overflows: it must always be on the screen.
            ConstrainedBox(
              constraints: BoxConstraints(maxWidth: MediaQuery.sizeOf(context).width * 0.62),
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: Alignment.centerRight,
                child: _counter(context, style),
              ),
            ),
            const SizedBox(width: 16),
          ]),
        ),
      ),
    );
  }

  /// "N reels · m:ss · NN%": the three values have the same style, with no color that judges.
  Widget _counter(BuildContext context, TextStyle style) {
    final l = context.l10n;
    return ListenableBuilder(
      listenable: _session,
      builder: (context, _) {
        final reels = _session.reelsSeen;
        final elapsed = _session.elapsed;
        final attention = _session.attention;
        final percent = attention == null ? '–' : '$attention%';
        final text = l.reelsCounter(reels, ReelsSession.formatElapsed(elapsed), percent);
        return Semantics(
          key: const Key('reels-counter'),
          container: true,
          label: reelsCounterWords(l, reels: reels, elapsed: elapsed, attention: attention),
          excludeSemantics: true,
          child: Text(text, maxLines: 1, style: style.copyWith(fontFeatures: const [FontFeature.tabularFigures()])),
        );
      },
    );
  }

  Widget _feed(BuildContext context, ReelsClient client) {
    final l = context.l10n;
    final reels = client.feed.reels;
    final actions = <CustomSemanticsAction, VoidCallback>{
      if (_index < reels.length) CustomSemanticsAction(label: l.reelsNextReel): () => _moveReel(1),
      if (_index > 0) CustomSemanticsAction(label: l.reelsPreviousReel): () => _moveReel(-1),
      if (!_atEnd && _index < reels.length && _page < reels[_index].pages.length - 1)
        CustomSemanticsAction(label: l.reelsNextPage): () => _movePage(1),
      if (!_atEnd && _page > 0) CustomSemanticsAction(label: l.reelsPreviousPage): () => _movePage(-1),
    };
    return Semantics(
      container: true,
      explicitChildNodes: true,
      customSemanticsActions: actions,
      child: PageView.builder(
        key: const Key('reels-vertical'),
        scrollDirection: Axis.vertical,
        controller: _vertical,
        onPageChanged: _onReelPage,
        itemCount: reels.length + 1,
        itemBuilder: (context, i) {
          if (i >= reels.length) return _end(context, client);
          final reel = reels[i];
          return _ReelView(
            key: ValueKey(reel.id),
            client: client,
            reel: reel,
            controller: _horizontal.putIfAbsent(reel.id, () => PageController(keepPage: false)),
            // The reel after the current one loads its first page, and no other reel loads.
            role: i == _index
                ? _Role.current
                : i == _index + 1
                    ? _Role.next
                    : _Role.other,
            page: _page,
            active: _resumed,
            muted: _muted,
            onMuted: (m) => setState(() => _muted = m),
            onPage: _onPage,
            onMovePage: _movePage,
            videoBuilder: widget.videoBuilder,
            bottomHeight: _bottomHeight,
          );
        },
      ),
    );
  }

  Widget _end(BuildContext context, ReelsClient client) {
    final l = context.l10n;
    final feed = client.feed;
    if (feed.hasMore) {
      return _centered(const Key('reels-more'), const CircularProgressIndicator(), l.reelsLoadingMore);
    }
    return Center(
      key: const Key('reels-end'),
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          const Icon(Icons.check_circle_outline, color: Colors.white, size: 48),
          const SizedBox(height: 16),
          Text(
            feed.endText.isNotEmpty ? feed.endText : l.reelsEnd,
            textAlign: TextAlign.center,
            style: const TextStyle(color: Colors.white, fontSize: 16),
          ),
          const SizedBox(height: 24),
          Wrap(alignment: WrapAlignment.center, spacing: 12, runSpacing: 12, children: [
            OutlinedButton(
              key: const Key('reels-first'),
              style: OutlinedButton.styleFrom(minimumSize: const Size(88, 48), foregroundColor: Colors.white),
              onPressed: () => _goTo(_vertical, 0),
              child: Text(l.reelsEndFirst),
            ),
            FilledButton(
              key: const Key('reels-end-close'),
              style: FilledButton.styleFrom(
                minimumSize: const Size(88, 48),
                backgroundColor: Colors.white,
                foregroundColor: Colors.black,
              ),
              onPressed: () => Navigator.of(context).pop(),
              child: Text(l.reelsEndClose),
            ),
          ]),
        ]),
      ),
    );
  }

  /// The title, the author and the caption, over a shade that keeps the contrast, and the two
  /// buttons of the vote (always on the screen, 48 dp or more).
  Widget _bottom(BuildContext context, ReelsClient client, ReelData reel) {
    final l = context.l10n;
    final vote = client.voteOf(reel);
    final page = reel.pages[min(_page, reel.pages.length - 1)];
    return DecoratedBox(
      decoration: const BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          stops: [0, 0.3, 1],
          colors: [Color(0x00000000), Color(0xB3000000), _scrim],
        ),
      ),
      child: SafeArea(
        top: false,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 32, 16, 8),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            if (reel.title.isNotEmpty)
              Text(
                reel.title,
                key: const Key('reels-reel-title'),
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: Colors.white, fontSize: 16, fontWeight: FontWeight.w600),
              ),
            if (reel.author.isNotEmpty)
              Text(
                reel.author,
                key: const Key('reels-author'),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: Colors.white70, fontSize: 14),
              ),
            if (page.caption.isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 84),
                  child: SingleChildScrollView(
                    child: Padding(
                      padding: const EdgeInsets.only(bottom: 4),
                      child: Text(
                        page.caption,
                        key: const Key('reels-caption'),
                        style: const TextStyle(color: Colors.white, fontSize: 14),
                      ),
                    ),
                  ),
                ),
              ),
            const SizedBox(height: 8),
            Row(mainAxisAlignment: MainAxisAlignment.center, children: [
              _VoteButton(
                key: const Key('reels-dislike'),
                label: l.reelsDislike,
                on: vote == rpb.Vote.VOTE_DISLIKE,
                icon: Icons.thumb_down_outlined,
                onIcon: Icons.thumb_down,
                onTap: () => setState(() => client.vote(reel, rpb.Vote.VOTE_DISLIKE)),
              ),
              const SizedBox(width: 32),
              _VoteButton(
                key: const Key('reels-like'),
                label: l.reelsLike,
                on: vote == rpb.Vote.VOTE_LIKE,
                icon: Icons.thumb_up_outlined,
                onIcon: Icons.thumb_up,
                onTap: () => setState(() => client.vote(reel, rpb.Vote.VOTE_LIKE)),
              ),
            ]),
          ]),
        ),
      ),
    );
  }
}

/// A button of the vote: 56 dp, with a label for a screen reader, and on or off. It has no number.
class _VoteButton extends StatelessWidget {
  const _VoteButton({
    super.key,
    required this.label,
    required this.on,
    required this.icon,
    required this.onIcon,
    required this.onTap,
  });

  final String label;
  final bool on;
  final IconData icon;
  final IconData onIcon;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: on,
      label: label,
      onTap: onTap,
      excludeSemantics: true,
      child: Tooltip(
        message: label,
        child: Material(
          color: on ? Colors.white : Colors.white.withValues(alpha: 0.18),
          shape: const CircleBorder(),
          child: InkWell(
            customBorder: const CircleBorder(),
            onTap: onTap,
            child: SizedBox(
              width: 56,
              height: 56,
              child: Icon(on ? onIcon : icon, size: 28, color: on ? Colors.black : Colors.white),
            ),
          ),
        ),
      ),
    );
  }
}

/// The place of a reel in the list: it decides which files it may read (section 6.3).
enum _Role { current, next, other }

/// What a page tells the reel about a tap on its middle.
class _PageHandle {
  VoidCallback? onTap;
}

/// One reel: its pages in a horizontal [PageView], the dots, and the frame of its tone.
class _ReelView extends StatefulWidget {
  const _ReelView({
    super.key,
    required this.client,
    required this.reel,
    required this.controller,
    required this.role,
    required this.page,
    required this.active,
    required this.muted,
    required this.onMuted,
    required this.onPage,
    required this.onMovePage,
    required this.videoBuilder,
    required this.bottomHeight,
  });

  final ReelsClient client;
  final ReelData reel;
  final PageController controller;
  final _Role role;

  /// The current page of the current reel.
  final int page;
  final bool active;
  final bool muted;
  final ValueChanged<bool> onMuted;
  final void Function(String reelId, int page) onPage;
  final ValueChanged<int> onMovePage;
  final ReelVideoBuilder videoBuilder;
  final ValueListenable<double> bottomHeight;

  @override
  State<_ReelView> createState() => _ReelViewState();
}

class _ReelViewState extends State<_ReelView> {
  final Map<int, _PageHandle> _handles = {};

  bool get _current => widget.role == _Role.current;

  /// A tap on the left or the right edge moves the page, a tap in the middle is for the page.
  void _tap(TapUpDetails d) {
    if (!_current) return;
    final pages = widget.reel.pages.length;
    final width = context.size?.width ?? 0;
    final x = d.localPosition.dx;
    if (pages > 1 && x < width * 0.2) {
      widget.onMovePage(-1);
    } else if (pages > 1 && x > width * 0.8) {
      widget.onMovePage(1);
    } else {
      _handles[widget.page]?.onTap?.call();
    }
  }

  bool _fetch(int i) => switch (widget.role) {
        _Role.current => (i - widget.page).abs() <= 1,
        _Role.next => i == 0,
        _Role.other => false,
      };

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final reel = widget.reel;
    final tone = reel.tone == rpb.ReelTone.REEL_TONE_NEUTRAL ? null : reelToneColor(context, reel.tone);
    final top = MediaQuery.paddingOf(context).top + 56;
    return Container(
      foregroundDecoration: tone == null ? null : BoxDecoration(border: Border.all(color: tone, width: 4)),
      child: Stack(fit: StackFit.expand, children: [
        GestureDetector(
          behavior: HitTestBehavior.translucent,
          onTapUp: _tap,
          child: PageView.builder(
            key: const Key('reels-horizontal'),
            controller: widget.controller,
            // A reel with one page ignores the horizontal swipe.
            physics: reel.pages.length > 1 ? null : const NeverScrollableScrollPhysics(),
            onPageChanged: (p) => widget.onPage(reel.id, p),
            itemCount: reel.pages.length,
            itemBuilder: (context, i) {
              final handle = _handles.putIfAbsent(i, _PageHandle.new);
              final page = reel.pages[i];
              final here = _current && i == widget.page;
              return switch (page.kind) {
                ReelPageKind.video => _VideoPage(
                    client: widget.client,
                    page: page,
                    fetch: _fetch(i),
                    playable: here,
                    active: widget.active,
                    muted: widget.muted,
                    onMuted: widget.onMuted,
                    handle: handle,
                    videoBuilder: widget.videoBuilder,
                  ),
                ReelPageKind.image => _ImagePage(client: widget.client, page: page, fetch: _fetch(i), handle: handle),
                ReelPageKind.text => _TextPage(
                    page: page,
                    tone: reel.tone,
                    bottomHeight: widget.bottomHeight,
                    dots: reel.pages.length > 1,
                  ),
              };
            },
          ),
        ),
        if (reel.pages.length > 1)
          Positioned(
            top: top + 4,
            left: 0,
            right: 0,
            child: Center(
              child: Semantics(
                container: true,
                label: l.reelsPageDots(min(widget.page, reel.pages.length - 1) + 1, reel.pages.length),
                excludeSemantics: true,
                child: _Dots(
                  key: const Key('reels-dots'),
                  count: reel.pages.length,
                  current: _current ? widget.page : 0,
                ),
              ),
            ),
          ),
      ]),
    );
  }
}

/// The row of dots with the position of the page, on a dark pill so that it shows on any page.
class _Dots extends StatelessWidget {
  const _Dots({super.key, required this.count, required this.current});

  final int count;
  final int current;

  @override
  Widget build(BuildContext context) {
    return DecoratedBox(
      decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.55), borderRadius: BorderRadius.circular(12)),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          for (var i = 0; i < count; i++)
            Container(
              key: Key('reels-dot-$i'),
              width: i == current ? 10 : 8,
              height: i == current ? 10 : 8,
              margin: const EdgeInsets.symmetric(horizontal: 3),
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: i == current ? Colors.white : Colors.white.withValues(alpha: 0.45),
              ),
            ),
        ]),
      ),
    );
  }
}

/// A text page: the tone is the background, the text scrolls if it is long. The scroll area is
/// between the top bar (and the dots) and the block at the bottom: the text never goes under them.
class _TextPage extends StatelessWidget {
  const _TextPage({required this.page, required this.tone, required this.bottomHeight, required this.dots});

  final ReelPageData page;
  final rpb.ReelTone tone;
  final ValueListenable<double> bottomHeight;
  final bool dots;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final background = tone == rpb.ReelTone.REEL_TONE_NEUTRAL
        ? scheme.surfaceContainerHighest
        : Color.alphaBlend(reelToneColor(context, tone).withValues(alpha: 0.22), scheme.surface);
    final top = MediaQuery.paddingOf(context).top + 56 + (dots ? 40 : 0);
    return ColoredBox(
      key: const Key('reels-text-page'),
      color: background,
      child: ValueListenableBuilder<double>(
        valueListenable: bottomHeight,
        builder: (context, bottom, _) => Padding(
          padding: EdgeInsets.only(top: top, bottom: bottom),
          child: LayoutBuilder(
            builder: (context, box) => SingleChildScrollView(
              padding: const EdgeInsets.symmetric(horizontal: 28, vertical: 8),
              child: ConstrainedBox(
                constraints: BoxConstraints(minHeight: max(0, box.maxHeight - 16)),
                child: Center(
                  child: Text(
                    page.text,
                    style: Theme.of(context).textTheme.headlineSmall?.copyWith(color: scheme.onSurface, height: 1.35),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Tells its parent the height that it has after the layout.
class _MeasureHeight extends SingleChildRenderObjectWidget {
  const _MeasureHeight({required this.onHeight, required super.child});

  final ValueChanged<double> onHeight;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderMeasureHeight(onHeight);

  @override
  void updateRenderObject(BuildContext context, _RenderMeasureHeight renderObject) => renderObject.onHeight = onHeight;
}

class _RenderMeasureHeight extends RenderProxyBox {
  _RenderMeasureHeight(this.onHeight);

  ValueChanged<double> onHeight;
  double _last = -1;

  @override
  void performLayout() {
    super.performLayout();
    final h = size.height;
    if (h == _last) return;
    _last = h;
    // The report comes after the layout: the listeners build again in the next frame.
    WidgetsBinding.instance.addPostFrameCallback((_) => onHeight(h));
  }
}

/// The text that tells that a file cannot be read, over a shade.
class _Unavailable extends StatelessWidget {
  const _Unavailable();

  @override
  Widget build(BuildContext context) {
    return Center(
      key: const Key('reels-unavailable'),
      child: Container(
        margin: const EdgeInsets.symmetric(horizontal: 32),
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.7), borderRadius: BorderRadius.circular(12)),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          const Icon(Icons.broken_image_outlined, color: Colors.white),
          const SizedBox(width: 12),
          Flexible(
            child: Text(context.l10n.reelsFileUnavailable, style: const TextStyle(color: Colors.white, fontSize: 14)),
          ),
        ]),
      ),
    );
  }
}

/// An image that the client reads: from memory, or with `DownloadFile` if [fetch] is true (a
/// file that is not in the set of section 6.3 is never read). A tap in [handle] reads it again.
class _LoadedImage extends StatefulWidget {
  const _LoadedImage({
    required this.client,
    required this.ref,
    required this.fetch,
    this.handle,
    this.label,
    this.showFailure = true,
  });

  final ReelsClient client;
  final ReelFileRef? ref;
  final bool fetch;
  final _PageHandle? handle;
  final String? label;
  final bool showFailure;

  @override
  State<_LoadedImage> createState() => _LoadedImageState();
}

class _LoadedImageState extends State<_LoadedImage> {
  Uint8List? _bytes;
  bool _failed = false;

  /// The key of the file that is being read now, if any.
  String? _loadingKey;

  @override
  void initState() {
    super.initState();
    _begin();
  }

  @override
  void didUpdateWidget(_LoadedImage old) {
    super.didUpdateWidget(old);
    if (old.ref?.key != widget.ref?.key) {
      _bytes = null;
      _failed = false;
    }
    // A file that failed is read again only by a tap, not by a rebuild.
    if (_bytes == null && !_failed && _loadingKey != widget.ref?.key) _begin();
  }

  void _begin() {
    final ref = widget.ref;
    widget.handle?.onTap = _retry;
    if (ref == null) return;
    _bytes ??= widget.client.cachedImage(ref);
    if (_bytes != null || !widget.fetch) return;
    _loadingKey = ref.key;
    widget.client.image(ref).then((bytes) {
      if (_loadingKey == ref.key) _loadingKey = null;
      if (!mounted || widget.ref?.key != ref.key) return;
      setState(() {
        _bytes = bytes;
        _failed = bytes == null;
      });
    });
  }

  void _retry() {
    if (!_failed) return;
    setState(() => _failed = false);
    _begin();
  }

  @override
  Widget build(BuildContext context) {
    final bytes = _bytes;
    if (bytes != null) {
      return Image.memory(
        bytes,
        fit: BoxFit.contain,
        gaplessPlayback: true,
        semanticLabel: widget.label,
        excludeFromSemantics: widget.label == null,
      );
    }
    if (!widget.showFailure) return const SizedBox.expand();
    if (_failed) return const _Unavailable();
    return const Center(child: CircularProgressIndicator());
  }
}

class _ImagePage extends StatelessWidget {
  const _ImagePage({required this.client, required this.page, required this.fetch, required this.handle});

  final ReelsClient client;
  final ReelPageData page;
  final bool fetch;
  final _PageHandle handle;

  @override
  Widget build(BuildContext context) {
    return ColoredBox(
      key: const Key('reels-image-page'),
      color: Colors.black,
      child: _LoadedImage(client: client, ref: page.file, fetch: fetch, handle: handle, label: page.altText),
    );
  }
}

/// A video page: the poster, and over it the player of the builder when the page is current.
class _VideoPage extends StatefulWidget {
  const _VideoPage({
    required this.client,
    required this.page,
    required this.fetch,
    required this.playable,
    required this.active,
    required this.muted,
    required this.onMuted,
    required this.handle,
    required this.videoBuilder,
  });

  final ReelsClient client;
  final ReelPageData page;
  final bool fetch;

  /// This page is the current page of the current reel.
  final bool playable;
  final bool active;
  final bool muted;
  final ValueChanged<bool> onMuted;
  final _PageHandle handle;
  final ReelVideoBuilder videoBuilder;

  @override
  State<_VideoPage> createState() => _VideoPageState();
}

class _VideoPageState extends State<_VideoPage> {
  File? _file;
  bool _failed = false;

  /// The key of the file that is being read now, if any.
  String? _loadingKey;

  /// What the user chose with a tap: true plays, false pauses, null nothing yet.
  bool? _user;

  @override
  void initState() {
    super.initState();
    widget.handle.onTap = _tap;
    _begin();
  }

  @override
  void didUpdateWidget(_VideoPage old) {
    super.didUpdateWidget(old);
    widget.handle.onTap = _tap;
    if (old.page.file?.key != widget.page.file?.key) {
      _file = null;
      _failed = false;
    }
    // The choice of a tap is for the time on the page.
    if (!widget.playable) _user = null;
    // A file that failed is read again only by a tap, not by a rebuild.
    if (_file == null && !_failed && _loadingKey != widget.page.file?.key) _begin();
  }

  void _begin() {
    final ref = widget.page.file;
    if (ref == null) return;
    _file ??= widget.client.cachedVideo(ref);
    if (_file != null || !widget.fetch) return;
    _loadingKey = ref.key;
    widget.client.video(ref).then((file) {
      if (_loadingKey == ref.key) _loadingKey = null;
      if (!mounted || widget.page.file?.key != ref.key) return;
      setState(() {
        _file = file;
        _failed = file == null;
      });
    });
  }

  bool _autoplay(BuildContext context) => !MediaQuery.disableAnimationsOf(context);

  /// The player is on the page when the page is current and the file is ready, unless "reduce
  /// motion" is on and the user did not play (then the poster shows with a play button).
  bool _showPlayer(BuildContext context) =>
      _file != null && widget.playable && (_user != null || _autoplay(context));

  bool _playing(BuildContext context) => _showPlayer(context) && widget.active && (_user ?? true);

  void _tap() {
    if (_failed) {
      setState(() => _failed = false);
      _begin();
    } else if (_file != null && widget.playable) {
      setState(() => _user = !_playing(context));
    }
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final file = _file;
    final playing = _playing(context);
    // With "reduce motion", the poster shows with a play button until the user plays.
    final player = _showPlayer(context);
    final playButton = file != null && widget.playable && !_playing(context) && (_user == false || !player);
    return Semantics(
      label: widget.page.altText,
      container: true,
      child: ColoredBox(
        key: const Key('reels-video-page'),
        color: Colors.black,
        child: Stack(fit: StackFit.expand, children: [
          _LoadedImage(
            client: widget.client,
            ref: widget.page.poster,
            fetch: widget.fetch,
            showFailure: false,
            label: widget.page.altText.isEmpty ? null : widget.page.altText,
          ),
          if (player)
            ExcludeSemantics(
              child: widget.videoBuilder(context, file!, playing: playing, muted: widget.muted, loop: true),
            ),
          if (_failed) const _Unavailable(),
          if (file == null && !_failed && _loadingKey != null) const Center(child: CircularProgressIndicator()),
          if (playButton)
            Center(
              child: Semantics(
                button: true,
                label: l.reelsPlay,
                onTap: _tap,
                excludeSemantics: true,
                child: Container(
                  key: const Key('reels-play'),
                  width: 72,
                  height: 72,
                  decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.6), shape: BoxShape.circle),
                  child: const Icon(Icons.play_arrow, color: Colors.white, size: 48),
                ),
              ),
            ),
          if (file != null && widget.playable)
            Positioned(
              right: 8,
              top: 0,
              bottom: 0,
              child: Center(
                child: DecoratedBox(
                  decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.55), shape: BoxShape.circle),
                  child: IconButton(
                    key: const Key('reels-mute'),
                    tooltip: widget.muted ? l.reelsSoundOn : l.reelsSoundOff,
                    constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
                    color: Colors.white,
                    icon: Icon(widget.muted ? Icons.volume_off : Icons.volume_up),
                    onPressed: () => widget.onMuted(!widget.muted),
                  ),
                ),
              ),
            ),
        ]),
      ),
    );
  }
}
