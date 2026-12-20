import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:argus_wallet/celaut/chat/gen/chat.pbgrpc.dart' as pb;
import 'package:argus_wallet/celaut/chat/gen/reels.pbgrpc.dart';
import 'package:argus_wallet/celaut/reels_client.dart';
import 'package:fixnum/fixnum.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:grpc/grpc.dart';

import 'support/fake_chat_service.dart' show TcpProxy;
import 'support/fake_reels_service.dart';

/// Wait until [ok] is true, or fail after [limit].
Future<void> until(bool Function() ok, {Duration limit = const Duration(seconds: 10)}) async {
  final end = DateTime.now().add(limit);
  while (!ok()) {
    if (DateTime.now().isAfter(end)) fail('timed out');
    await Future<void>.delayed(const Duration(milliseconds: 20));
  }
}

void main() {
  late FakeReelsService svc;
  late TcpProxy proxy;
  late ReelsClient client;
  late Directory tmp;
  late Directory videos;
  const fast = [Duration(milliseconds: 50), Duration(milliseconds: 100)];

  ReelsClient make(int port, {List<Duration> waits = fast}) {
    var n = 0;
    return ReelsClient(port: port, waits: waits, newKey: () => 'k${++n}', videoDirectory: () async => videos);
  }

  setUp(() async {
    svc = FakeReelsService();
    proxy = TcpProxy(await svc.start());
    await proxy.start();
    tmp = Directory.systemTemp.createTempSync('reels-test');
    videos = Directory('${tmp.path}/videos');
    client = make(proxy.port);
  });

  tearDown(() async {
    await client.close();
    await proxy.stop();
    await svc.stop();
    if (tmp.existsSync()) tmp.deleteSync(recursive: true);
  });

  ReelData reelOf(String id) => client.feed.reels.firstWhere((r) => r.id == id);

  Future<void> load() async {
    client.start();
    await until(() => client.loaded);
  }

  group('Watch', () {
    test('the first event is the whole feed, with its pages and has_more', () async {
      svc.replace(svc.sampleFeed(hasMore: true));
      await load();
      expect(client.feed.id, 'clips');
      expect(client.feed.title, 'Clips');
      expect(client.feed.endText, 'That is all.');
      expect(client.feed.hasMore, isTrue);
      expect(client.feed.reels.map((r) => r.id), ['one', 'two', 'three']);
      final one = reelOf('one');
      expect(one.title, 'One');
      expect(one.author, 'Ana');
      expect(one.pages.map((p) => p.kind), [ReelPageKind.image, ReelPageKind.video, ReelPageKind.text]);
      expect(one.pages[0].caption, 'first');
      expect(one.pages[1].poster, isNotNull);
      expect(one.pages[1].durationMs, 3000);
      expect(one.pages[2].text, 'Hello');
      expect(client.version, 2);
      expect(client.watching, isTrue);
    });

    test('has_more is false when the service does not set it', () async {
      await load();
      expect(client.feed.hasMore, isFalse);
    });

    test('each kind of event changes the feed, in order', () async {
      await load();
      svc.add([svc.reel('four', [svc.textPage('Four')])], before: 'two');
      await until(() => client.feed.reels.length == 4);
      expect(client.feed.reels.map((r) => r.id), ['one', 'four', 'two', 'three']);

      // A before_reel_id that is not in the feed: at the end. A reel that is in the feed: ignored.
      svc.add([svc.reel('five', [svc.textPage('Five')]), svc.reel('one', [svc.textPage('Again')])], before: 'nope');
      await until(() => client.feed.reels.length == 5);
      expect(client.feed.reels.map((r) => r.id), ['one', 'four', 'two', 'three', 'five']);
      expect(reelOf('one').pages.first.kind, ReelPageKind.image);

      svc.move('five', before: 'one');
      await until(() => client.feed.reels.first.id == 'five');
      expect(client.feed.reels.map((r) => r.id), ['five', 'one', 'four', 'two', 'three']);

      svc.move('five');
      await until(() => client.feed.reels.first.id == 'one');
      expect(client.feed.reels.map((r) => r.id), ['one', 'four', 'two', 'three', 'five']);

      svc.remove(['four', 'ghost']);
      await until(() => client.feed.reels.length == 4);
      expect(client.feed.reels.map((r) => r.id), ['one', 'two', 'three', 'five']);

      svc.change(svc.reel('two', [svc.textPage('New text')], title: 'Two again'));
      await until(() => reelOf('two').title == 'Two again');
      expect(reelOf('two').pages.single.text, 'New text');

      // A reel that is not in the feed: the event is ignored.
      final v = client.version;
      svc.change(svc.reel('ghost', [svc.textPage('Boo')]));
      await until(() => client.version > v);
      expect(client.feed.reels.map((r) => r.id), ['one', 'two', 'three', 'five']);

      svc.replace(svc.sampleFeed()..reels.removeLast());
      await until(() => client.feed.reels.length == 2);
      expect(client.feed.reels.map((r) => r.id), ['one', 'two']);
    });

    test('an old version, and an event for another feed, change nothing', () async {
      await load();
      final v = client.version;
      svc.raw(FeedEvent(version: Int64(1), feedId: 'clips', reelsRemoved: ReelsRemoved(reelIds: ['one'])));
      svc.raw(FeedEvent(version: Int64(v), feedId: 'clips', reelsRemoved: ReelsRemoved(reelIds: ['one'])));
      svc.raw(FeedEvent(version: Int64(v + 5), feedId: 'other', reelsRemoved: ReelsRemoved(reelIds: ['two'])));
      svc.raw(FeedEvent(
        version: Int64(v + 6),
        feedId: 'other',
        reelChanged: ReelChanged(reel: svc.reel('three', [svc.textPage('x')])),
      ));
      svc.raw(FeedEvent(version: Int64(v + 7), feedId: 'clips', reelsRemoved: ReelsRemoved(reelIds: ['three'])));
      await until(() => client.version == v + 7, limit: const Duration(seconds: 3));
      expect(client.feed.reels.map((r) => r.id), ['one', 'two']);
      // The next event of the feed still applies: the old ones did not move the version back.
      svc.version = v + 7;
      svc.remove(['two']);
      await until(() => client.feed.reels.length == 1);
    });

    test('a new feed_id replaces the feed and drops the local votes', () async {
      await load();
      client.vote(reelOf('one'), Vote.VOTE_LIKE);
      await until(() => client.pending == 0);
      expect(client.voteOf(reelOf('one')), Vote.VOTE_LIKE);
      svc.replace(svc.sampleFeed(id: 'week-2'));
      await until(() => client.feed.id == 'week-2');
      expect(client.voteOf(reelOf('one')), Vote.VOTE_NONE);
    });

    test('a feed with a bad feed_id is no feed', () async {
      svc.replace(svc.sampleFeed(id: 'bad id!'));
      await load();
      expect(client.feed.id, '');
      expect(client.feed.reels, isEmpty);
    });

    test('a reel or a page that breaks the rules is dropped, the others stay', () async {
      final f = svc.sampleFeed();
      f.reels.addAll([
        svc.reel('bad id', [svc.textPage('x')]),
        svc.reel('', [svc.textPage('x')]),
        svc.reel('nopages', []),
        svc.reel('nonevalid', [
          svc.imagePage(32, mime: 'image/gif'),
          ReelPage(),
          svc.textPage('   '),
          ReelPage(video: VideoContent()),
          svc.imagePage(32, seed: 7)..image.file.sizeBytes = Int64(0),
          svc.imagePage(32, seed: 8)..image.file.hashes.first.value = Uint8List(31),
          svc.videoPage(32, ref: svc.file(32, mime: 'image/png')),
          svc.videoPage(32, ref: svc.file(32, seed: 9, mime: 'video/mp4', size: 33 * 1024 * 1024)),
        ]),
        svc.reel('mixed', [svc.imagePage(32, mime: 'image/gif'), svc.textPage('kept'), ReelPage()]),
        svc.reel('three', [svc.textPage('same id again')]),
      ]);
      svc.replace(f);
      await load();
      expect(client.feed.reels.map((r) => r.id), ['one', 'two', 'three', 'mixed']);
      expect(reelOf('mixed').pages.map((p) => p.text), ['kept']);
      expect(reelOf('three').pages.single.kind, ReelPageKind.image);

      // The same rules for a reel that comes in an event.
      svc.add([
        svc.reel('bad id', [svc.textPage('x')]),
        svc.reel('empty', [ReelPage()]),
        svc.reel('good', [svc.textPage('g')]),
      ]);
      await until(() => client.feed.reels.any((r) => r.id == 'good'));
      expect(client.feed.reels.map((r) => r.id), ['one', 'two', 'three', 'mixed', 'good']);
      final v = client.version;
      svc.change(svc.reel('two', [ReelPage()]));
      await until(() => client.version > v);
      expect(reelOf('two').pages.single.text, 'Only text');
    });

    test('limits: 200 reels and 10 pages', () async {
      final f = svc.sampleFeed();
      f.reels.clear();
      for (var i = 0; i < 250; i++) {
        f.reels.add(svc.reel('r$i', [svc.textPage('t$i')]));
      }
      f.reels.first.pages
        ..clear()
        ..addAll([for (var i = 0; i < 12; i++) svc.textPage('p$i')]);
      svc.replace(f);
      await load();
      expect(client.feed.reels, hasLength(200));
      expect(client.feed.reels.last.id, 'r199');
      expect(client.feed.reels.first.pages.map((p) => p.text), [for (var i = 0; i < 10; i++) 'p$i']);

      svc.add([svc.reel('extra', [svc.textPage('x')])]);
      await until(() => client.version > 2);
      expect(client.feed.reels, hasLength(200));
    });
  });

  group('votes', () {
    test('a tap on a button that is off votes, at once, and the service gets one SendVote', () async {
      await load();
      final one = reelOf('one');
      expect(client.vote(one, Vote.VOTE_LIKE), Vote.VOTE_LIKE);
      expect(client.voteOf(one), Vote.VOTE_LIKE);
      await until(() => svc.taken.length == 1);
      expect(svc.taken.single.reelId, 'one');
      expect(svc.taken.single.feedId, 'clips');
      expect(svc.taken.single.vote, Vote.VOTE_LIKE);
      expect(svc.taken.single.idempotencyKey, 'k1');
      expect(svc.taken.single.votedAt.toInt(), greaterThan(0));
      expect(svc.votes, {'one': Vote.VOTE_LIKE});
    });

    test('a tap on the other button replaces the vote, a tap on the one that is on takes it away', () async {
      await load();
      final one = reelOf('one');
      client.vote(one, Vote.VOTE_LIKE);
      expect(client.vote(one, Vote.VOTE_DISLIKE), Vote.VOTE_DISLIKE);
      expect(client.voteOf(one), Vote.VOTE_DISLIKE);
      expect(client.vote(one, Vote.VOTE_DISLIKE), Vote.VOTE_NONE);
      expect(client.voteOf(one), Vote.VOTE_NONE);
      await until(() => client.pending == 0 && svc.taken.isNotEmpty && svc.taken.last.vote == Vote.VOTE_NONE);
      expect(svc.votes['one'], Vote.VOTE_NONE);
      // A tap on VOTE_NONE is not a button: it changes nothing.
      expect(client.vote(one, Vote.VOTE_NONE), Vote.VOTE_NONE);
    });

    test('a vote that was not sent is replaced by the next vote of the reel', () async {
      await load();
      svc.hold = Completer<void>();
      final one = reelOf('one');
      client.vote(one, Vote.VOTE_LIKE); // on its way, held by the service
      await until(() => svc.received.length == 1);
      client.vote(reelOf('two'), Vote.VOTE_LIKE);
      client.vote(one, Vote.VOTE_DISLIKE);
      client.vote(one, Vote.VOTE_DISLIKE); // off
      client.vote(one, Vote.VOTE_LIKE);
      // The first one stays (it may be sent), 'two' stays, one vote of 'one' is left.
      expect(client.pending, 3);
      expect(client.voteOf(one), Vote.VOTE_LIKE);
      svc.hold!.complete();
      await until(() => client.pending == 0);
      expect([for (final r in svc.taken) '${r.reelId}:${r.vote.name}'],
          ['one:VOTE_LIKE', 'two:VOTE_LIKE', 'one:VOTE_LIKE']);
      expect([for (final r in svc.taken) r.idempotencyKey], ['k1', 'k2', 'k5']);
    });

    test('the local vote is dropped after the service took it and a later event for the reel arrives', () async {
      await load();
      final one = reelOf('one');
      client.vote(one, Vote.VOTE_LIKE);
      await until(() => client.pending == 0);
      // The service took it, and has said nothing more: the user still sees the local vote.
      expect(client.voteOf(one), Vote.VOTE_LIKE);
      // An event for another reel does not drop it.
      svc.change(svc.reel('two', [svc.textPage('Only text')], vote: Vote.VOTE_DISLIKE));
      await until(() => reelOf('two').myVote == Vote.VOTE_DISLIKE);
      expect(client.voteOf(one), Vote.VOTE_LIKE);
      // An event for this reel: the state of the service is the state now.
      svc.change(svc.reel('one', [svc.textPage('x')], vote: Vote.VOTE_DISLIKE));
      await until(() => reelOf('one').myVote == Vote.VOTE_DISLIKE);
      expect(client.voteOf(reelOf('one')), Vote.VOTE_DISLIKE);
    });

    test('an event for a reel keeps the local vote while a vote of the reel waits', () async {
      await load();
      svc.hold = Completer<void>();
      client.vote(reelOf('one'), Vote.VOTE_LIKE);
      await until(() => svc.received.length == 1);
      svc.change(svc.reel('one', [svc.textPage('x')], vote: Vote.VOTE_DISLIKE));
      await until(() => reelOf('one').myVote == Vote.VOTE_DISLIKE);
      expect(client.voteOf(reelOf('one')), Vote.VOTE_LIKE);
      svc.hold!.complete();
      await until(() => client.pending == 0);
    });

    test('a vote that the service refuses with INVALID_ARGUMENT is dropped, with no retry', () async {
      await load();
      svc.rejectVotes = true;
      final one = reelOf('one');
      client.vote(one, Vote.VOTE_LIKE);
      expect(client.voteOf(one), Vote.VOTE_LIKE);
      await until(() => client.pending == 0);
      expect(client.voteOf(one), Vote.VOTE_NONE);
      await Future<void>.delayed(const Duration(milliseconds: 300));
      expect(svc.received, hasLength(1));
      expect(svc.taken, isEmpty);
      // The next vote goes out.
      svc.rejectVotes = false;
      client.vote(reelOf('two'), Vote.VOTE_LIKE);
      await until(() => svc.taken.length == 1);
      expect(svc.taken.single.reelId, 'two');
    });

    test('with no connection the votes wait, then go in order with their first keys', () async {
      final relay = _Relay(svc.server!.port!);
      await relay.up();
      final c = make(relay.port);
      c.start();
      await until(() => c.loaded);
      await relay.down();
      c.vote(c.feed.reels[0], Vote.VOTE_LIKE);
      c.vote(c.feed.reels[1], Vote.VOTE_DISLIKE);
      c.vote(c.feed.reels[2], Vote.VOTE_LIKE);
      await Future<void>.delayed(const Duration(milliseconds: 400));
      expect(svc.taken, isEmpty);
      expect(c.pending, 3);
      expect(c.voteOf(c.feed.reels[1]), Vote.VOTE_DISLIKE);
      await relay.up();
      await until(() => c.pending == 0, limit: const Duration(seconds: 20));
      expect([for (final r in svc.taken) r.idempotencyKey], ['k1', 'k2', 'k3']);
      expect([for (final r in svc.taken) r.reelId], ['one', 'two', 'three']);
      expect(svc.votes, {'one': Vote.VOTE_LIKE, 'two': Vote.VOTE_DISLIKE, 'three': Vote.VOTE_LIKE});
      await c.close();
      await relay.down();
    });

    test('a vote that came twice with the same key counts once', () async {
      await load();
      client.vote(reelOf('one'), Vote.VOTE_LIKE);
      await until(() => svc.taken.length == 1);
      // The client sent it again (a lost answer): the service takes it once.
      final again = svc.taken.single.deepCopy()..vote = Vote.VOTE_DISLIKE;
      final channel = ClientChannel(
        '127.0.0.1',
        port: proxy.port,
        options: const ChannelOptions(credentials: ChannelCredentials.insecure()),
      );
      await ReelsServiceClient(channel).sendVote(again);
      await channel.shutdown();
      expect(svc.received, hasLength(2));
      expect(svc.taken, hasLength(1));
      expect(svc.votes['one'], Vote.VOTE_LIKE);
    });
  });

  group('files', () {
    test('an image is read once, checked with its hash, and kept in memory', () async {
      await load();
      final ref = reelOf('one').pages[0].file!;
      expect(client.cachedImage(ref), isNull);
      final bytes = await client.image(ref);
      expect(bytes, FakeReelsService.blob(64, 1));
      expect(client.cachedImage(ref), bytes);
      expect(await client.image(ref), bytes);
      expect(svc.downloads, [ref.key]);
    });

    test('two calls at the same time make one DownloadFile', () async {
      await load();
      final ref = reelOf('one').pages[0].file!;
      final both = await Future.wait([client.image(ref), client.image(ref)]);
      expect(both[0], both[1]);
      expect(svc.downloads, [ref.key]);
    });

    test('a file with a wrong hash, a wrong size, or that the service does not have is null', () async {
      final f = svc.sampleFeed();
      f.reels.addAll([
        svc.reel('bad', [svc.imagePage(48, seed: 4)..image.file = svc.corrupt(48, seed: 4)]),
        svc.reel('short', [svc.imagePage(48, seed: 5)..image.file.sizeBytes = Int64(40)]),
        svc.reel('gone', [svc.imagePage(48, seed: 6)]),
      ]);
      svc.files.remove(FakeReelsService.keyOf(f.reels.last.pages.single.image.file));
      svc.replace(f);
      await load();
      expect(await client.image(reelOf('bad').pages.single.file), isNull);
      expect(await client.image(reelOf('short').pages.single.file), isNull);
      expect(await client.image(reelOf('gone').pages.single.file), isNull);
      expect(await client.image(null), isNull);
      expect(client.cachedImage(reelOf('bad').pages.single.file), isNull);
    });

    test('a video goes to a private temporary file, checked with its hash', () async {
      await load();
      final ref = reelOf('one').pages[1].file!;
      expect(client.cachedVideo(ref), isNull);
      final file = await client.video(ref);
      expect(file, isNotNull);
      expect(file!.parent.path, videos.path);
      expect(file.readAsBytesSync(), FakeReelsService.blob(200, 2));
      expect(client.cachedVideo(ref)!.path, file.path);
      expect((await client.video(ref))!.path, file.path);
      expect(svc.downloads, [ref.key]);
    });

    test('a video with a wrong hash is null and no file stays', () async {
      final f = svc.sampleFeed();
      f.reels.add(svc.reel('bad', [svc.videoPage(100, ref: svc.corrupt(100, seed: 3, mime: 'video/mp4'))]));
      svc.replace(f);
      await load();
      expect(await client.video(reelOf('bad').pages.single.file), isNull);
      expect(videos.existsSync() ? videos.listSync() : const <FileSystemEntity>[], isEmpty);
    });

    test('the temporary files are deleted when the client closes, and old ones when it starts', () async {
      videos.createSync(recursive: true);
      File('${videos.path}/old.video').writeAsBytesSync([1, 2, 3]);
      await load();
      final file = (await client.video(reelOf('one').pages[1].file))!;
      expect(file.existsSync(), isTrue);
      expect(File('${videos.path}/old.video').existsSync(), isFalse);
      await client.close();
      expect(file.existsSync(), isFalse);
      expect(videos.existsSync(), isFalse);
      expect(await client.video(reelOf('one').pages[1].file), isNull);
    });
  });

  group('long text', () {
    test('a text, a caption and a title are cut on a pair of UTF-16 units, never inside it', () async {
      const emoji = '\u{1F600}';
      final f = svc.sampleFeed();
      f.reels
        ..clear()
        ..add(svc.reel(
          'long',
          [svc.textPage('a' * 2047 + emoji + 'tail', caption: 'b' * 511 + emoji + 'tail')],
          title: 'c' * 255 + emoji + 'tail',
          author: 'd' * 63 + emoji,
        ));
      svc.replace(f);
      await load();
      final r = reelOf('long');
      expect(r.pages.single.text, 'a' * 2047);
      expect(r.pages.single.caption, 'b' * 511);
      expect(r.title, 'c' * 255);
      expect(r.author, 'd' * 63);
      for (final t in [r.pages.single.text, r.pages.single.caption, r.title, r.author]) {
        expect(() => String.fromCharCodes(t.runes), returnsNormally);
        expect(t.runes.length, t.length);
      }
    });

    test('a text that ends with a whole pair at the limit stays whole', () async {
      const emoji = '\u{1F600}';
      final f = svc.sampleFeed();
      f.reels
        ..clear()
        ..add(svc.reel('long', [svc.textPage('a' * 2046 + emoji + 'tail')]));
      svc.replace(f);
      await load();
      expect(reelOf('long').pages.single.text, 'a' * 2046 + emoji);
    });
  });

  group('video files', () {
    ReelsFeed? feedOf;
    Future<void> loadVideos() async {
      final f = svc.sampleFeed();
      f.reels
        ..clear()
        ..addAll([
          svc.reel('a', [
            svc.videoPage(64, seed: 31),
            svc.imagePage(32, seed: 32),
            svc.imagePage(32, seed: 33),
            svc.videoPage(64, seed: 34),
          ]),
          svc.reel('b', [svc.videoPage(64, seed: 35)]),
        ]);
      svc.replace(f);
      await load();
      feedOf = client.feed;
    }

    test('a video that leaves the set of the pages is deleted at once', () async {
      await loadVideos();
      final a = feedOf!.reels[0].pages;
      final b = feedOf!.reels[1].pages;
      client.prefetch(0, 0);
      await until(() => client.cachedVideo(a[0].file) != null && client.cachedVideo(b[0].file) != null);
      final first = client.cachedVideo(a[0].file)!;
      final next = client.cachedVideo(b[0].file)!;
      expect(first.existsSync(), isTrue);
      client.prefetch(0, 3);
      await until(() => client.cachedVideo(a[3].file) != null);
      // The page 3, the page 2 and the first page of the next reel are the set now.
      expect(client.cachedVideo(a[0].file), isNull);
      await until(() => !first.existsSync());
      expect(next.existsSync(), isTrue);
      expect(client.cachedVideo(b[0].file), isNotNull);
    });

    test('the files go when the feed closes, also while a vote waits in the queue', () async {
      await loadVideos();
      final a = feedOf!.reels[0].pages;
      final file = (await client.video(a[0].file))!;
      expect(file.existsSync(), isTrue);
      // No connection for the vote: it stays in the queue.
      await proxy.stop();
      client.vote(feedOf!.reels[0], Vote.VOTE_LIKE);
      final closing = client.closeWhenSent(limit: const Duration(seconds: 3));
      await until(() => !file.existsSync());
      expect(videos.existsSync(), isFalse);
      expect(await client.video(a[3].file), isNull);
      await closing;
    });
  });

  group('prefetch', () {
    test('a text page is not a file, and a video of the next reel comes with its poster', () async {
      final f = svc.sampleFeed();
      f.reels
        ..clear()
        ..addAll([
          svc.reel('a', [
            svc.imagePage(32, seed: 11),
            svc.videoPage(64, seed: 12, poster: true),
            svc.textPage('text'),
            svc.imagePage(32, seed: 13),
            svc.imagePage(32, seed: 14),
          ]),
          svc.reel('b', [svc.videoPage(64, seed: 15, poster: true), svc.imagePage(32, seed: 16)]),
          svc.reel('c', [svc.imagePage(32, seed: 17)]),
        ]);
      svc.replace(f);
      await load();
      final a = reelOf('a').pages;
      final b = reelOf('b').pages;

      // Page 3 of the reel a: itself, the page before (a text page) and the page after.
      client.prefetch(0, 3);
      final want = {a[3].file!.key, a[4].file!.key, b[0].file!.key, b[0].poster!.key};
      await until(() => svc.downloads.length == want.length);
      await Future<void>.delayed(const Duration(milliseconds: 200));
      expect(svc.downloads.toSet(), want);
      expect(svc.downloads, hasLength(want.length));
    });

    test('the page on the screen, its poster, the pages around it and the first page of the next reel', () async {
      final f = svc.sampleFeed();
      f.reels
        ..clear()
        ..addAll([
          svc.reel('a', [
            svc.imagePage(32, seed: 21),
            svc.videoPage(64, seed: 22, poster: true),
            svc.imagePage(32, seed: 23),
            svc.imagePage(32, seed: 24),
          ]),
          svc.reel('b', [svc.imagePage(32, seed: 25), svc.imagePage(32, seed: 26)]),
          svc.reel('c', [svc.imagePage(32, seed: 27)]),
        ]);
      svc.replace(f);
      await load();
      final a = reelOf('a').pages;
      final b = reelOf('b').pages;

      client.prefetch(0, 1);
      final want = {a[0].file!.key, a[1].file!.key, a[1].poster!.key, a[2].file!.key, b[0].file!.key};
      await until(() => svc.downloads.length == want.length);
      await Future<void>.delayed(const Duration(milliseconds: 200));
      // Test 34: nothing else (not a[3], not b[1], not the third reel).
      expect(svc.downloads.toSet(), want);
      expect(svc.downloads, hasLength(want.length));

      // The same call again reads nothing new.
      client.prefetch(0, 1);
      await Future<void>.delayed(const Duration(milliseconds: 200));
      expect(svc.downloads, hasLength(want.length));

      // The last reel has no next reel; a bad index does nothing.
      client.prefetch(2, 0);
      client.prefetch(9, 0);
      client.prefetch(-1, 0);
      await until(() => svc.downloads.length == want.length + 1);
      expect(svc.downloads.last, reelOf('c').pages.single.file!.key);
    });
  });

  test('the client sends only Watch, SendVote and DownloadFile (test 42)', () async {
    await load();
    client.prefetch(0, 1);
    client.vote(reelOf('one'), Vote.VOTE_LIKE);
    client.vote(reelOf('two'), Vote.VOTE_DISLIKE);
    await client.image(reelOf('three').pages.single.file);
    await until(() => client.pending == 0 && svc.downloads.length >= 4);
    svc.dropWatchers();
    await until(() => svc.calls.where((c) => c == 'Watch').length >= 2);
    expect(svc.calls.toSet().difference({'Watch', 'SendVote', 'DownloadFile'}), isEmpty);
    expect(svc.calls, containsAll(['Watch', 'SendVote', 'DownloadFile']));
  });

  test('when Watch ends, the client opens it again and the first event replaces the state', () async {
    await load();
    svc.feed.reels.removeAt(1);
    svc.version += 3;
    svc.dropWatchers();
    await until(() => client.feed.reels.length == 2);
    expect(client.feed.reels.map((r) => r.id), ['one', 'three']);
    expect(client.watching, isTrue);
  });
}

// A relay on a fixed port, like the tunnel: it can go down and come back.
class _Relay {
  _Relay(this.target);

  final int target;
  int port = 0;
  ServerSocket? _listen;
  final _sockets = <Socket>[];

  Future<void> up() async {
    _listen = await ServerSocket.bind(InternetAddress.loopbackIPv4, port);
    port = _listen!.port;
    _listen!.listen((client) async {
      final Socket server;
      try {
        server = await Socket.connect(InternetAddress.loopbackIPv4, target);
      } on Object {
        client.destroy();
        return;
      }
      _sockets
        ..add(client)
        ..add(server);
      client.listen(server.add, onDone: server.destroy, onError: (_) => server.destroy());
      server.listen(client.add, onDone: client.destroy, onError: (_) => client.destroy());
    });
  }

  Future<void> down() async {
    for (final s in _sockets) {
      s.destroy();
    }
    _sockets.clear();
    await _listen?.close();
    _listen = null;
  }
}
