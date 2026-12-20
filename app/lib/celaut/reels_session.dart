import 'package:flutter/foundation.dart';

/// The session counter of a reels feed (`docs/celaut/reels.md`, section 7, "Session counter"):
/// the reels that the user has seen, the time in the feed and the attention. It is local: it
/// never goes to the service, and it never limits the feed.
///
/// The screen tells it two things: which reel is the current reel ([showReel]) and whether
/// the feed is on the screen with the app in front ([active]). The time only runs while
/// [active] is true.
class ReelsSession extends ChangeNotifier {
  ReelsSession({DateTime Function()? now}) : _now = now ?? DateTime.now {
    _mark = _now();
  }

  final DateTime Function() _now;

  /// A reel counts as seen when its stay is this long or more.
  static const seenAfter = Duration(seconds: 1);

  /// The stay that is 100 % of attention for one reel.
  static const reference = Duration(seconds: 10);

  /// The attention of the counter is the mean of this many left reels.
  static const window = 10;

  /// A session goes on if the feed comes back in less time than this (section 7).
  static const keepFor = Duration(minutes: 10);

  late DateTime _mark;
  bool _active = false;
  Duration _elapsed = Duration.zero;
  String? _current;

  /// The stay of each visited reel, in microseconds (the stays of a reel are added).
  final Map<String, int> _stays = {};

  /// The reels that were the current reel for [seenAfter] or more in one visit.
  final Set<String> _seen = {};

  /// The time of the visit of the current reel, in microseconds.
  int _visit = 0;

  /// The reels that the user left, the one left last at the end. A reel that the user leaves
  /// again moves to the end.
  final List<String> _left = [];
  DateTime? _idleSince;

  /// Add the time since the last mark to the elapsed time and to the stay of the current reel.
  void _flush() {
    final t = _now();
    if (_active) {
      final d = t.difference(_mark);
      if (!d.isNegative) {
        _elapsed += d;
        final c = _current;
        if (c != null) {
          _stays[c] = (_stays[c] ?? 0) + d.inMicroseconds;
          _visit += d.inMicroseconds;
          if (_visit >= seenAfter.inMicroseconds) _seen.add(c);
        }
      }
    }
    _mark = t;
  }

  /// The feed is on the screen and the app is in front ([on]), or not.
  void setActive(bool on) {
    if (on == _active) return;
    _flush();
    _active = on;
    if (!on) _idleSince = _now();
    notifyListeners();
  }

  bool get active => _active;

  /// [reelId] is now the current reel, or null if no reel is on the screen. The reel that was
  /// the current reel is left. A reel is visited when it becomes the current reel.
  void showReel(String? reelId) {
    if (reelId == _current) return;
    _flush();
    final old = _current;
    if (old != null) {
      _left.remove(old);
      _left.add(old);
    }
    _current = reelId;
    _visit = 0;
    if (reelId != null) _stays.putIfAbsent(reelId, () => 0);
    notifyListeners();
  }

  /// Make the counts up to now. The screen calls it on a timer, to show the time.
  void tick() {
    _flush();
    notifyListeners();
  }

  /// The time in the feed, with the feed on the screen and the app in front.
  Duration get elapsed {
    _flush();
    return _elapsed;
  }

  /// The reels that were the current reel for [seenAfter] or more in one visit. A reel counts
  /// one time.
  int get reelsSeen {
    _flush();
    return _seen.length;
  }

  /// The attention of one reel, from 0 to 1 (section 7, rule 3).
  double _attentionOf(String id) =>
      ((_stays[id] ?? 0) / reference.inMicroseconds).clamp(0.0, 1.0).toDouble();

  /// The attention in percent, from 0 to 100: the mean of the last [window] reels that the
  /// user has left. Null when the user has left no reel. The current reel is not in it.
  int? get attention {
    _flush();
    // A reel that is the current reel is not a left reel, also if the user left it before.
    final left = [for (final id in _left) if (id != _current) id];
    if (left.isEmpty) return null;
    final last = left.length > window ? left.sublist(left.length - window) : left;
    final mean = last.map(_attentionOf).reduce((a, b) => a + b) / last.length;
    return (mean * 100).round();
  }

  /// This session can go on: the feed was on the screen less than [keepFor] ago, or is now.
  bool canResume() {
    final since = _idleSince;
    return _active || since == null || _now().difference(since) < keepFor;
  }

  /// The text of the time: `m:ss`, and `h:mm:ss` from one hour (section 7, "Format").
  static String formatElapsed(Duration d) {
    final s = d.inSeconds;
    final h = s ~/ 3600;
    final m = (s % 3600) ~/ 60;
    final sec = s % 60;
    final ss = sec.toString().padLeft(2, '0');
    return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$ss' : '$m:$ss';
  }
}

/// The sessions of the app, one for each instance, in memory while the app runs. [open]
/// gives the session of the instance if it can go on, and a new one if not (section 7).
class ReelsSessions {
  ReelsSessions({DateTime Function()? now}) : _now = now ?? DateTime.now;

  final DateTime Function() _now;
  final Map<String, ReelsSession> _sessions = {};

  ReelsSession open(String instanceKey) {
    final old = _sessions[instanceKey];
    if (old != null && old.canResume()) return old;
    old?.dispose();
    return _sessions[instanceKey] = ReelsSession(now: _now);
  }
}
