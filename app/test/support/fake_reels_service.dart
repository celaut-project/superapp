import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:argus_wallet/celaut/chat/gen/chat.pbgrpc.dart' as pb;
import 'package:argus_wallet/celaut/chat/gen/reels.pbgrpc.dart';
import 'package:argus_wallet/celaut/chat_client.dart';
import 'package:argus_wallet/celaut/sha3.dart';
import 'package:fixnum/fixnum.dart';
import 'package:flutter/foundation.dart' show listEquals;
import 'package:grpc/grpc.dart';

/// A reels service in memory that follows `docs/celaut/reels.md`. It serves `ReelsService` of
/// `reels.proto` and `FileService.DownloadFile` of `chat.proto` over h2c.
class FakeReelsService {
  FakeReelsService() {
    feed = sampleFeed();
  }

  late Feed feed;
  int version = 1;

  /// The votes that the service took (a key that it saw again is not here), in order.
  final taken = <SendVoteRequest>[];
  final _keys = <String>{};

  /// Every `SendVote` that came in, also the ones with a key that the service had.
  final received = <SendVoteRequest>[];

  /// The vote that the service has for each reel.
  final votes = <String, Vote>{};

  /// The files, by the hex of their SHA3-256 hash, and the hashes that were read, in order.
  final files = <String, Uint8List>{};
  final downloads = <String>[];

  /// The methods that the client called, in order (for example `Watch`).
  final calls = <String>[];

  /// Each call of `SendVote` waits for this, if set (a slow service).
  Completer<void>? hold;

  /// Each call of `SendVote` fails with `INVALID_ARGUMENT` while this is true.
  bool rejectVotes = false;

  final _streams = <StreamController<FeedEvent>>[];

  /// The number of `Watch` streams that are open now.
  int get watchers => _streams.length;

  static String hex(List<int> b) => b.map((x) => x.toRadixString(16).padLeft(2, '0')).join();

  /// The key of a file of a page, as `downloads` has it.
  static String keyOf(pb.FileReference f) => hex(f.hashes.first.value);

  static Uint8List blob(int n, int seed) => Uint8List.fromList([for (var i = 0; i < n; i++) (i * 31 + seed) & 0xff]);

  /// A file of [n] bytes, kept in [files]. [size] and [hashLength] make a bad reference.
  pb.FileReference file(int n, {int seed = 1, String mime = 'image/png', int? size, int? hashLength}) {
    final bytes = blob(n, seed);
    final hash = sha3_256(bytes);
    files[hex(hash)] = bytes;
    return pb.FileReference(
      hashes: [pb.Hash(type: ChatClient.sha3Type, value: hashLength == null ? hash : hash.sublist(0, hashLength))],
      mimeType: mime,
      sizeBytes: Int64(size ?? n),
    );
  }

  /// A file that the service serves with bytes other than those of its hash.
  pb.FileReference corrupt(int n, {int seed = 1, String mime = 'image/png'}) {
    final ref = file(n, seed: seed, mime: mime);
    files[keyOf(ref)] = blob(n, seed + 100);
    return ref;
  }

  ReelPage imagePage(int n, {int seed = 1, String? caption, String mime = 'image/png'}) => ReelPage(
        image: pb.ImageContent(file: file(n, seed: seed, mime: mime), altText: 'a picture'),
        caption: caption,
      );

  /// A video page of [n] bytes (`video/mp4`). With [poster], a small image.
  ReelPage videoPage(int n, {int seed = 1, bool poster = false, String? caption, pb.FileReference? ref}) => ReelPage(
        video: VideoContent(
          file: ref ?? file(n, seed: seed, mime: 'video/mp4'),
          poster: poster ? pb.ImageContent(file: file(16, seed: seed + 50)) : null,
          durationMs: Int64(3000),
          altText: 'a clip',
        ),
        caption: caption,
      );

  ReelPage textPage(String text, {String? caption}) => ReelPage(text: ReelText(text: text), caption: caption);

  Reel reel(String id, List<ReelPage> pages, {Vote vote = Vote.VOTE_NONE, String? title, String? author}) =>
      Reel(reelId: id, pages: pages, myVote: vote, title: title, author: author);

  /// Three reels: an image, a video with a poster and a text page; a text page; an image.
  Feed sampleFeed({String id = 'clips', bool hasMore = false}) => Feed(
        feedId: id,
        title: 'Clips',
        endText: 'That is all.',
        hasMore: hasMore,
        reels: [
          reel(
            'one',
            [imagePage(64, seed: 1, caption: 'first'), videoPage(200, seed: 2, poster: true), textPage('Hello')],
            title: 'One',
            author: 'Ana',
          ),
          reel('two', [textPage('Only text')], title: 'Two'),
          reel('three', [imagePage(64, seed: 3)], title: 'Three'),
        ],
      );

  void _publish(FeedEvent e) {
    for (final s in _streams) {
      s.add(e);
    }
  }

  /// Replace the feed (a refresh or a new feed).
  void replace(Feed next) {
    feed = next;
    _publish(FeedEvent(version: Int64(++version), feedId: feed.feedId, feed: feed));
  }

  void add(List<Reel> reels, {String? before}) {
    final at = before == null ? -1 : feed.reels.indexWhere((r) => r.reelId == before);
    feed.reels.insertAll(at < 0 ? feed.reels.length : at, reels);
    _publish(FeedEvent(
      version: Int64(++version),
      feedId: feed.feedId,
      reelsAdded: ReelsAdded(reels: reels, beforeReelId: before),
    ));
  }

  void remove(List<String> ids) {
    feed.reels.removeWhere((r) => ids.contains(r.reelId));
    _publish(FeedEvent(version: Int64(++version), feedId: feed.feedId, reelsRemoved: ReelsRemoved(reelIds: ids)));
  }

  void move(String id, {String? before}) {
    final from = feed.reels.indexWhere((r) => r.reelId == id);
    if (from >= 0) {
      final r = feed.reels.removeAt(from);
      final at = before == null ? -1 : feed.reels.indexWhere((x) => x.reelId == before);
      feed.reels.insert(at < 0 ? feed.reels.length : at, r);
    }
    _publish(FeedEvent(
      version: Int64(++version),
      feedId: feed.feedId,
      reelMoved: ReelMoved(reelId: id, beforeReelId: before),
    ));
  }

  void change(Reel reel) {
    final i = feed.reels.indexWhere((r) => r.reelId == reel.reelId);
    if (i >= 0) feed.reels[i] = reel;
    _publish(FeedEvent(version: Int64(++version), feedId: feed.feedId, reelChanged: ReelChanged(reel: reel)));
  }

  /// Send [e] as it is (for example an old version, or another feed).
  void raw(FeedEvent e) => _publish(e);

  /// The service stops the open `Watch` streams with `UNAVAILABLE`.
  void dropWatchers() {
    for (final s in List.of(_streams)) {
      s.addError(const GrpcError.unavailable('stop'));
      unawaited(s.close());
    }
    _streams.clear();
  }

  late final ReelsServiceBase reels = _Reels(this);
  late final pb.FileServiceBase fileService = _Files(this);

  Server? server;
  Future<int> start([int port = 0]) async {
    server = Server.create(
      services: [reels, fileService],
      interceptors: [
        (call, method) {
          calls.add(method.name);
          return null;
        },
      ],
    );
    await server!.serve(address: InternetAddress.loopbackIPv4, port: port);
    return server!.port!;
  }

  Future<void> stop() async {
    for (final s in List.of(_streams)) {
      unawaited(s.close());
    }
    await server?.shutdown().timeout(const Duration(seconds: 2), onTimeout: () {});
    server = null;
  }
}

class _Reels extends ReelsServiceBase {
  _Reels(this.s);
  final FakeReelsService s;
  static final _id = RegExp(r'^[A-Za-z0-9_-]{1,64}$');

  @override
  Stream<FeedEvent> watch(ServiceCall call, ReelsWatchRequest request) {
    late final StreamController<FeedEvent> c;
    c = StreamController<FeedEvent>(
      onListen: () {
        c.add(FeedEvent(version: Int64(s.version), feedId: s.feed.feedId, feed: s.feed));
        s._streams.add(c);
      },
      onCancel: () => s._streams.remove(c),
    );
    return c.stream;
  }

  @override
  Future<SendVoteResponse> sendVote(ServiceCall call, SendVoteRequest request) async {
    s.received.add(request);
    if (s.rejectVotes ||
        !_id.hasMatch(request.idempotencyKey) ||
        request.feedId.isEmpty ||
        request.reelId.isEmpty ||
        !Vote.values.contains(request.vote)) {
      throw GrpcError.custom(StatusCode.invalidArgument, 'bad request', null, null, {'reels-reason': 'bad_request'});
    }
    final hold = s.hold;
    if (hold != null) await hold.future;
    // The same key again: OK, no change (section 6.2).
    if (!s._keys.add(request.idempotencyKey)) return SendVoteResponse();
    s.taken.add(request);
    // A late vote, for a feed or a reel that the service no longer has: OK, ignored.
    final i = request.feedId == s.feed.feedId ? s.feed.reels.indexWhere((r) => r.reelId == request.reelId) : -1;
    if (i >= 0) {
      s.votes[request.reelId] = request.vote;
      s.feed.reels[i].myVote = request.vote;
    }
    return SendVoteResponse();
  }
}

class _Files extends pb.FileServiceBase {
  _Files(this.s);
  final FakeReelsService s;

  @override
  Stream<pb.DownloadFileResponse> downloadFile(ServiceCall call, pb.DownloadFileRequest request) async* {
    if (!listEquals(request.hash.type, ChatClient.sha3Type)) {
      throw const GrpcError.invalidArgument('bad hash');
    }
    final key = FakeReelsService.hex(request.hash.value);
    s.downloads.add(key);
    final bytes = s.files[key];
    if (bytes == null) throw const GrpcError.notFound('no file');
    for (var i = 0; i < bytes.length; i += 16) {
      yield pb.DownloadFileResponse(chunk: bytes.sublist(i, i + 16 > bytes.length ? bytes.length : i + 16));
    }
  }

  @override
  Stream<pb.QueryFilesResponse> queryFiles(ServiceCall call, Stream<pb.QueryFilesRequest> request) =>
      throw const GrpcError.unimplemented();

  @override
  Future<pb.UploadFileResponse> uploadFile(ServiceCall call, Stream<pb.UploadFileRequest> request) =>
      throw const GrpcError.unimplemented();
}
