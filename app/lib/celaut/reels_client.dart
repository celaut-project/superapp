import 'dart:async';
import 'dart:collection';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:fixnum/fixnum.dart';
import 'package:flutter/foundation.dart';
import 'package:grpc/grpc.dart';
import 'package:path_provider/path_provider.dart';
import 'package:uuid/uuid.dart';

import 'chat/gen/chat.pbgrpc.dart' as pb;
import 'chat/gen/reels.pbgrpc.dart' as rpb;
import 'chat_client.dart' show ChatClient;
import 'sha3.dart';

/// The hash and the size of a file of a page (`docs/celaut/reels.md`, section 5.3).
@immutable
class ReelFileRef {
  const ReelFileRef(this.hash, this.size);

  /// The SHA3-256 digest, 32 bytes.
  final Uint8List hash;
  final int size;

  String get key => [for (final x in hash) x.toRadixString(16).padLeft(2, '0')].join();
}

enum ReelPageKind { video, image, text }

/// One page of a reel, with its texts cut to the limits of section 8.
@immutable
class ReelPageData {
  const ReelPageData({
    required this.kind,
    this.caption = '',
    this.text = '',
    this.file,
    this.poster,
    this.altText = '',
    this.durationMs,
  });

  final ReelPageKind kind;
  final String caption;

  /// The text of a text page.
  final String text;

  /// The video or the image. Null for a text page.
  final ReelFileRef? file;

  /// The poster of a video, if it has one that the client can read.
  final ReelFileRef? poster;
  final String altText;
  final int? durationMs;
}

/// One reel of a feed (`docs/celaut/reels.md`, section 5.2).
@immutable
class ReelData {
  const ReelData({
    required this.id,
    required this.pages,
    this.title = '',
    this.author = '',
    this.myVote = rpb.Vote.VOTE_NONE,
    this.tone = rpb.ReelTone.REEL_TONE_NEUTRAL,
  });

  final String id;
  final List<ReelPageData> pages;
  final String title;
  final String author;

  /// The vote that the service has now for this user.
  final rpb.Vote myVote;
  final rpb.ReelTone tone;
}

/// The feed of a reels slot. An empty [id] is "no feed".
@immutable
class ReelsFeed {
  const ReelsFeed({this.id = '', this.title = '', this.reels = const [], this.endText = '', this.hasMore = false});

  final String id;
  final String title;
  final List<ReelData> reels;
  final String endText;
  final bool hasMore;

  ReelsFeed copyWith({List<ReelData>? reels}) =>
      ReelsFeed(id: id, title: title, reels: reels ?? this.reels, endText: endText, hasMore: hasMore);
}

/// The client of the reels interface for one slot of an instance (`docs/celaut/reels.md`):
/// gRPC over HTTP/2 in clear text, on the local port of the tunnel of the node, as
/// `CardsClient`.
///
/// [start] opens `Watch` and keeps it open: the first event replaces the feed and the next
/// ones change it ([feed], [version]). [vote] puts a `SendVote` in a queue that goes out in
/// order, one at a time, and that waits while the slot cannot be reached (section 7). Files
/// are read with `FileService.DownloadFile` only when [image] or [video] ask for them
/// (section 6.3). The client sends the votes and nothing else.
class ReelsClient extends ChangeNotifier {
  ReelsClient({
    required this.port,
    this.waits = ChatClient.startWaits,
    this.callTimeout = const Duration(seconds: 30),
    this.fileTimeout = const Duration(seconds: 300),
    DateTime Function()? now,
    String Function()? newKey,
    this.watchOverride,
    this.sendOverride,
    this.videoDirectory,
  })  : _now = now ?? DateTime.now,
        _newKey = newKey ?? (() => const Uuid().v4().replaceAll('-', ''));

  /// The local port of the reels slot of the instance (`celautOpenTunnel`).
  final int port;

  /// The waits before each new try to open `Watch`, and to send the queue again.
  final List<Duration> waits;
  final Duration callTimeout;
  final Duration fileTimeout;
  final DateTime Function() _now;
  final String Function() _newKey;

  /// In place of `Watch` and `SendVote` on the port: tests give their own.
  @visibleForTesting
  final Stream<rpb.FeedEvent> Function()? watchOverride;
  @visibleForTesting
  final Future<void> Function(rpb.SendVoteRequest request)? sendOverride;

  /// The private directory for the video files. Null: a directory of the temporary
  /// directory of the app. The client deletes it when it starts to use it, and when it closes.
  final Future<Directory> Function()? videoDirectory;

  /// Limits of `docs/celaut/reels.md`, section 8.
  static const maxReels = 200;
  static const maxPages = 10;
  static const maxImageBytes = 4 * 1024 * 1024;
  static const maxVideoBytes = 32 * 1024 * 1024;
  static const maxCachedImageBytes = 24 * 1024 * 1024;
  static const maxCachedVideoBytes = 96 * 1024 * 1024;

  static final _id = RegExp(r'^[A-Za-z0-9_-]{1,64}$');

  ClientChannel? _channel;
  ClientChannel get _ch => _channel ??= ClientChannel(
        '127.0.0.1',
        port: port,
        options: ChannelOptions(
          credentials: const ChannelCredentials.insecure(),
          // One connection for the whole feed: each one costs a tunnel stream.
          idleTimeout: null,
          connectionTimeout: const Duration(days: 365),
          codecRegistry: CodecRegistry(codecs: const [IdentityCodec()]),
        ),
      );
  late final rpb.ReelsServiceClient _reels = rpb.ReelsServiceClient(_ch);
  late final pb.FileServiceClient _files = pb.FileServiceClient(_ch);

  ReelsFeed _feed = const ReelsFeed();
  int _version = 0;
  bool _loaded = false;
  bool _watching = false;
  bool _closed = false;
  bool _started = false;
  bool _stopWatch = false;
  final Completer<void> _closing = Completer<void>();
  ResponseStream<rpb.FeedEvent>? _call;

  /// The votes of this client for the reels of [feed], until the service has the same state
  /// (section 7, "Vote"). They win over [ReelData.myVote].
  final Map<String, rpb.Vote> _local = {};

  /// The reels whose last vote the service has accepted. A later event for the reel drops
  /// the local vote.
  final Set<String> _accepted = {};

  final Queue<rpb.SendVoteRequest> _queue = Queue();
  bool _sending = false;

  final LinkedHashMap<String, Uint8List> _images = LinkedHashMap();
  final Map<String, Future<Uint8List?>> _reading = {};
  int _imageBytes = 0;

  final LinkedHashMap<String, File> _videos = LinkedHashMap();
  final Map<String, int> _videoSizes = {};
  final Map<String, Future<File?>> _readingVideo = {};
  int _videoBytes = 0;
  Future<Directory>? _dir;

  /// The feed now. Before the first event, an empty feed ([loaded] is false).
  ReelsFeed get feed => _feed;

  /// The version of the state of the service that [feed] shows.
  int get version => _version;

  /// The client has the first event of `Watch`.
  bool get loaded => _loaded;

  /// `Watch` is open.
  bool get watching => _watching;

  /// The votes that wait in the queue.
  int get pending => _queue.length;

  /// The vote that the user sees for [reel]: the local vote, or the vote of the service.
  rpb.Vote voteOf(ReelData reel) => _local[reel.id] ?? reel.myVote;

  /// Open `Watch`, and keep it open until [close].
  void start() {
    if (_started || _closed) return;
    _started = true;
    unawaited(_watchLoop());
  }

  Future<void> _watchLoop() async {
    var fails = 0;
    while (!_closed && !_stopWatch) {
      final opened = DateTime.now();
      try {
        final Stream<rpb.FeedEvent> call;
        if (watchOverride case final watch?) {
          call = watch();
        } else {
          call = _call = _reels.watch(rpb.ReelsWatchRequest());
        }
        await for (final event in call) {
          if (!_watching) {
            _watching = true;
            notifyListeners();
          }
          _apply(event);
        }
      } catch (_) {
        // The stream ends: try again below.
      }
      _call = null;
      if (_closed || _stopWatch) return;
      if (_watching) {
        _watching = false;
        notifyListeners();
      }
      // A stream that stayed open is not a failure: the next try has the first wait.
      if (DateTime.now().difference(opened) > const Duration(seconds: 10)) fails = 0;
      await _pause(waits[min(fails++, waits.length - 1)]);
    }
  }

  Future<void> _pause(Duration d) => Future.any([Future<void>.delayed(d), _closing.future]);

  void _apply(rpb.FeedEvent e) {
    final v = e.version.toInt();
    // An event that the client has, or an older one, changes nothing (section 6.1).
    if (_loaded && v <= _version) return;
    final touched = <String>{};
    switch (e.whichEvent()) {
      case rpb.FeedEvent_Event.feed:
        final next = _feedOf(e.feed);
        if (next.id != _feed.id) {
          _local.clear();
          _accepted.clear();
        }
        _feed = next;
        touched.addAll(next.reels.map((r) => r.id));
      case rpb.FeedEvent_Event.reelsAdded when e.feedId == _feed.id:
        final reels = [..._feed.reels];
        final known = {for (final r in reels) r.id};
        final add = [
          for (final r in e.reelsAdded.reels.map(_reelOf).whereType<ReelData>())
            if (known.add(r.id)) r,
        ];
        final at = e.reelsAdded.hasBeforeReelId() ? reels.indexWhere((r) => r.id == e.reelsAdded.beforeReelId) : -1;
        reels.insertAll(at < 0 ? reels.length : at, add);
        _feed = _feed.copyWith(reels: reels.take(maxReels).toList());
        touched.addAll(add.map((r) => r.id));
      case rpb.FeedEvent_Event.reelsRemoved when e.feedId == _feed.id:
        final gone = e.reelsRemoved.reelIds.toSet();
        _feed = _feed.copyWith(reels: [for (final r in _feed.reels) if (!gone.contains(r.id)) r]);
      case rpb.FeedEvent_Event.reelMoved when e.feedId == _feed.id:
        final reels = [..._feed.reels];
        final from = reels.indexWhere((r) => r.id == e.reelMoved.reelId);
        if (from >= 0) {
          final reel = reels.removeAt(from);
          final at = e.reelMoved.hasBeforeReelId() ? reels.indexWhere((r) => r.id == e.reelMoved.beforeReelId) : -1;
          reels.insert(at < 0 ? reels.length : at, reel);
          _feed = _feed.copyWith(reels: reels);
        }
      case rpb.FeedEvent_Event.reelChanged when e.feedId == _feed.id:
        final reel = _reelOf(e.reelChanged.reel);
        if (reel != null) {
          _feed = _feed.copyWith(reels: [for (final r in _feed.reels) r.id == reel.id ? reel : r]);
          touched.add(reel.id);
        }
      default:
        // An event for another feed, or a kind that this client does not know.
        break;
    }
    // The service spoke after it took our last vote for a reel: its state is the state now.
    for (final id in touched) {
      if (_accepted.remove(id) && !_queue.any((q) => q.reelId == id)) _local.remove(id);
    }
    _version = max(_version, v);
    _loaded = true;
    notifyListeners();
  }

  static String _line(String s, int maxChars) {
    final one = s.replaceAll(RegExp(r'[\x00-\x1f\x7f\u202a-\u202e\u2066-\u2069]'), ' ').trim();
    return one.length <= maxChars ? one : _cut(one, maxChars).trimRight();
  }

  /// The first [max] UTF-16 units of [s], and fewer if the cut would split a pair.
  static String _cut(String s, int max) {
    if (s.length <= max) return s;
    final high = s.codeUnitAt(max - 1) & 0xFC00 == 0xD800;
    return s.substring(0, high ? max - 1 : max);
  }

  ReelsFeed _feedOf(rpb.Feed f) {
    // A feed with a bad id is shown as no feed (section 6.1).
    if (!_id.hasMatch(f.feedId)) return const ReelsFeed();
    final reels = <ReelData>[];
    final ids = <String>{};
    for (final r in f.reels) {
      if (reels.length == maxReels) break;
      final reel = _reelOf(r);
      if (reel != null && ids.add(reel.id)) reels.add(reel);
    }
    return ReelsFeed(
      id: f.feedId,
      title: _line(f.title, 256),
      reels: reels,
      endText: _cut(f.endText, 1024),
      hasMore: f.hasMore,
    );
  }

  static ReelFileRef? _ref(pb.FileReference f, List<String> mimes, int maxBytes) {
    final mime = f.mimeType.toLowerCase().split(';').first.trim();
    final size = f.sizeBytes.toInt();
    if (!mimes.contains(mime) || size <= 0 || size > maxBytes) return null;
    for (final h in f.hashes) {
      if (listEquals(h.type, ChatClient.sha3Type) && h.value.length == 32) {
        return ReelFileRef(Uint8List.fromList(h.value), size);
      }
    }
    return null;
  }

  static ReelFileRef? _imageRef(pb.ImageContent i) =>
      i.hasFile() ? _ref(i.file, const ['image/jpeg', 'image/png'], maxImageBytes) : null;

  static ReelPageData? _pageOf(rpb.ReelPage p) {
    final caption = _cut(p.caption, 512);
    switch (p.whichContent()) {
      case rpb.ReelPage_Content.video:
        final v = p.video;
        final file = v.hasFile() ? _ref(v.file, const ['video/mp4', 'video/webm'], maxVideoBytes) : null;
        if (file == null) return null;
        return ReelPageData(
          kind: ReelPageKind.video,
          caption: caption,
          file: file,
          poster: v.hasPoster() ? _imageRef(v.poster) : null,
          altText: _line(v.altText, 256),
          durationMs: v.hasDurationMs() ? v.durationMs.toInt() : null,
        );
      case rpb.ReelPage_Content.image:
        final file = _imageRef(p.image);
        if (file == null) return null;
        return ReelPageData(
          kind: ReelPageKind.image,
          caption: caption,
          file: file,
          altText: _line(p.image.altText, 256),
        );
      case rpb.ReelPage_Content.text:
        final text = _cut(p.text.text, 2048);
        if (text.trim().isEmpty) return null;
        return ReelPageData(kind: ReelPageKind.text, caption: caption, text: text);
      case rpb.ReelPage_Content.notSet:
        return null;
    }
  }

  static ReelData? _reelOf(rpb.Reel r) {
    if (!_id.hasMatch(r.reelId)) return null;
    final pages = [for (final p in r.pages.take(maxPages)) _pageOf(p)].whereType<ReelPageData>().toList();
    // A reel with no valid page is not shown (section 5.2).
    if (pages.isEmpty) return null;
    return ReelData(
      id: r.reelId,
      pages: pages,
      title: _line(r.title, 256),
      author: _line(r.author, 64),
      myVote: r.myVote,
      tone: r.tone,
    );
  }

  /// The user taps the button [tapped] on [reel]: a tap on the button that is on takes the
  /// vote away (section 7). The vote shows at once and goes in the queue. Returns the vote
  /// that the user has now.
  rpb.Vote vote(ReelData reel, rpb.Vote tapped) {
    if (_closed || tapped == rpb.Vote.VOTE_NONE) return voteOf(reel);
    final next = voteOf(reel) == tapped ? rpb.Vote.VOTE_NONE : tapped;
    _local[reel.id] = next;
    _accepted.remove(reel.id);
    // A vote of this reel that was not sent is replaced by the new one (section 7). The
    // first one in the queue may be on its way, so it stays.
    final first = _queue.isEmpty || !_sending ? null : _queue.first;
    _queue.removeWhere((q) => q.reelId == reel.id && !identical(q, first));
    _queue.add(rpb.SendVoteRequest(
      feedId: _feed.id,
      reelId: reel.id,
      vote: next,
      idempotencyKey: _newKey(),
      votedAt: Int64(_now().millisecondsSinceEpoch),
    ));
    unawaited(_pump());
    notifyListeners();
    return next;
  }

  Future<void> _pump() async {
    if (_sending) return;
    _sending = true;
    var fails = 0;
    try {
      while (_queue.isNotEmpty && !_closed) {
        final request = _queue.first;
        try {
          await (sendOverride?.call(request) ?? _reels.sendVote(request, options: CallOptions(timeout: callTimeout)));
          _queue.remove(request);
          fails = 0;
          if (!_queue.any((q) => q.reelId == request.reelId)) _accepted.add(request.reelId);
          notifyListeners();
        } on GrpcError catch (e) {
          if (e.code == StatusCode.invalidArgument) {
            // The service refuses it: sending it again cannot help. The user sees the state
            // of the service again (section 7).
            _queue.remove(request);
            if (!_queue.any((q) => q.reelId == request.reelId)) _local.remove(request.reelId);
            notifyListeners();
            continue;
          }
          await _pause(waits[min(fails++, waits.length - 1)]);
        } catch (_) {
          await _pause(waits[min(fails++, waits.length - 1)]);
        }
      }
    } finally {
      _sending = false;
    }
  }

  /// The image (or poster) [ref], if it can be read: from memory, or with `DownloadFile`.
  /// The bytes must have the SHA3-256 hash. Null on any failure.
  Future<Uint8List?> image(ReelFileRef? ref) {
    if (ref == null || _closed) return Future.value();
    final cached = _images.remove(ref.key);
    if (cached != null) {
      _images[ref.key] = cached; // the most recent at the end
      return Future.value(cached);
    }
    return _reading[ref.key] ??= _download(ref, maxImageBytes).then((bytes) {
      if (bytes != null) _keepImage(ref.key, bytes);
      return bytes;
    }).whenComplete(() {
      // Not `=> _reading.remove(key)`: that returns this future, which would wait for itself.
      _reading.remove(ref.key);
    });
  }

  /// [ref] if it is in memory now.
  Uint8List? cachedImage(ReelFileRef? ref) => ref == null ? null : _images[ref.key];

  /// The file of the video [ref], checked with its hash and kept in a private temporary
  /// file. Null on any failure.
  Future<File?> video(ReelFileRef? ref) {
    if (ref == null || _closed || _stopWatch) return Future.value();
    final cached = _videos.remove(ref.key);
    if (cached != null && cached.existsSync()) {
      _videos[ref.key] = cached;
      return Future.value(cached);
    }
    // The file is gone: its size does not count any more.
    if (cached != null) _videoBytes -= _videoSizes.remove(ref.key) ?? 0;
    return _readingVideo[ref.key] ??= _readVideo(ref).whenComplete(() {
      // Not `=> _readingVideo.remove(key)`: that returns this future, which would wait for itself.
      _readingVideo.remove(ref.key);
    });
  }

  /// The file of the video [ref] if the client has it now.
  File? cachedVideo(ReelFileRef? ref) => ref == null ? null : _videos[ref.key];

  Future<File?> _readVideo(ReelFileRef ref) async {
    final bytes = await _download(ref, maxVideoBytes);
    if (bytes == null || _closed || _stopWatch) return null;
    final Directory dir;
    try {
      dir = await (_dir ??= _prepareDirectory());
    } catch (_) {
      // Try to prepare it again on the next video.
      _dir = null;
      return null;
    }
    try {
      final file = File('${dir.path}/${ref.key}.video');
      await file.writeAsBytes(bytes, flush: true);
      if (_closed || _stopWatch) {
        await _delete(file);
        return null;
      }
      _videos[ref.key] = file;
      _videoSizes[ref.key] = bytes.length;
      _videoBytes += bytes.length;
      while (_videoBytes > maxCachedVideoBytes && _videos.length > 1) {
        final first = _videos.keys.first;
        _videoBytes -= _videoSizes.remove(first) ?? 0;
        await _delete(_videos.remove(first)!);
      }
      return file;
    } catch (_) {
      return null;
    }
  }

  /// A private directory: the files of an old run are deleted when the client starts to use it.
  Future<Directory> _prepareDirectory() async {
    final dir = await (videoDirectory?.call() ?? _defaultDirectory());
    if (dir.existsSync()) await dir.delete(recursive: true);
    return dir.create(recursive: true);
  }

  static Future<void>? _swept;

  /// A new directory for this client, in a directory for all clients. The directories of old
  /// runs of the app are deleted one time, when the first client of this run starts.
  static Future<Directory> _defaultDirectory() async {
    final base = Directory('${(await getTemporaryDirectory()).path}/celaut-reels');
    await (_swept ??= base.exists().then((e) => e ? base.delete(recursive: true) : base).then((_) {}));
    return Directory('${base.path}/${const Uuid().v4().replaceAll('-', '')}');
  }

  static Future<void> _delete(File f) async {
    try {
      await f.delete();
    } catch (_) {}
  }

  Future<Uint8List?> _download(ReelFileRef ref, int maxBytes) async {
    try {
      final builder = BytesBuilder(copy: false);
      final call = _files.downloadFile(
        pb.DownloadFileRequest(hash: pb.Hash(type: ChatClient.sha3Type, value: ref.hash)),
        options: CallOptions(timeout: fileTimeout),
      );
      await for (final part in call) {
        builder.add(part.chunk);
        if (builder.length > maxBytes) return null;
      }
      final bytes = builder.takeBytes();
      if (bytes.length != ref.size || !listEquals(sha3_256(bytes), ref.hash)) return null;
      return bytes;
    } catch (_) {
      return null;
    }
  }

  void _keepImage(String key, Uint8List bytes) {
    _images[key] = bytes;
    _imageBytes += bytes.length;
    while (_imageBytes > maxCachedImageBytes && _images.length > 1) {
      final first = _images.keys.first;
      _imageBytes -= _images.remove(first)!.length;
    }
  }

  /// Read the files of section 6.3, and no other: the page on the screen and its poster, the
  /// next and the previous page of the reel, and the first page of the next reel.
  void prefetch(int reelIndex, int pageIndex) {
    final reels = _feed.reels;
    if (reelIndex < 0 || reelIndex >= reels.length) return;
    void page(ReelPageData p) {
      unawaited(p.kind == ReelPageKind.video ? video(p.file) : image(p.file));
      if (p.poster != null) unawaited(image(p.poster));
    }

    final pages = reels[reelIndex].pages;
    final keep = <String>{};
    void want(ReelPageData p) {
      if (p.kind == ReelPageKind.text) return;
      if (p.kind == ReelPageKind.video && p.file != null) keep.add(p.file!.key);
      page(p);
    }

    for (final i in [pageIndex, pageIndex + 1, pageIndex - 1]) {
      if (i >= 0 && i < pages.length) want(pages[i]);
    }
    if (reelIndex + 1 < reels.length) want(reels[reelIndex + 1].pages.first);
    // A video that is not in the set any more does not stay on the disk (section 6.3).
    for (final key in _videos.keys.where((k) => !keep.contains(k)).toList()) {
      _videoBytes -= _videoSizes.remove(key) ?? 0;
      unawaited(_delete(_videos.remove(key)!));
    }
  }

  @override
  void notifyListeners() {
    if (!_closed) super.notifyListeners();
  }

  /// Stop `Watch`, send what waits in the queue (for at most [limit]), then [close]. The
  /// screen calls it when it goes away: a vote that the user made with no connection still
  /// reaches the service when the connection comes back (section 7).
  Future<void> closeWhenSent({Duration limit = const Duration(minutes: 30)}) async {
    if (_closed) return;
    _stopWatch = true;
    await _call?.cancel();
    // The feed is closed: the files go now. The connection stays only for the queue.
    await _dropFiles();
    final end = DateTime.now().add(limit);
    while (_queue.isNotEmpty && !_closed && DateTime.now().isBefore(end)) {
      await Future<void>.delayed(const Duration(milliseconds: 200));
    }
    await close();
  }

  /// Close `Watch` and the connection, and delete the video files. The votes that wait in the
  /// queue are lost.
  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    if (!_closing.isCompleted) _closing.complete();
    await _call?.cancel();
    await _channel?.shutdown();
    await _dropFiles();
  }

  /// Forget the images, and delete the video files and their directory.
  Future<void> _dropFiles() async {
    _images.clear();
    _imageBytes = 0;
    _videos.clear();
    _videoSizes.clear();
    _videoBytes = 0;
    final dir = _dir;
    if (dir != null) {
      try {
        final d = await dir;
        if (d.existsSync()) await d.delete(recursive: true);
      } catch (_) {}
    }
  }

  @override
  void dispose() {
    unawaited(close());
    super.dispose();
  }
}
