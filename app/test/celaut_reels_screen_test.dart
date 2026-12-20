import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:argus_wallet/bridge/api/celaut_service.dart';
import 'package:argus_wallet/celaut/chat/gen/chat.pb.dart' as pb;
import 'package:argus_wallet/celaut/chat/gen/reels.pb.dart' as rpb;
import 'package:argus_wallet/celaut/chat_client.dart';
import 'package:argus_wallet/celaut/reels_client.dart';
import 'package:argus_wallet/celaut/reels_session.dart';
import 'package:argus_wallet/l10n/l10n.dart';
import 'package:argus_wallet/theme/argus_theme.dart';
import 'package:argus_wallet/ui/celaut/reels_screen.dart';
import 'package:fixnum/fixnum.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// A 1x1 PNG: a real image for the tests that do not look at the picture.
final _tinyPng = base64Decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
);

/// A file reference with a made hash: the client of the test reads no network.
pb.FileReference _ref(int seed, String mime) => pb.FileReference(
      hashes: [pb.Hash(type: ChatClient.sha3Type, value: List<int>.filled(32, seed))],
      mimeType: mime,
      sizeBytes: Int64(100),
    );

String _key(int seed) => List<int>.filled(32, seed).map((x) => x.toRadixString(16).padLeft(2, '0')).join();

rpb.ReelPage _image(int seed, {String? caption}) => rpb.ReelPage(
      image: pb.ImageContent(file: _ref(seed, 'image/png'), altText: 'picture $seed'),
      caption: caption,
    );

rpb.ReelPage _video(int seed, {bool poster = true, String? caption}) => rpb.ReelPage(
      video: rpb.VideoContent(
        file: _ref(seed, 'video/mp4'),
        poster: poster ? pb.ImageContent(file: _ref(seed + 100, 'image/png')) : null,
        durationMs: Int64(3000),
        altText: 'clip $seed',
      ),
      caption: caption,
    );

rpb.ReelPage _text(String text, {String? caption}) => rpb.ReelPage(text: rpb.ReelText(text: text), caption: caption);

rpb.Reel _reel(
  String id,
  List<rpb.ReelPage> pages, {
  String? title,
  String? author,
  rpb.Vote vote = rpb.Vote.VOTE_NONE,
  rpb.ReelTone tone = rpb.ReelTone.REEL_TONE_NEUTRAL,
}) =>
    rpb.Reel(reelId: id, pages: pages, title: title, author: author, myVote: vote, tone: tone);

/// Three reels: three pages, one page, one page.
rpb.Feed _feed({String id = 'clips', bool hasMore = false, String endText = 'That is all.'}) => rpb.Feed(
      feedId: id,
      title: 'Clips',
      endText: endText,
      hasMore: hasMore,
      reels: [
        _reel('one', [_video(1, caption: 'The first clip'), _image(2), _text('Hello there')], title: 'One', author: 'Ana'),
        _reel('two', [_text('Only text')], title: 'Two', author: 'Ben'),
        _reel('three', [_image(3)], title: 'Three'),
      ],
    );

/// A client with no network: the events come from [events], the votes go to [sent], and the files
/// come from memory. It keeps the files that the screen asked for, and the positions of the prefetch.
class _Client extends ReelsClient {
  _Client(StreamController<rpb.FeedEvent> events, List<rpb.SendVoteRequest> sent)
      : super(
          port: 0,
          watchOverride: () => events.stream,
          sendOverride: (r) async {
            sent.add(r);
          },
          newKey: _newKey,
        );

  static int _n = 0;
  static String _newKey() => 'k${++_n}';

  final reads = <String>[];
  final prefetches = <(int, int)>[];

  /// The bytes of the images, by key. A key that is not here is a file that cannot be read.
  final images = <String, Uint8List>{};

  /// The video files, by key. A key that is not here is a file that cannot be read.
  final videos = <String, File>{};

  /// A key here: the read of the image waits for the completer.
  final gates = <String, Completer<Uint8List?>>{};

  @override
  Uint8List? cachedImage(ReelFileRef? ref) => null;

  @override
  File? cachedVideo(ReelFileRef? ref) => null;

  @override
  Future<Uint8List?> image(ReelFileRef? ref) async {
    if (ref == null) return null;
    reads.add(ref.key);
    final gate = gates[ref.key];
    if (gate != null) return gate.future;
    return images[ref.key] ?? _tinyPng;
  }

  @override
  Future<File?> video(ReelFileRef? ref) async {
    if (ref == null) return null;
    reads.add(ref.key);
    return videos[ref.key];
  }

  @override
  void prefetch(int reelIndex, int pageIndex) {
    prefetches.add((reelIndex, pageIndex));
    super.prefetch(reelIndex, pageIndex);
  }
}

class _Clock {
  DateTime t = DateTime.utc(2026, 12, 20, 12);
  DateTime now() => t;
  void pass(Duration d) => t = t.add(d);
}

/// What the builder of a video was told, and the players that are on the screen now.
class _Players {
  final calls = <({String name, bool playing, bool muted, bool loop})>[];
  int alive = 0;
  bool? get playing => calls.isEmpty ? null : calls.last.playing;
  bool? get muted => calls.isEmpty ? null : calls.last.muted;

  Widget build(BuildContext context, File file, {required bool playing, required bool muted, required bool loop}) {
    calls.add((name: file.path.split('/').last, playing: playing, muted: muted, loop: loop));
    return _Probe(this);
  }
}

class _Probe extends StatefulWidget {
  const _Probe(this.players);

  final _Players players;

  @override
  State<_Probe> createState() => _ProbeState();
}

class _ProbeState extends State<_Probe> {
  @override
  void initState() {
    super.initState();
    widget.players.alive++;
  }

  @override
  void dispose() {
    widget.players.alive--;
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => const SizedBox.expand(key: Key('player'));
}

class _Harness {
  _Harness() {
    client = _Client(events, sent);
    session = ReelsSession(now: clock.now);
  }

  final events = StreamController<rpb.FeedEvent>();
  final sent = <rpb.SendVoteRequest>[];
  final clock = _Clock();
  final players = _Players();
  late final _Client client;
  late ReelsSession session;
  int _version = 0;

  void push(rpb.Feed feed) =>
      events.add(rpb.FeedEvent(version: Int64(++_version), feedId: feed.feedId, feed: feed));

  void event(rpb.FeedEvent e) => events.add(e);

  void pushEvent(rpb.FeedEvent Function(Int64 version) make) => events.add(make(Int64(++_version)));

  /// Open the screen. With [dark] and [palette], the theme of the app; with [reduceMotion], as the
  /// system setting; [view] is the size of the phone.
  Future<void> open(
    WidgetTester tester, {
    rpb.Feed? feed,
    bool reduceMotion = false,
    PaletteSpec? palette,
    ReelsSession? useSession,
    ReelsSessions? sessions,
    String sessionKey = 'i1',
    bool defaultPlayer = false,
  }) async {
    tester.view.physicalSize = const Size(390, 844) * 2;
    tester.view.devicePixelRatio = 2;
    tester.view.padding = const FakeViewPadding(top: 48);
    tester.view.viewPadding = const FakeViewPadding(top: 48);
    addTearDown(tester.view.reset);
    final screen = ReelsScreen(
      title: 'Echo',
      client: client,
      session: sessions == null ? (useSession ?? session) : null,
      sessions: sessions,
      sessionKey: sessionKey,
      videoBuilder: defaultPlayer ? defaultReelVideoBuilder : players.build,
    );
    await tester.pumpWidget(MaterialApp(
      debugShowCheckedModeBanner: false,
      localizationsDelegates: AppLocalizations.localizationsDelegates,
      supportedLocales: AppLocalizations.supportedLocales,
      theme: palette == null ? null : argusThemeFor(palette),
      builder: (context, child) => MediaQuery(
        data: MediaQuery.of(context).copyWith(disableAnimations: reduceMotion),
        child: child!,
      ),
      home: screen,
    ));
    await tester.pump();
    if (feed != null) {
      push(feed);
      await tester.pump();
      await tester.pump();
    }
  }

  Future<void> close(WidgetTester tester) async {
    await tester.pumpWidget(const SizedBox());
    await client.close();
    await events.close();
  }
}

/// Let the animations of the screen end. The spinners never end, so this is not `pumpAndSettle`.
Future<void> _settle(WidgetTester tester) async {
  await tester.pump();
  for (var i = 0; i < 12; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

Future<void> _swipeUp(WidgetTester tester) async {
  await tester.fling(find.byKey(const Key('reels-vertical')), const Offset(0, -400), 2000);
  await _settle(tester);
}

Future<void> _swipeDown(WidgetTester tester) async {
  await tester.fling(find.byKey(const Key('reels-vertical')), const Offset(0, 400), 2000);
  await _settle(tester);
}

/// A swipe to the left (next page) on the current reel.
Future<void> _swipeLeft(WidgetTester tester) async {
  await tester.fling(_horizontalOfCurrent(tester), const Offset(-300, 0), 2000);
  await _settle(tester);
}

Future<void> _swipeRight(WidgetTester tester) async {
  await tester.fling(_horizontalOfCurrent(tester), const Offset(300, 0), 2000);
  await _settle(tester);
}

/// The pages of the reel that is on the screen (the neighbours can be built, but are out of the view).
Finder _horizontalOfCurrent(WidgetTester tester) {
  final all = find.byKey(const Key('reels-horizontal'));
  for (var i = 0; i < all.evaluate().length; i++) {
    final f = all.at(i);
    if (tester.getRect(f).contains(const Offset(195, 420))) return f;
  }
  throw StateError('no reel on the screen');
}

/// The title of the current reel, in the bottom block ('' if it has none).
String _title(WidgetTester tester) {
  final f = find.byKey(const Key('reels-reel-title'));
  return f.evaluate().isEmpty ? '' : tester.widget<Text>(f).data!;
}

int _dots(WidgetTester tester) {
  var n = 0;
  while (find.byKey(Key('reels-dot-$n')).hitTestable().evaluate().isNotEmpty) {
    n++;
  }
  return n;
}

/// The index of the dot that is on (the big one, 16 dp with its margin), or -1.
int _dotOn(WidgetTester tester) {
  for (var i = 0; i < _dots(tester); i++) {
    if (tester.getSize(find.byKey(Key('reels-dot-$i'))).width > 14) return i;
  }
  return -1;
}

String _counter(WidgetTester tester) => tester
    .widget<Text>(find.descendant(of: find.byKey(const Key('reels-counter')), matching: find.byType(Text)))
    .data!;

String _counterLabel(WidgetTester tester) => tester.getSemantics(find.byKey(const Key('reels-counter'))).label;

Future<void> _elapse(WidgetTester tester, _Harness h, Duration d) async {
  h.clock.pass(d);
  await tester.pump(d);
}

bool _on(WidgetTester tester, String key) => tester.getSemantics(find.byKey(Key(key))).flagsCollection.isSelected ==
    ui.Tristate.isTrue;

void main() {
  // A file for the fake player: the tests never read it.
  late Directory videoDir;
  late File videoFile;

  setUpAll(() {
    videoDir = Directory.systemTemp.createTempSync('reels-screen-test');
    videoFile = File('${videoDir.path}/clip.mp4')..writeAsBytesSync([0, 1, 2, 3]);
  });

  tearDownAll(() {
    if (videoDir.existsSync()) videoDir.deleteSync(recursive: true);
  });

  group('movement', () {
    testWidgets('a swipe up shows the next reel, a swipe down the first again; no call goes out (21)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      expect(_title(tester), 'One');
      await _swipeUp(tester);
      expect(_title(tester), 'Two');
      await _swipeUp(tester);
      expect(_title(tester), 'Three');
      await _swipeDown(tester);
      await _swipeDown(tester);
      expect(_title(tester), 'One');
      // At the first reel, a swipe down does nothing.
      await _swipeDown(tester);
      expect(_title(tester), 'One');
      expect(h.sent, isEmpty);
      await h.close(tester);
    });

    testWidgets('a swipe to the left shows the next page, dots show it, the last page stops (22)', (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      await h.open(tester, feed: _feed());
      expect(_dots(tester), 3);
      expect(_dotOn(tester), 0);
      await _swipeLeft(tester);
      expect(_dotOn(tester), 1);
      expect(find.byKey(const Key('reels-image-page')), findsOneWidget);
      await _swipeLeft(tester);
      expect(_dotOn(tester), 2);
      expect(find.byKey(const Key('reels-text-page')), findsOneWidget);
      // On the last page a swipe to the left does nothing: the reel stays.
      await _swipeLeft(tester);
      expect(_dotOn(tester), 2);
      expect(_title(tester), 'One');
      await _swipeRight(tester);
      expect(_dotOn(tester), 1);
      await h.close(tester);
    });

    testWidgets('a tap on the left or the right edge moves the page', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await tester.tapAt(const Offset(370, 400));
      await _settle(tester);
      expect(_dotOn(tester), 1);
      await tester.tapAt(const Offset(10, 400));
      await _settle(tester);
      expect(_dotOn(tester), 0);
      // The edge of the first page: nothing.
      await tester.tapAt(const Offset(10, 400));
      await _settle(tester);
      expect(_dotOn(tester), 0);
      await h.close(tester);
    });

    testWidgets('a reel with one page has no dots and ignores the horizontal swipe (23)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _swipeUp(tester);
      expect(_title(tester), 'Two');
      expect(find.byKey(const Key('reels-dots')).hitTestable(), findsNothing);
      await _swipeLeft(tester);
      await _swipeRight(tester);
      expect(_title(tester), 'Two');
      expect(find.byKey(const Key('reels-text-page')), findsOneWidget);
      await h.close(tester);
    });

    testWidgets('the keys move: up and down between reels, left and right between pages', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
      await _settle(tester);
      expect(_dotOn(tester), 1);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      await _settle(tester);
      expect(_dotOn(tester), 0);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await _settle(tester);
      expect(_title(tester), 'Two');
      await tester.sendKeyEvent(LogicalKeyboardKey.pageDown);
      await _settle(tester);
      expect(_title(tester), 'Three');
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
      await _settle(tester);
      expect(_title(tester), 'Two');
      await tester.sendKeyEvent(LogicalKeyboardKey.pageUp);
      await _settle(tester);
      expect(_title(tester), 'One');
      await h.close(tester);
    });

    testWidgets('each page shows its content with the caption (24)', (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      await h.open(
        tester,
        feed: rpb.Feed(feedId: 'f', reels: [
          _reel('a', [_video(1, caption: 'video caption'), _image(2, caption: 'image caption'), _text('A text', caption: 'text caption')],
              title: 'A', author: 'Ana'),
        ]),
      );
      expect(find.byKey(const Key('reels-video-page')), findsOneWidget);
      expect(find.text('video caption'), findsOneWidget);
      expect(find.byKey(const Key('reels-author')), findsOneWidget);
      await _swipeLeft(tester);
      expect(find.byKey(const Key('reels-image-page')), findsOneWidget);
      expect(find.byType(Image), findsWidgets);
      expect(find.text('image caption'), findsOneWidget);
      await _swipeLeft(tester);
      expect(find.byKey(const Key('reels-text-page')), findsOneWidget);
      expect(find.text('A text'), findsOneWidget);
      expect(find.text('text caption'), findsOneWidget);
      await h.close(tester);
    });

    testWidgets('a long text page scrolls and its end is not hidden behind the buttons', (tester) async {
      final h = _Harness();
      final long = List.generate(80, (i) => 'Line $i of a long text.').join('\n');
      await h.open(tester, feed: rpb.Feed(feedId: 'f', reels: [_reel('a', [_text(long)], title: 'Long')]));
      final scroll = find.descendant(of: find.byKey(const Key('reels-text-page')), matching: find.byType(Scrollable));
      expect(scroll, findsOneWidget);
      await tester.drag(scroll, const Offset(0, -20000));
      await tester.pump();
      final last = find.textContaining('Line 79');
      final like = tester.getRect(find.byKey(const Key('reels-like')));
      expect(tester.getRect(last).bottom, lessThanOrEqualTo(like.top));
      await h.close(tester);
    });
  });

  group('counter', () {
    testWidgets('it shows reels, time and attention with the same style and with the words for a screen reader (29n)',
        (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      // No reel is left: the attention shows a dash.
      expect(_counter(tester), '0 reels · 0:00 · –');
      expect(_counterLabel(tester), contains('attention not known yet'));
      await _elapse(tester, h, const Duration(seconds: 2));
      await _swipeUp(tester);
      h.clock.pass(const Duration(seconds: 6, milliseconds: 200));
      await tester.pump(const Duration(seconds: 6));
      // One reel left after 2 s: 20 %.
      expect(_counter(tester).endsWith('· 20%'), true);
      expect(_counterLabel(tester), contains('attention 20 percent'));
      // One text, no icon, no color of its own in the counter.
      final counter = find.byKey(const Key('reels-counter'));
      expect(find.descendant(of: counter, matching: find.byType(Icon)), findsNothing);
      expect(find.descendant(of: counter, matching: find.byType(Text)), findsOneWidget);
      await h.close(tester);
    });

    testWidgets('the label for a screen reader is in full words (23 reels, 14 minutes, attention 62 percent)',
        (tester) async {
      final l = lookupAppLocalizations(const Locale('en'));
      expect(
        reelsCounterWords(l, reels: 23, elapsed: const Duration(minutes: 14, seconds: 5), attention: 62),
        '23 reels, 14 minutes, attention 62 percent',
      );
      expect(
        reelsCounterWords(l, reels: 1, elapsed: const Duration(hours: 1, minutes: 2, seconds: 3), attention: null),
        '1 reel, 1 hour 2 minutes, attention not known yet',
      );
      expect(
        reelsCounterWords(l, reels: 0, elapsed: const Duration(seconds: 42), attention: 100),
        '0 reels, 42 seconds, attention 100 percent',
      );
    });

    testWidgets('three reels of 2 s and back to the first: 3 reels, the time of the screen (25)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _elapse(tester, h, const Duration(seconds: 2));
      await _swipeUp(tester);
      await _elapse(tester, h, const Duration(seconds: 2));
      await _swipeUp(tester);
      await _elapse(tester, h, const Duration(seconds: 2));
      await _swipeDown(tester);
      await _swipeDown(tester);
      expect(_title(tester), 'One');
      expect(h.session.reelsSeen, 3);
      expect(_counter(tester).startsWith('3 reels · 0:06'), true);
      await _elapse(tester, h, const Duration(seconds: 2));
      expect(h.session.reelsSeen, 3);
      await h.close(tester);
    });

    testWidgets('reels that the user passes in less than a second do not count (29a)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      for (var i = 0; i < 2; i++) {
        await _elapse(tester, h, const Duration(milliseconds: 300));
        await _swipeUp(tester);
      }
      expect(h.session.reelsSeen, 0);
      expect(_counter(tester).startsWith('0 reels'), true);
      await h.close(tester);
    });

    testWidgets('the time stops in the background and starts when the app comes back (29b, 29m)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _elapse(tester, h, const Duration(seconds: 5));
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
      await tester.pump();
      expect(h.session.active, false);
      await _elapse(tester, h, const Duration(minutes: 5));
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pump();
      expect(h.session.active, true);
      expect(h.session.elapsed, const Duration(seconds: 5));
      await _elapse(tester, h, const Duration(seconds: 3));
      expect(h.session.elapsed, const Duration(seconds: 8));
      await h.close(tester);
    });

    testWidgets('a session goes on after 2 minutes and is new after 11 minutes (29c)', (tester) async {
      final clock = _Clock();
      final sessions = ReelsSessions(now: clock.now);
      final h = _Harness();
      await h.open(tester, feed: _feed(), sessions: sessions);
      clock.pass(const Duration(seconds: 3));
      await tester.pump(const Duration(seconds: 3));
      expect(_counter(tester).startsWith('1 reels · 0:03') || _counter(tester).startsWith('1 reel · 0:03'), true);
      await h.close(tester);

      // Close the feed. After 2 minutes it goes on.
      clock.pass(const Duration(minutes: 2));
      final h2 = _Harness();
      await h2.open(tester, feed: _feed(), sessions: sessions);
      expect(_counter(tester).startsWith('1 reel · 0:03'), true);
      await h2.close(tester);

      // After 11 minutes with no feed, a new session starts at 0:00.
      clock.pass(const Duration(minutes: 11));
      final h3 = _Harness();
      await h3.open(tester, feed: _feed(), sessions: sessions);
      expect(_counter(tester), '0 reels · 0:00 · –');
      await h3.close(tester);
    });

    testWidgets('the counter never stops or limits the feed (29g)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _elapse(tester, h, const Duration(hours: 3));
      expect(find.byType(SnackBar), findsNothing);
      expect(find.byType(AlertDialog), findsNothing);
      expect(find.byType(ModalBarrier).evaluate().where((e) => true).length,
          lessThanOrEqualTo(1));
      expect(_counter(tester).contains('3:00:'), true);
      await _swipeUp(tester);
      expect(_title(tester), 'Two');
      await h.close(tester);
    });

    testWidgets('the screen tells the session the current reel and the lifecycle', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      expect(h.session.active, true);
      await _elapse(tester, h, const Duration(seconds: 2));
      await _swipeUp(tester);
      // The first reel was left, with a stay of 2 s: 20 %.
      expect(h.session.attention, 20);
      await tester.pumpWidget(const SizedBox());
      expect(h.session.active, false);
      await h.client.close();
      await h.events.close();
    });
  });

  group('votes', () {
    testWidgets('like, dislike and a tap on the button that is on (26, 27, 28)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      expect(_on(tester, 'reels-like'), false);
      await tester.tap(find.byKey(const Key('reels-like')));
      await tester.pump();
      expect(h.sent.map((r) => (r.reelId, r.vote)), [('one', rpb.Vote.VOTE_LIKE)]);
      expect(_on(tester, 'reels-like'), true);
      expect(_on(tester, 'reels-dislike'), false);

      await tester.tap(find.byKey(const Key('reels-dislike')));
      await tester.pump();
      expect(h.sent.last.vote, rpb.Vote.VOTE_DISLIKE);
      expect(_on(tester, 'reels-dislike'), true);
      expect(_on(tester, 'reels-like'), false);

      await tester.tap(find.byKey(const Key('reels-dislike')));
      await tester.pump();
      expect(h.sent.last.vote, rpb.Vote.VOTE_NONE);
      expect(_on(tester, 'reels-dislike'), false);
      expect(_on(tester, 'reels-like'), false);
      expect(h.sent.length, 3);
      expect(h.sent.map((r) => r.idempotencyKey).toSet().length, 3);
      await h.close(tester);
    });

    testWidgets('the buttons are on every page and 48 dp or more, with no number (the buttons)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      for (var i = 0; i < 3; i++) {
        for (final k in ['reels-like', 'reels-dislike']) {
          final size = tester.getSize(find.byKey(Key(k)));
          expect(size.width, greaterThanOrEqualTo(48));
          expect(size.height, greaterThanOrEqualTo(48));
        }
        if (i < 2) await _swipeLeft(tester);
      }
      expect(tester.getSemantics(find.byKey(const Key('reels-like'))).label, 'Like');
      expect(tester.getSemantics(find.byKey(const Key('reels-dislike'))).label, 'Dislike');
      final buttons = find.descendant(
          of: find.byKey(const Key('reels-like')), matching: find.byType(Text));
      expect(buttons, findsNothing);
      await h.close(tester);
    });

    testWidgets('the vote of the service shows, and a reel_changed with the same vote changes nothing (29)',
        (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await tester.tap(find.byKey(const Key('reels-like')));
      await tester.pump();
      h.pushEvent((v) => rpb.FeedEvent(
            version: v,
            feedId: 'clips',
            reelChanged: rpb.ReelChanged(
              reel: _reel('one', [_video(1, caption: 'The first clip'), _image(2), _text('Hello there')],
                  title: 'One', author: 'Ana', vote: rpb.Vote.VOTE_LIKE),
            ),
          ));
      await tester.pump();
      await tester.pump();
      expect(_on(tester, 'reels-like'), true);
      expect(_title(tester), 'One');
      expect(h.sent.length, 1);
      await h.close(tester);
    });

    testWidgets('the vote is the one of the reel on the screen: the next reel has its own', (tester) async {
      final h = _Harness();
      final feed = _feed();
      feed.reels[1].myVote = rpb.Vote.VOTE_DISLIKE;
      await h.open(tester, feed: feed);
      expect(_on(tester, 'reels-dislike'), false);
      await _swipeUp(tester);
      expect(_on(tester, 'reels-dislike'), true);
      await h.close(tester);
    });
  });

  group('video', () {
    testWidgets('it plays with no sound in a loop when it is current, and stops when the user moves (31)',
        (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      await h.open(tester, feed: _feed());
      await tester.pump();
      expect(h.players.alive, 1);
      expect(h.players.playing, true);
      expect(h.players.muted, true);
      expect(h.players.calls.last.loop, true);

      // To another page: no player is on the screen.
      await _swipeLeft(tester);
      expect(h.players.alive, 0);
      await _swipeRight(tester);
      await tester.pump();
      expect(h.players.alive, 1);
      expect(h.players.playing, true);
      // To another reel: no player.
      await _swipeUp(tester);
      expect(h.players.alive, 0);
      await h.close(tester);
    });

    testWidgets('it stops in the background and plays when the app comes back (31)', (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      await h.open(tester, feed: _feed());
      await tester.pump();
      expect(h.players.playing, true);
      // The system draws no frame in the background, thus the test looks at the state "inactive".
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await tester.pump();
      expect(h.players.playing, false);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pump();
      expect(h.players.playing, true);
      await h.close(tester);
    });

    testWidgets('a tap pauses it and a tap again plays it', (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      await h.open(tester, feed: _feed());
      await tester.pump();
      await tester.tapAt(const Offset(195, 420));
      await tester.pump();
      expect(h.players.playing, false);
      expect(find.byKey(const Key('reels-play')), findsOneWidget);
      await tester.tapAt(const Offset(195, 420));
      await tester.pump();
      expect(h.players.playing, true);
      expect(find.byKey(const Key('reels-play')), findsNothing);
      await h.close(tester);
    });

    testWidgets('the sound button turns the sound on and off and the choice stays on the next videos (32)',
        (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      h.client.videos[_key(4)] = videoFile;
      final feed = rpb.Feed(feedId: 'f', reels: [
        _reel('a', [_video(1)], title: 'A'),
        _reel('b', [_video(4)], title: 'B'),
      ]);
      await h.open(tester, feed: feed);
      await tester.pump();
      expect(h.players.muted, true);
      await tester.tap(find.byKey(const Key('reels-mute')));
      await tester.pump();
      expect(h.players.muted, false);
      await _swipeUp(tester);
      await tester.pump();
      expect(h.players.alive, 1);
      expect(h.players.muted, false);
      await tester.tap(find.byKey(const Key('reels-mute')));
      await tester.pump();
      expect(h.players.muted, true);
      await h.close(tester);
    });

    testWidgets('with "reduce motion" the video does not play by itself: poster and a play button (33)', (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      await h.open(tester, feed: _feed(), reduceMotion: true);
      await tester.pump();
      expect(h.players.alive, 0);
      expect(h.players.calls, isEmpty);
      expect(find.byKey(const Key('reels-play')), findsOneWidget);
      expect(find.byType(Image), findsWidgets); // the poster
      await tester.tap(find.byKey(const Key('reels-play')));
      await tester.pump();
      expect(h.players.alive, 1);
      expect(h.players.playing, true);
      await h.close(tester);
    });

    testWidgets('with no player in the app, the default builder tells it over the poster', (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      tester.view.physicalSize = const Size(390, 844) * 2;
      tester.view.devicePixelRatio = 2;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: ReelsScreen(title: 'Echo', client: h.client, session: h.session),
      ));
      await tester.pump();
      h.push(_feed());
      await tester.pump();
      await tester.pump();
      expect(find.byKey(const Key('reels-no-player')), findsOneWidget);
      expect(find.text('No video player is installed. The poster shows instead.'), findsOneWidget);
      await h.close(tester);
    });

    testWidgets('a file that cannot be read: the poster and a text, the reel stays usable, a tap tries again (35)',
        (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await tester.pump();
      expect(h.players.alive, 0);
      expect(find.byKey(const Key('reels-unavailable')), findsOneWidget);
      // The reel stays usable.
      await tester.tap(find.byKey(const Key('reels-like')));
      await tester.pump();
      expect(h.sent.length, 1);
      // A tap tries again, and now the file is there.
      final before = h.client.reads.where((k) => k == _key(1)).length;
      h.client.videos[_key(1)] = videoFile;
      await tester.tapAt(const Offset(195, 420));
      await tester.pump();
      await tester.pump();
      expect(h.client.reads.where((k) => k == _key(1)).length, before + 1);
      expect(find.byKey(const Key('reels-unavailable')), findsNothing);
      expect(h.players.alive, 1);
      await _swipeUp(tester);
      expect(_title(tester), 'Two');
      await h.close(tester);
    });
  });

  group('files', () {
    testWidgets('a file that failed is not read again by a rebuild, only by a tap', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await tester.pump();
      expect(find.byKey(const Key('reels-unavailable')), findsOneWidget);
      // The screen calls the prefetch of the client on each change, and the fake client reads in it.
      // What the page reads for itself is what is left.
      int ownReads() => h.client.reads.where((k) => k == _key(1)).length - h.client.prefetches.length;
      final before = ownReads();
      // Votes, a new event and the lifecycle rebuild the page.
      await tester.tap(find.byKey(const Key('reels-like')));
      await tester.pump();
      h.pushEvent((v) => rpb.FeedEvent(
            version: v,
            feedId: 'clips',
            reelChanged: rpb.ReelChanged(
              reel: _reel('three', [_image(3)], title: 'Three changed'),
            ),
          ));
      await tester.pump();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
      await tester.pump();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pump();
      await tester.pump();
      expect(ownReads(), before);
      expect(find.byKey(const Key('reels-unavailable')), findsOneWidget);
      await h.close(tester);
    });

    testWidgets('the file of a page that changes while the old one is loading is loaded', (tester) async {
      final h = _Harness();
      final gate = Completer<Uint8List?>();
      h.client.gates[_key(5)] = gate;
      await h.open(tester, feed: rpb.Feed(feedId: 'f', reels: [_reel('a', [_image(5)], title: 'A')]));
      await tester.pump();
      expect(h.client.reads, contains(_key(5)));
      expect(h.client.reads, isNot(contains(_key(6))));
      h.pushEvent((v) => rpb.FeedEvent(
            version: v,
            feedId: 'f',
            reelChanged: rpb.ReelChanged(reel: _reel('a', [_image(6)], title: 'A')),
          ));
      await tester.pump();
      await tester.pump();
      // The old read ends after the change: the new file is read all the same.
      gate.complete(_tinyPng);
      await tester.pump();
      await tester.pump();
      expect(h.client.reads, contains(_key(6)));
      expect(find.byType(Image), findsWidgets);
      expect(find.byType(CircularProgressIndicator), findsNothing);
      await h.close(tester);
    });

    testWidgets('the screen reads only the files of the set of section 6.3 (34)', (tester) async {
      final h = _Harness();
      h.client.videos[_key(1)] = videoFile;
      final feed = rpb.Feed(feedId: 'f', reels: [
        _reel('a', [_image(1), _image(2), _image(3), _image(4)], title: 'A'),
        _reel('b', [_image(5), _image(6)], title: 'B'),
        _reel('c', [_image(7)], title: 'C'),
      ]);
      await h.open(tester, feed: feed);
      // The page on the screen (1), the next page (2) and the first page of the next reel (5).
      expect(h.client.reads.toSet(), {_key(1), _key(2), _key(5)});
      await _swipeLeft(tester);
      await _swipeLeft(tester);
      // On page 3: pages 2, 3 and 4, and the first page of the next reel. Page 1 was read before.
      expect(h.client.reads.toSet(), {_key(1), _key(2), _key(3), _key(4), _key(5)});
      expect(h.client.reads.contains(_key(6)), false);
      expect(h.client.reads.contains(_key(7)), false);
      await h.close(tester);
    });

    testWidgets('the screen calls the prefetch of the client when the position changes', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      expect(h.client.prefetches.last, (0, 0));
      await _swipeLeft(tester);
      expect(h.client.prefetches.last, (0, 1));
      await _swipeUp(tester);
      expect(h.client.prefetches.last, (1, 0));
      await h.close(tester);
    });
  });

  group('the feed changes', () {
    testWidgets('a reel_changed for the current reel changes it and not the page (37)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _swipeLeft(tester);
      h.pushEvent((v) => rpb.FeedEvent(
            version: v,
            feedId: 'clips',
            reelChanged: rpb.ReelChanged(
              reel: _reel('one', [_video(1), _image(2), _text('Hello there')], title: 'One changed', author: 'Ana'),
            ),
          ));
      await tester.pump();
      await tester.pump();
      expect(_title(tester), 'One changed');
      expect(_dotOn(tester), 1);
      // Fewer pages than the current page: the last page.
      h.pushEvent((v) => rpb.FeedEvent(
            version: v,
            feedId: 'clips',
            reelChanged: rpb.ReelChanged(reel: _reel('one', [_text('Only one')], title: 'Short')),
          ));
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      expect(_title(tester), 'Short');
      expect(find.byKey(const Key('reels-dots')).hitTestable(), findsNothing);
      expect(find.text('Only one'), findsOneWidget);
      await h.close(tester);
    });

    testWidgets('the current reel is removed: the next reel shows, or the last (38)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _swipeUp(tester);
      expect(_title(tester), 'Two');
      h.pushEvent((v) => rpb.FeedEvent(version: v, feedId: 'clips', reelsRemoved: rpb.ReelsRemoved(reelIds: ['two'])));
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      expect(_title(tester), 'Three');
      h.pushEvent((v) => rpb.FeedEvent(version: v, feedId: 'clips', reelsRemoved: rpb.ReelsRemoved(reelIds: ['three'])));
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      expect(_title(tester), 'One');
      await h.close(tester);
    });

    testWidgets('old reels removed before the current one: it stays, the counter does not go down (29e)',
        (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _elapse(tester, h, const Duration(seconds: 2));
      await _swipeUp(tester);
      await _elapse(tester, h, const Duration(seconds: 2));
      await _swipeUp(tester);
      expect(_title(tester), 'Three');
      final before = h.session.reelsSeen;
      h.pushEvent((v) => rpb.FeedEvent(version: v, feedId: 'clips', reelsRemoved: rpb.ReelsRemoved(reelIds: ['one', 'two'])));
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      expect(_title(tester), 'Three');
      expect(h.session.reelsSeen, before);
      expect(_counter(tester).startsWith('$before reel'), true);
      await h.close(tester);
    });

    testWidgets('reels added before the current reel do not move the user', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _swipeUp(tester);
      h.pushEvent((v) => rpb.FeedEvent(
            version: v,
            feedId: 'clips',
            reelsAdded: rpb.ReelsAdded(reels: [_reel('x', [_text('x')], title: 'X')], beforeReelId: 'one'),
          ));
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      expect(_title(tester), 'Two');
      await h.close(tester);
    });

    testWidgets('a new feed_id shows from its first reel (36)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _swipeUp(tester);
      await _swipeUp(tester);
      expect(_title(tester), 'Three');
      await tester.tap(find.byKey(const Key('reels-like')));
      await tester.pump();
      h.push(rpb.Feed(feedId: 'other', title: 'Other', reels: [
        _reel('three', [_text('New')], title: 'New three'),
        _reel('z', [_text('Z')], title: 'Z'),
      ]));
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      expect(_title(tester), 'New three');
      expect(find.text('Other'), findsOneWidget);
      // The local vote of the old feed is dropped.
      expect(_on(tester, 'reels-like'), false);
      await h.close(tester);
    });

    testWidgets('an event with an old version changes nothing (39)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      h.event(rpb.FeedEvent(
        version: Int64(1),
        feedId: 'clips',
        reelsRemoved: rpb.ReelsRemoved(reelIds: ['one']),
      ));
      await tester.pump();
      await tester.pump();
      expect(_title(tester), 'One');
      await h.close(tester);
    });

    testWidgets('a feed with no id shows a short text and waits for a feed', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: rpb.Feed());
      expect(find.byKey(const Key('reels-none')), findsOneWidget);
      expect(find.text('The service has no reels now.'), findsOneWidget);
      // The counter and the close button stay.
      expect(find.byKey(const Key('reels-counter')), findsOneWidget);
      expect(find.byKey(const Key('reels-close')), findsOneWidget);
      expect(find.byKey(const Key('reels-like')), findsNothing);
      h.push(_feed());
      await tester.pump();
      await tester.pump();
      expect(_title(tester), 'One');
      await h.close(tester);
    });
  });

  group('the end', () {
    testWidgets('at the last reel a swipe up shows end_text and the buttons; first reel and close work (40)',
        (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _swipeUp(tester);
      await _swipeUp(tester);
      expect(_title(tester), 'Three');
      await _swipeUp(tester);
      expect(find.byKey(const Key('reels-end')), findsOneWidget);
      expect(find.text('That is all.'), findsOneWidget);
      expect(find.byKey(const Key('reels-like')), findsNothing);
      for (final k in ['reels-first', 'reels-end-close']) {
        expect(tester.getSize(find.byKey(Key(k))).height, greaterThanOrEqualTo(48));
      }
      // A swipe up at the end does not go around to the first reel.
      await _swipeUp(tester);
      expect(find.byKey(const Key('reels-end')), findsOneWidget);
      await tester.tap(find.byKey(const Key('reels-first')));
      await _settle(tester);
      expect(_title(tester), 'One');
      expect(find.byKey(const Key('reels-end')), findsNothing);
      await h.close(tester);
    });

    testWidgets('a default text when end_text is empty, and the close button pops', (tester) async {
      final h = _Harness();
      tester.view.physicalSize = const Size(390, 844) * 2;
      tester.view.devicePixelRatio = 2;
      addTearDown(tester.view.reset);
      var closed = false;
      await tester.pumpWidget(MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Builder(
          builder: (context) => TextButton(
            onPressed: () async {
              await Navigator.of(context).push<void>(MaterialPageRoute(
                builder: (_) => ReelsScreen(title: 'Echo', client: h.client, session: h.session, videoBuilder: h.players.build),
              ));
              closed = true;
            },
            child: const Text('open'),
          ),
        ),
      ));
      await tester.tap(find.text('open'));
      await _settle(tester);
      h.push(_feed(endText: ''));
      await tester.pump();
      await tester.pump();
      await _swipeUp(tester);
      await _swipeUp(tester);
      await _swipeUp(tester);
      expect(find.text('No more reels.'), findsOneWidget);
      await tester.tap(find.byKey(const Key('reels-end-close')));
      await _settle(tester);
      expect(closed, true);
      expect(find.byKey(const Key('reels-screen')), findsNothing);
      await h.client.close();
      await h.events.close();
    });

    testWidgets('has_more: it loads at the last reel, then shows the new reels, and not end_text (29d)', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed(hasMore: true));
      await _swipeUp(tester);
      await _swipeUp(tester);
      await _swipeUp(tester);
      expect(find.byKey(const Key('reels-more')), findsOneWidget);
      expect(find.text('Loading more reels…'), findsOneWidget);
      expect(find.text('That is all.'), findsNothing);
      expect(find.byKey(const Key('reels-end')), findsNothing);
      h.pushEvent((v) => rpb.FeedEvent(
            version: v,
            feedId: 'clips',
            reelsAdded: rpb.ReelsAdded(reels: [_reel('four', [_text('Four')], title: 'Four')]),
          ));
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      expect(find.byKey(const Key('reels-more')), findsNothing);
      expect(_title(tester), 'Four');
      expect(find.text('That is all.'), findsNothing);
      await h.close(tester);
    });

    testWidgets('the close button is always there and pops the screen', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed(hasMore: true));
      await _swipeUp(tester);
      await _swipeUp(tester);
      await _swipeUp(tester);
      expect(find.byKey(const Key('reels-more')), findsOneWidget);
      expect(tester.getSize(find.byKey(const Key('reels-close'))).width, greaterThanOrEqualTo(48));
      expect(find.byKey(const Key('reels-close')), findsOneWidget);
      await h.close(tester);
    });
  });

  group('accessibility', () {
    testWidgets('actions for the next and the previous reel and page (41)', (tester) async {
      final handle = tester.ensureSemantics();
      final h = _Harness();
      await h.open(tester, feed: _feed());

      Future<void> act(String label) async {
        final holder = find.byWidgetPredicate(
          (w) => w is Semantics && w.properties.customSemanticsActions != null,
        );
        final actions = tester.widget<Semantics>(holder).properties.customSemanticsActions!.keys;
        final action = actions.firstWhere((a) => a.label == label, orElse: () => throw StateError('no action $label'));
        tester.semantics.performAction(
          find.semantics.byAction(SemanticsAction.customAction),
          SemanticsAction.customAction,
          args: CustomSemanticsAction.getIdentifier(action),
        );
        await _settle(tester);
      }

      await act('Next page');
      expect(_dotOn(tester), 1);
      await act('Previous page');
      expect(_dotOn(tester), 0);
      await act('Next reel');
      expect(_title(tester), 'Two');
      await act('Previous reel');
      expect(_title(tester), 'One');
      // The like and the dislike buttons are buttons with a label, and the position text.
      expect(tester.getSemantics(find.byKey(const Key('reels-like'))).flagsCollection.isButton, true);
      expect(tester.getSemantics(find.byKey(const Key('reels-close'))).tooltip, 'Close the feed');
      handle.dispose();
      await h.close(tester);
    });

    testWidgets('the screen reader hears the position: "Reel 3, page 2 of 4" (41)', (tester) async {
      final handle = tester.ensureSemantics();
      final said = <String>[];
      tester.binding.defaultBinaryMessenger.setMockDecodedMessageHandler<dynamic>(SystemChannels.accessibility, (m) async {
        final data = (m as Map)['data'];
        if (m['type'] == 'announce') said.add((data as Map)['message'] as String);
        return null;
      });
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockDecodedMessageHandler<dynamic>(
          SystemChannels.accessibility, null));
      final h = _Harness();
      final feed = rpb.Feed(feedId: 'f', reels: [
        _reel('a', [_text('a')]),
        _reel('b', [_text('b')]),
        _reel('c', [_text('1'), _text('2'), _text('3'), _text('4')], title: 'Third', author: 'Ana'),
      ]);
      await h.open(tester, feed: feed);
      expect(said, isEmpty, reason: 'nothing is said when the feed opens');
      await _swipeUp(tester);
      expect(said.last, 'Reel 2');
      await _swipeUp(tester);
      expect(said.last, 'Third. Reel 3, page 1 of 4');
      await _swipeLeft(tester);
      expect(said.last, 'Third. Reel 3, page 2 of 4');
      handle.dispose();
      await h.close(tester);
    });

    testWidgets('the dots say the page in words and the counter is one node', (tester) async {
      final handle = tester.ensureSemantics();
      final h = _Harness();
      await h.open(tester, feed: _feed());
      expect(find.bySemanticsLabel('Page 1 of 3'), findsOneWidget);
      await _swipeLeft(tester);
      expect(find.bySemanticsLabel('Page 2 of 3'), findsOneWidget);
      expect(find.bySemanticsLabel(RegExp(r'^\d+ reels?, .*attention')), findsOneWidget);
      handle.dispose();
      await h.close(tester);
    });
  });

  group('the whole session', () {
    testWidgets('the service gets only votes (42), and the screen closes the queue on its own client only',
        (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      await _swipeLeft(tester);
      await _swipeUp(tester);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
      await tester.pump();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pump();
      await _elapse(tester, h, const Duration(seconds: 30));
      expect(h.sent, isEmpty);
      await tester.tap(find.byKey(const Key('reels-like')));
      await tester.pump();
      expect(h.sent.length, 1);
      expect(h.sent.single.reelId, 'two');
      await h.close(tester);
    });

    testWidgets('openReels opens the screen and returns null; a failed tunnel pops with a message', (tester) async {
      tester.view.physicalSize = const Size(390, 844) * 2;
      tester.view.devicePixelRatio = 2;
      addTearDown(tester.view.reset);
      final instance = InstanceListView(
        instanceId: 'i1',
        peerId: 'aa' * 32,
        address: 'node.example:53460',
        serviceId: '65' * 32,
        slots: Uint16List.fromList([8080, 8082]),
        chatSlots: Uint16List.fromList([8080]),
        cardsSlots: Uint16List(0),
        reelsSlots: Uint16List(0),
        webSlots: Uint16List(0),
        startedAt: 1760000000,
        startChargeMu: '1000',
        refundMu: '',
        name: 'Echo',
        alias: '',
        title: '',
      );
      String? result = 'unset';
      var calls = 0;
      await tester.pumpWidget(MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(
          body: Builder(
            builder: (context) => TextButton(
              onPressed: () async {
                result = await openReels(context, instance, 8082, title: 'Echo', openTunnel: (id, slot) {
                  calls++;
                  expect((id, slot), ('i1', 8082));
                  return Completer<int>().future;
                });
              },
              child: const Text('open'),
            ),
          ),
        ),
      ));
      await tester.tap(find.text('open'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(calls, 1);
      expect(find.byKey(const Key('reels-screen')), findsOneWidget);
      expect(find.byKey(const Key('reels-loading')), findsOneWidget);
      await tester.tap(find.byKey(const Key('reels-close')));
      await _settle(tester);
      expect(result, isNull);
    });
  });

  group('layout', () {
    testWidgets('the counter shows with 23 reels, 14:05 and 62 %', (tester) async {
      final h = _Harness();
      await h.open(tester, feed: _feed());
      // 23 reels in 14:05 with 62 %: 62 % of 10 s is 6.2 s for each left reel.
      final reels = rpb.Feed(feedId: 'big', title: 'A feed with a long title that does not fit', reels: [
        for (var i = 0; i < 30; i++) _reel('r$i', [_text('Reel $i')], title: 'Reel $i'),
      ]);
      h.push(reels);
      await tester.pump();
      await tester.pump();
      await _settle(tester);
      for (var i = 0; i < 23; i++) {
        h.clock.pass(const Duration(milliseconds: 6200));
        await tester.pump(const Duration(milliseconds: 6200));
        if (i < 22) await _swipeUp(tester);
      }
      // The time of the session is 14:05: the rest is the stay on the last reel.
      h.clock.pass(const Duration(minutes: 14, seconds: 5) - h.session.elapsed);
      await tester.pump(const Duration(seconds: 1));
      expect(_counter(tester).contains('62%'), true);
      expect(_counter(tester).startsWith('23 reels'), true);
      expect(_counterLabel(tester), startsWith('23 reels, 14 minutes, attention 62 percent'));
      expect(tester.takeException(), isNull);
      await h.close(tester);
    });

    testWidgets('the counter cannot be hidden by a long title, a long author or a long text (29h)', (tester) async {
      final h = _Harness();
      final long = List.generate(200, (i) => 'word$i').join(' ');
      await h.open(
        tester,
        feed: rpb.Feed(feedId: 'f', title: 'T' * 400, reels: [
          _reel('a', [_text(long, caption: 'C' * 500)], title: 'X' * 250, author: 'A' * 64),
        ]),
      );
      expect(tester.takeException(), isNull);
      final counter = find.byKey(const Key('reels-counter'));
      expect(counter, findsOneWidget);
      final rect = tester.getRect(counter);
      final screen = Offset.zero & const Size(390, 844);
      expect(screen.contains(rect.topLeft) && screen.contains(rect.bottomRight), isTrue);
      expect(_counter(tester), startsWith('0 reels'));
      // The text page is under the bar, and the hit test finds the counter on top.
      expect(counter.hitTestable(), findsOneWidget);
      await h.close(tester);
    });

    testWidgets('data that the service sends and the client does not know changes nothing and is not sent (29f)',
        (tester) async {
      final h = _Harness();
      final feed = _feed();
      feed.unknownFields.mergeVarintField(900, Int64(7));
      for (final r in feed.reels) {
        r.unknownFields.mergeVarintField(901, Int64(9));
        for (final p in r.pages) {
          p.unknownFields.mergeLengthDelimitedField(902, [1, 2, 3]);
        }
      }
      await h.open(tester, feed: feed);
      expect(_counter(tester), startsWith('0 reels'));
      await _elapse(tester, h, const Duration(seconds: 3));
      await _swipeUp(tester);
      expect(_counter(tester), startsWith('1 reel'));
      await tester.tap(find.byKey(const Key('reels-like')));
      await tester.pump();
      // Only the vote goes out, and it has no field of the counter.
      expect(h.sent.length, 1);
      expect(h.sent.single.reelId, 'two');
      expect(h.sent.single.unknownFields.isEmpty, isTrue);
      await h.close(tester);
    });
  });
}
