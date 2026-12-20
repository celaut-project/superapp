import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:video_player/video_player.dart';

/// The platforms where `video_player` has an implementation: Android, iOS and macOS. Linux has
/// none, so the feed shows the poster there (see `defaultReelVideoBuilder`).
bool get reelVideoPlayerAvailable => !kIsWeb && (Platform.isAndroid || Platform.isIOS || Platform.isMacOS);

/// Plays the video [file] of a reel page (`docs/celaut/reels.md`, section 7, "Video"). The file is
/// local: the client has read it and checked its hash. The widget draws nothing until the video is
/// ready, and nothing if it cannot play it: the poster under it stays visible.
///
/// [playing], [muted] and [loop] come from the screen. A video always starts with no sound unless
/// [muted] is false.
class ReelVideoPlayer extends StatefulWidget {
  const ReelVideoPlayer({
    super.key,
    required this.file,
    required this.playing,
    required this.muted,
    required this.loop,
  });

  final File file;
  final bool playing;
  final bool muted;
  final bool loop;

  @override
  State<ReelVideoPlayer> createState() => _ReelVideoPlayerState();
}

class _ReelVideoPlayerState extends State<ReelVideoPlayer> {
  late final VideoPlayerController _controller = VideoPlayerController.file(
    widget.file,
    // A reel must not take the audio focus from the music of the user.
    videoPlayerOptions: VideoPlayerOptions(mixWithOthers: true),
  );
  bool _ready = false;

  @override
  void initState() {
    super.initState();
    _init();
  }

  Future<void> _init() async {
    try {
      await _controller.initialize();
    } catch (_) {
      // The file cannot be played: the poster stays.
      return;
    }
    if (!mounted) return;
    setState(() => _ready = true);
    await _apply();
  }

  Future<void> _apply() async {
    if (!_ready || !mounted) return;
    try {
      await _controller.setLooping(widget.loop);
      await _controller.setVolume(widget.muted ? 0 : 1);
      if (widget.playing) {
        await _controller.play();
      } else {
        await _controller.pause();
      }
    } catch (_) {
      // A player that fails after it started: the user can tap to try again.
    }
  }

  @override
  void didUpdateWidget(ReelVideoPlayer old) {
    super.didUpdateWidget(old);
    if (old.playing != widget.playing || old.muted != widget.muted || old.loop != widget.loop) _apply();
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (!_ready) return const SizedBox.shrink();
    final size = _controller.value.size;
    if (size.isEmpty) return const SizedBox.shrink();
    return SizedBox.expand(
      child: FittedBox(
        fit: BoxFit.contain,
        child: SizedBox(width: size.width, height: size.height, child: VideoPlayer(_controller)),
      ),
    );
  }
}
