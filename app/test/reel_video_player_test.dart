import 'dart:io';

import 'package:argus_wallet/ui/celaut/reel_video_player.dart';
import 'package:flutter/services.dart' show PlatformException;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plugin_platform_interface/plugin_platform_interface.dart';
import 'package:video_player_platform_interface/video_player_platform_interface.dart';

/// A `video_player` platform in memory: it keeps the calls, and plays nothing.
class _FakePlatform extends VideoPlayerPlatform with MockPlatformInterfaceMixin {
  final calls = <String>[];
  bool failInit = false;

  @override
  Future<void> init() async {}

  @override
  Future<int?> createWithOptions(VideoCreationOptions options) async {
    calls.add('create');
    return 1;
  }

  /// The events come when the controller listens, as the first event of a real player.
  @override
  Stream<VideoEvent> videoEventsFor(int playerId) async* {
    if (failInit) throw PlatformException(code: 'bad', message: 'cannot play');
    yield VideoEvent(
      eventType: VideoEventType.initialized,
      duration: const Duration(seconds: 5),
      size: const Size(1080, 1920),
    );
  }

  @override
  Future<void> setMixWithOthers(bool mixWithOthers) async => calls.add('mix:$mixWithOthers');

  @override
  Future<void> setLooping(int playerId, bool looping) async => calls.add('loop:$looping');

  @override
  Future<void> setVolume(int playerId, double volume) async => calls.add('volume:$volume');

  @override
  Future<void> play(int playerId) async => calls.add('play');

  @override
  Future<void> pause(int playerId) async => calls.add('pause');

  @override
  Future<Duration> getPosition(int playerId) async => Duration.zero;

  @override
  Future<void> dispose(int playerId) async => calls.add('dispose');

  @override
  Widget buildView(int playerId) => const SizedBox(key: Key('fake-video-view'));
}

void main() {
  late _FakePlatform platform;
  late VideoPlayerPlatform old;
  final file = File('/tmp/none.video');

  setUp(() {
    old = VideoPlayerPlatform.instance;
    platform = _FakePlatform();
    VideoPlayerPlatform.instance = platform;
  });
  tearDown(() => VideoPlayerPlatform.instance = old);

  /// Let the futures of the player run: they use the real event loop.
  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    await tester.pump();
  }

  Widget app({required bool playing, required bool muted}) => Directionality(
        textDirection: TextDirection.ltr,
        child: SizedBox(
          width: 360,
          height: 640,
          child: ReelVideoPlayer(file: file, playing: playing, muted: muted, loop: true),
        ),
      );

  testWidgets('it draws nothing until the video is ready, then the video', (tester) async {
    await tester.pumpWidget(app(playing: true, muted: true));
    expect(find.byKey(const Key('fake-video-view')), findsNothing);
    await settle(tester);
    expect(find.byKey(const Key('fake-video-view')), findsOneWidget);
  });

  testWidgets('it plays with no sound, in a loop, when it is told to (test 31)', (tester) async {
    await tester.pumpWidget(app(playing: true, muted: true));
    await settle(tester);
    expect(platform.calls, containsAllInOrder(['mix:true', 'create', 'loop:true', 'volume:0.0', 'play']));
  });

  testWidgets('it pauses, and the sound button turns the sound on and off (test 32)', (tester) async {
    await tester.pumpWidget(app(playing: true, muted: true));
    await settle(tester);
    platform.calls.clear();
    await tester.pumpWidget(app(playing: true, muted: false));
    await settle(tester);
    expect(platform.calls, contains('volume:1.0'));
    platform.calls.clear();
    await tester.pumpWidget(app(playing: false, muted: false));
    await settle(tester);
    expect(platform.calls, contains('pause'));
    expect(platform.calls, isNot(contains('play')));
  });

  testWidgets('a video that cannot play draws nothing, and the poster under it stays', (tester) async {
    platform.failInit = true;
    await tester.pumpWidget(app(playing: true, muted: true));
    await settle(tester);
    expect(find.byKey(const Key('fake-video-view')), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('it releases the player when it leaves the screen', (tester) async {
    await tester.pumpWidget(app(playing: true, muted: true));
    await settle(tester);
    await tester.pumpWidget(const SizedBox());
    await settle(tester);
    expect(platform.calls, contains('dispose'));
  });
}
