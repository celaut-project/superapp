import 'package:flutter_test/flutter_test.dart';
import 'package:argus_wallet/celaut/reels_session.dart';

class _Clock {
  DateTime t = DateTime.utc(2026, 12, 20, 12);
  DateTime now() => t;
  void pass(Duration d) => t = t.add(d);
}

void main() {
  late _Clock clock;
  late ReelsSession s;

  setUp(() {
    clock = _Clock();
    s = ReelsSession(now: clock.now);
  });

  /// Be on [id] for [d], with the feed on the screen.
  void stay(String id, Duration d) {
    s.showReel(id);
    clock.pass(d);
  }

  test('reels seen: 1 second or more, one time for each reel (tests 25, 29a)', () {
    s.setActive(true);
    stay('a', const Duration(seconds: 2));
    stay('b', const Duration(seconds: 2));
    stay('c', const Duration(seconds: 2));
    stay('a', const Duration(seconds: 2));
    expect(s.reelsSeen, 3);

    s = ReelsSession(now: clock.now)..setActive(true);
    for (final id in ['a', 'b', 'c', 'd', 'e']) {
      stay(id, const Duration(milliseconds: 300));
    }
    expect(s.reelsSeen, 0);
  });

  test('a reel is seen when one visit lasts 1 second, not when short visits add up to it', () {
    s.setActive(true);
    // Two visits of 0.6 s to the reel a: it was never current for 1 s.
    stay('a', const Duration(milliseconds: 600));
    stay('b', const Duration(milliseconds: 600));
    stay('a', const Duration(milliseconds: 600));
    stay('b', const Duration(milliseconds: 100));
    expect(s.reelsSeen, 0);
    // One visit of 1 s counts, and the reel counts one time.
    stay('a', const Duration(seconds: 1));
    stay('b', const Duration(milliseconds: 100));
    stay('a', const Duration(seconds: 3));
    expect(s.reelsSeen, 1);
  });

  test('the time runs only while the feed is active (tests 29b, 29m)', () {
    s.setActive(true);
    stay('a', const Duration(seconds: 5));
    s.setActive(false);
    clock.pass(const Duration(minutes: 5));
    expect(s.elapsed, const Duration(seconds: 5));
    s.setActive(true);
    clock.pass(const Duration(seconds: 3));
    expect(s.elapsed, const Duration(seconds: 8));
    s.showReel('b');
    expect(s.attention, 80); // a stayed 5 s + 3 s = 8 s
  });

  test('attention is 100 % after 10 s or more (29h) and the mean of the left reels (29i)', () {
    s.setActive(true);
    stay('a', const Duration(seconds: 12));
    stay('b', const Duration(seconds: 5));
    stay('c', Duration.zero);
    stay('d', const Duration(seconds: 30)); // current: not in the mean yet
    // Left: a 100 %, b 50 %, c 0 %.
    expect(s.attention, 50);
  });

  test('attention shows nothing with no left reel (29k)', () {
    s.setActive(true);
    expect(s.attention, isNull);
    stay('a', const Duration(seconds: 3));
    expect(s.attention, isNull);
  });

  test('attention counts the last 10 left reels only (29j)', () {
    s.setActive(true);
    for (var i = 0; i < 5; i++) {
      stay('fast$i', Duration.zero);
    }
    for (var i = 0; i < 10; i++) {
      stay('slow$i', const Duration(seconds: 10));
    }
    stay('now', const Duration(seconds: 1));
    expect(s.attention, 100);
  });

  test('the stays of a reel are added when the user comes back (29l)', () {
    s.setActive(true);
    stay('a', const Duration(seconds: 4));
    stay('b', const Duration(seconds: 10));
    stay('a', const Duration(seconds: 4));
    stay('b', const Duration(seconds: 1));
    // a: 8 s = 80 %. b is current. Left: a only.
    expect(s.attention, 80);
    stay('a', const Duration(seconds: 20));
    stay('c', Duration.zero);
    // a is capped at 100 %, b stayed 11 s = 100 %.
    expect(s.attention, 100);
  });

  test('a fast flick lowers the attention', () {
    s.setActive(true);
    stay('a', const Duration(milliseconds: 200));
    stay('b', Duration.zero);
    expect(s.attention, 2);
  });

  test('formatElapsed uses m:ss and h:mm:ss', () {
    expect(ReelsSession.formatElapsed(Duration.zero), '0:00');
    expect(ReelsSession.formatElapsed(const Duration(minutes: 14, seconds: 5)), '14:05');
    expect(ReelsSession.formatElapsed(const Duration(hours: 1, minutes: 2, seconds: 3)), '1:02:03');
  });

  test('a session goes on after 2 minutes and starts again after 11 (29c)', () {
    final sessions = ReelsSessions(now: clock.now);
    final first = sessions.open('inst');
    first.setActive(true);
    first.showReel('a');
    clock.pass(const Duration(seconds: 5));
    first.setActive(false);

    clock.pass(const Duration(minutes: 2));
    final again = sessions.open('inst');
    expect(identical(again, first), isTrue);
    expect(again.elapsed, const Duration(seconds: 5));

    again.setActive(true);
    again.setActive(false);
    clock.pass(const Duration(minutes: 11));
    final fresh = sessions.open('inst');
    expect(identical(fresh, first), isFalse);
    expect(fresh.reelsSeen, 0);
    expect(fresh.elapsed, Duration.zero);
    expect(fresh.attention, isNull);

    // Another instance has its own session.
    expect(identical(sessions.open('other'), fresh), isFalse);
  });
}
