// This is a generated file - do not edit.
//
// Generated from reels.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports

import 'dart:core' as $core;

import 'package:fixnum/fixnum.dart' as $fixnum;
import 'package:protobuf/protobuf.dart' as $pb;

import 'chat.pb.dart' as $1;
import 'reels.pbenum.dart';

export 'package:protobuf/protobuf.dart' show GeneratedMessageGenericExtensions;

export 'reels.pbenum.dart';

class ReelsWatchRequest extends $pb.GeneratedMessage {
  factory ReelsWatchRequest() => ReelsWatchRequest._();

  ReelsWatchRequest._();

  factory ReelsWatchRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelsWatchRequest()..mergeFromBuffer(data, registry);
  factory ReelsWatchRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelsWatchRequest()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReelsWatchRequest',
      createEmptyInstance: ReelsWatchRequest.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelsWatchRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelsWatchRequest copyWith(void Function(ReelsWatchRequest) updates) =>
      super.copyWith((message) => updates(message as ReelsWatchRequest))
          as ReelsWatchRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReelsWatchRequest() / ReelsWatchRequest.new instead')
  static ReelsWatchRequest create() => ReelsWatchRequest._();
  static $pb.GeneratedMessage $_createMessage() => ReelsWatchRequest._();
  @$core.override
  ReelsWatchRequest createEmptyInstance() => ReelsWatchRequest._();
  @$core.pragma('dart2js:noInline')
  static ReelsWatchRequest getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<ReelsWatchRequest>(
          ReelsWatchRequest.$_createMessage);
  static ReelsWatchRequest? _defaultInstance;
}

enum FeedEvent_Event {
  feed,
  reelsAdded,
  reelsRemoved,
  reelMoved,
  reelChanged,
  notSet
}

class FeedEvent extends $pb.GeneratedMessage {
  factory FeedEvent({
    $fixnum.Int64? version,
    $core.String? feedId,
    Feed? feed,
    ReelsAdded? reelsAdded,
    ReelsRemoved? reelsRemoved,
    ReelMoved? reelMoved,
    ReelChanged? reelChanged,
  }) {
    final result = FeedEvent._();
    if (version != null) result.version = version;
    if (feedId != null) result.feedId = feedId;
    if (feed != null) result.feed = feed;
    if (reelsAdded != null) result.reelsAdded = reelsAdded;
    if (reelsRemoved != null) result.reelsRemoved = reelsRemoved;
    if (reelMoved != null) result.reelMoved = reelMoved;
    if (reelChanged != null) result.reelChanged = reelChanged;
    return result;
  }

  FeedEvent._();

  factory FeedEvent.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      FeedEvent()..mergeFromBuffer(data, registry);
  factory FeedEvent.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      FeedEvent()..mergeFromJson(json, registry);

  static const $core.Map<$core.int, FeedEvent_Event> _FeedEvent_EventByTag = {
    3: FeedEvent_Event.feed,
    4: FeedEvent_Event.reelsAdded,
    5: FeedEvent_Event.reelsRemoved,
    6: FeedEvent_Event.reelMoved,
    7: FeedEvent_Event.reelChanged,
    0: FeedEvent_Event.notSet
  };
  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'FeedEvent',
      createEmptyInstance: FeedEvent.$_createMessage)
    ..oo(0, [3, 4, 5, 6, 7])
    ..a<$fixnum.Int64>(1, _omitFieldNames ? '' : 'version', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(2, _omitFieldNames ? '' : 'feedId')
    ..aOM<Feed>(3, _omitFieldNames ? '' : 'feed',
        subBuilder: Feed.$_createMessage)
    ..aOM<ReelsAdded>(4, _omitFieldNames ? '' : 'reelsAdded',
        subBuilder: ReelsAdded.$_createMessage)
    ..aOM<ReelsRemoved>(5, _omitFieldNames ? '' : 'reelsRemoved',
        subBuilder: ReelsRemoved.$_createMessage)
    ..aOM<ReelMoved>(6, _omitFieldNames ? '' : 'reelMoved',
        subBuilder: ReelMoved.$_createMessage)
    ..aOM<ReelChanged>(7, _omitFieldNames ? '' : 'reelChanged',
        subBuilder: ReelChanged.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FeedEvent clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FeedEvent copyWith(void Function(FeedEvent) updates) =>
      super.copyWith((message) => updates(message as FeedEvent)) as FeedEvent;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use FeedEvent() / FeedEvent.new instead')
  static FeedEvent create() => FeedEvent._();
  static $pb.GeneratedMessage $_createMessage() => FeedEvent._();
  @$core.override
  FeedEvent createEmptyInstance() => FeedEvent._();
  @$core.pragma('dart2js:noInline')
  static FeedEvent getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<FeedEvent>(FeedEvent.$_createMessage);
  static FeedEvent? _defaultInstance;

  @$pb.TagNumber(3)
  @$pb.TagNumber(4)
  @$pb.TagNumber(5)
  @$pb.TagNumber(6)
  @$pb.TagNumber(7)
  FeedEvent_Event whichEvent() => _FeedEvent_EventByTag[$_whichOneof(0)]!;
  @$pb.TagNumber(3)
  @$pb.TagNumber(4)
  @$pb.TagNumber(5)
  @$pb.TagNumber(6)
  @$pb.TagNumber(7)
  void clearEvent() => $_clearField($_whichOneof(0));

  /// Versión del estado después de este evento. Crece con cada cambio y nunca
  /// baja durante la vida de la instancia. El cliente ignora un evento cuya
  /// versión no es mayor que la suya.
  @$pb.TagNumber(1)
  $fixnum.Int64 get version => $_getI64(0);
  @$pb.TagNumber(1)
  set version($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasVersion() => $_has(0);
  @$pb.TagNumber(1)
  void clearVersion() => $_clearField(1);

  /// El feed al que se aplica el evento. En `feed`, es Feed.feed_id.
  @$pb.TagNumber(2)
  $core.String get feedId => $_getSZ(1);
  @$pb.TagNumber(2)
  set feedId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasFeedId() => $_has(1);
  @$pb.TagNumber(2)
  void clearFeedId() => $_clearField(2);

  /// Reemplaza todo el estado: el primer evento de Watch, un feed nuevo, o
  /// una recarga del mismo feed.
  @$pb.TagNumber(3)
  Feed get feed => $_getN(2);
  @$pb.TagNumber(3)
  set feed(Feed value) => $_setField(3, value);
  @$pb.TagNumber(3)
  $core.bool hasFeed() => $_has(2);
  @$pb.TagNumber(3)
  void clearFeed() => $_clearField(3);
  @$pb.TagNumber(3)
  Feed ensureFeed() => $_ensure(2);

  /// Añade reels.
  @$pb.TagNumber(4)
  ReelsAdded get reelsAdded => $_getN(3);
  @$pb.TagNumber(4)
  set reelsAdded(ReelsAdded value) => $_setField(4, value);
  @$pb.TagNumber(4)
  $core.bool hasReelsAdded() => $_has(3);
  @$pb.TagNumber(4)
  void clearReelsAdded() => $_clearField(4);
  @$pb.TagNumber(4)
  ReelsAdded ensureReelsAdded() => $_ensure(3);

  /// Quita reels.
  @$pb.TagNumber(5)
  ReelsRemoved get reelsRemoved => $_getN(4);
  @$pb.TagNumber(5)
  set reelsRemoved(ReelsRemoved value) => $_setField(5, value);
  @$pb.TagNumber(5)
  $core.bool hasReelsRemoved() => $_has(4);
  @$pb.TagNumber(5)
  void clearReelsRemoved() => $_clearField(5);
  @$pb.TagNumber(5)
  ReelsRemoved ensureReelsRemoved() => $_ensure(4);

  /// Mueve un reel.
  @$pb.TagNumber(6)
  ReelMoved get reelMoved => $_getN(5);
  @$pb.TagNumber(6)
  set reelMoved(ReelMoved value) => $_setField(6, value);
  @$pb.TagNumber(6)
  $core.bool hasReelMoved() => $_has(5);
  @$pb.TagNumber(6)
  void clearReelMoved() => $_clearField(6);
  @$pb.TagNumber(6)
  ReelMoved ensureReelMoved() => $_ensure(5);

  /// Reemplaza un reel que ya está en el feed (mismo reel_id).
  @$pb.TagNumber(7)
  ReelChanged get reelChanged => $_getN(6);
  @$pb.TagNumber(7)
  set reelChanged(ReelChanged value) => $_setField(7, value);
  @$pb.TagNumber(7)
  $core.bool hasReelChanged() => $_has(6);
  @$pb.TagNumber(7)
  void clearReelChanged() => $_clearField(7);
  @$pb.TagNumber(7)
  ReelChanged ensureReelChanged() => $_ensure(6);
}

class ReelsAdded extends $pb.GeneratedMessage {
  factory ReelsAdded({
    $core.Iterable<Reel>? reels,
    $core.String? beforeReelId,
  }) {
    final result = ReelsAdded._();
    if (reels != null) result.reels.addAll(reels);
    if (beforeReelId != null) result.beforeReelId = beforeReelId;
    return result;
  }

  ReelsAdded._();

  factory ReelsAdded.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelsAdded()..mergeFromBuffer(data, registry);
  factory ReelsAdded.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelsAdded()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReelsAdded',
      createEmptyInstance: ReelsAdded.$_createMessage)
    ..pPM<Reel>(1, _omitFieldNames ? '' : 'reels',
        subBuilder: Reel.$_createMessage)
    ..aOS(2, _omitFieldNames ? '' : 'beforeReelId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelsAdded clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelsAdded copyWith(void Function(ReelsAdded) updates) =>
      super.copyWith((message) => updates(message as ReelsAdded)) as ReelsAdded;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReelsAdded() / ReelsAdded.new instead')
  static ReelsAdded create() => ReelsAdded._();
  static $pb.GeneratedMessage $_createMessage() => ReelsAdded._();
  @$core.override
  ReelsAdded createEmptyInstance() => ReelsAdded._();
  @$core.pragma('dart2js:noInline')
  static ReelsAdded getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ReelsAdded>(ReelsAdded.$_createMessage);
  static ReelsAdded? _defaultInstance;

  /// Los reels nuevos, en orden. Un reel_id que ya está en el feed se ignora.
  @$pb.TagNumber(1)
  $pb.PbList<Reel> get reels => $_getList(0);

  /// Los reels van antes de este reel. Ausente, o un reel_id que no está: al
  /// final del feed.
  @$pb.TagNumber(2)
  $core.String get beforeReelId => $_getSZ(1);
  @$pb.TagNumber(2)
  set beforeReelId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasBeforeReelId() => $_has(1);
  @$pb.TagNumber(2)
  void clearBeforeReelId() => $_clearField(2);
}

class ReelsRemoved extends $pb.GeneratedMessage {
  factory ReelsRemoved({
    $core.Iterable<$core.String>? reelIds,
  }) {
    final result = ReelsRemoved._();
    if (reelIds != null) result.reelIds.addAll(reelIds);
    return result;
  }

  ReelsRemoved._();

  factory ReelsRemoved.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelsRemoved()..mergeFromBuffer(data, registry);
  factory ReelsRemoved.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelsRemoved()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReelsRemoved',
      createEmptyInstance: ReelsRemoved.$_createMessage)
    ..pPS(1, _omitFieldNames ? '' : 'reelIds')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelsRemoved clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelsRemoved copyWith(void Function(ReelsRemoved) updates) =>
      super.copyWith((message) => updates(message as ReelsRemoved))
          as ReelsRemoved;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReelsRemoved() / ReelsRemoved.new instead')
  static ReelsRemoved create() => ReelsRemoved._();
  static $pb.GeneratedMessage $_createMessage() => ReelsRemoved._();
  @$core.override
  ReelsRemoved createEmptyInstance() => ReelsRemoved._();
  @$core.pragma('dart2js:noInline')
  static ReelsRemoved getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<ReelsRemoved>(
          ReelsRemoved.$_createMessage);
  static ReelsRemoved? _defaultInstance;

  /// Los reels que salen. Un reel_id que no está se ignora.
  @$pb.TagNumber(1)
  $pb.PbList<$core.String> get reelIds => $_getList(0);
}

class ReelMoved extends $pb.GeneratedMessage {
  factory ReelMoved({
    $core.String? reelId,
    $core.String? beforeReelId,
  }) {
    final result = ReelMoved._();
    if (reelId != null) result.reelId = reelId;
    if (beforeReelId != null) result.beforeReelId = beforeReelId;
    return result;
  }

  ReelMoved._();

  factory ReelMoved.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelMoved()..mergeFromBuffer(data, registry);
  factory ReelMoved.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelMoved()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReelMoved',
      createEmptyInstance: ReelMoved.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'reelId')
    ..aOS(2, _omitFieldNames ? '' : 'beforeReelId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelMoved clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelMoved copyWith(void Function(ReelMoved) updates) =>
      super.copyWith((message) => updates(message as ReelMoved)) as ReelMoved;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReelMoved() / ReelMoved.new instead')
  static ReelMoved create() => ReelMoved._();
  static $pb.GeneratedMessage $_createMessage() => ReelMoved._();
  @$core.override
  ReelMoved createEmptyInstance() => ReelMoved._();
  @$core.pragma('dart2js:noInline')
  static ReelMoved getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ReelMoved>(ReelMoved.$_createMessage);
  static ReelMoved? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get reelId => $_getSZ(0);
  @$pb.TagNumber(1)
  set reelId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasReelId() => $_has(0);
  @$pb.TagNumber(1)
  void clearReelId() => $_clearField(1);

  /// El reel va antes de este reel. Ausente, o un reel_id que no está: al
  /// final del feed.
  @$pb.TagNumber(2)
  $core.String get beforeReelId => $_getSZ(1);
  @$pb.TagNumber(2)
  set beforeReelId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasBeforeReelId() => $_has(1);
  @$pb.TagNumber(2)
  void clearBeforeReelId() => $_clearField(2);
}

class ReelChanged extends $pb.GeneratedMessage {
  factory ReelChanged({
    Reel? reel,
  }) {
    final result = ReelChanged._();
    if (reel != null) result.reel = reel;
    return result;
  }

  ReelChanged._();

  factory ReelChanged.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelChanged()..mergeFromBuffer(data, registry);
  factory ReelChanged.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelChanged()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReelChanged',
      createEmptyInstance: ReelChanged.$_createMessage)
    ..aOM<Reel>(1, _omitFieldNames ? '' : 'reel',
        subBuilder: Reel.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelChanged clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelChanged copyWith(void Function(ReelChanged) updates) =>
      super.copyWith((message) => updates(message as ReelChanged))
          as ReelChanged;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReelChanged() / ReelChanged.new instead')
  static ReelChanged create() => ReelChanged._();
  static $pb.GeneratedMessage $_createMessage() => ReelChanged._();
  @$core.override
  ReelChanged createEmptyInstance() => ReelChanged._();
  @$core.pragma('dart2js:noInline')
  static ReelChanged getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<ReelChanged>(
          ReelChanged.$_createMessage);
  static ReelChanged? _defaultInstance;

  @$pb.TagNumber(1)
  Reel get reel => $_getN(0);
  @$pb.TagNumber(1)
  set reel(Reel value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasReel() => $_has(0);
  @$pb.TagNumber(1)
  void clearReel() => $_clearField(1);
  @$pb.TagNumber(1)
  Reel ensureReel() => $_ensure(0);
}

class Feed extends $pb.GeneratedMessage {
  factory Feed({
    $core.String? feedId,
    $core.String? title,
    $core.Iterable<Reel>? reels,
    $core.String? endText,
    $core.bool? hasMore,
  }) {
    final result = Feed._();
    if (feedId != null) result.feedId = feedId;
    if (title != null) result.title = title;
    if (reels != null) result.reels.addAll(reels);
    if (endText != null) result.endText = endText;
    if (hasMore != null) result.hasMore = hasMore;
    return result;
  }

  Feed._();

  factory Feed.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Feed()..mergeFromBuffer(data, registry);
  factory Feed.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Feed()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Feed',
      createEmptyInstance: Feed.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'feedId')
    ..aOS(2, _omitFieldNames ? '' : 'title')
    ..pPM<Reel>(3, _omitFieldNames ? '' : 'reels',
        subBuilder: Reel.$_createMessage)
    ..aOS(4, _omitFieldNames ? '' : 'endText')
    ..aOB(5, _omitFieldNames ? '' : 'hasMore')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Feed clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Feed copyWith(void Function(Feed) updates) =>
      super.copyWith((message) => updates(message as Feed)) as Feed;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Feed() / Feed.new instead')
  static Feed create() => Feed._();
  static $pb.GeneratedMessage $_createMessage() => Feed._();
  @$core.override
  Feed createEmptyInstance() => Feed._();
  @$core.pragma('dart2js:noInline')
  static Feed getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Feed>(Feed.$_createMessage);
  static Feed? _defaultInstance;

  /// Nombre del feed. 1 a 64 caracteres: A-Z, a-z, 0-9, - y _. Vacío: no hay
  /// feed (el servicio no tiene nada que mostrar todavía).
  @$pb.TagNumber(1)
  $core.String get feedId => $_getSZ(0);
  @$pb.TagNumber(1)
  set feedId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasFeedId() => $_has(0);
  @$pb.TagNumber(1)
  void clearFeedId() => $_clearField(1);

  /// Título del feed para el usuario. Una línea.
  @$pb.TagNumber(2)
  $core.String get title => $_getSZ(1);
  @$pb.TagNumber(2)
  set title($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasTitle() => $_has(1);
  @$pb.TagNumber(2)
  void clearTitle() => $_clearField(2);

  /// Los reels, en el orden en que el usuario los ve.
  @$pb.TagNumber(3)
  $pb.PbList<Reel> get reels => $_getList(2);

  /// Texto para el final del feed, cuando el usuario llega al último reel y
  /// desliza hacia delante y el servicio no tiene más (has_more es false).
  @$pb.TagNumber(4)
  $core.String get endText => $_getSZ(3);
  @$pb.TagNumber(4)
  set endText($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasEndText() => $_has(3);
  @$pb.TagNumber(4)
  void clearEndText() => $_clearField(4);

  /// true: el servicio añadirá más reels (un feed sin fin). Al llegar al último
  /// reel el cliente espera y muestra que carga, en vez del final. El servicio
  /// puede quitar los reels viejos (reels_removed) para que el feed no pase de
  /// 200 reels.
  @$pb.TagNumber(5)
  $core.bool get hasMore => $_getBF(4);
  @$pb.TagNumber(5)
  set hasMore($core.bool value) => $_setBool(4, value);
  @$pb.TagNumber(5)
  $core.bool hasHasMore() => $_has(4);
  @$pb.TagNumber(5)
  void clearHasMore() => $_clearField(5);
}

class Reel extends $pb.GeneratedMessage {
  factory Reel({
    $core.String? reelId,
    $core.Iterable<ReelPage>? pages,
    $core.String? title,
    $core.String? author,
    Vote? myVote,
    ReelTone? tone,
  }) {
    final result = Reel._();
    if (reelId != null) result.reelId = reelId;
    if (pages != null) result.pages.addAll(pages);
    if (title != null) result.title = title;
    if (author != null) result.author = author;
    if (myVote != null) result.myVote = myVote;
    if (tone != null) result.tone = tone;
    return result;
  }

  Reel._();

  factory Reel.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Reel()..mergeFromBuffer(data, registry);
  factory Reel.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Reel()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Reel',
      createEmptyInstance: Reel.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'reelId')
    ..pPM<ReelPage>(2, _omitFieldNames ? '' : 'pages',
        subBuilder: ReelPage.$_createMessage)
    ..aOS(3, _omitFieldNames ? '' : 'title')
    ..aOS(4, _omitFieldNames ? '' : 'author')
    ..aE<Vote>(5, _omitFieldNames ? '' : 'myVote', enumValues: Vote.values)
    ..aE<ReelTone>(6, _omitFieldNames ? '' : 'tone',
        enumValues: ReelTone.values)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Reel clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Reel copyWith(void Function(Reel) updates) =>
      super.copyWith((message) => updates(message as Reel)) as Reel;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Reel() / Reel.new instead')
  static Reel create() => Reel._();
  static $pb.GeneratedMessage $_createMessage() => Reel._();
  @$core.override
  Reel createEmptyInstance() => Reel._();
  @$core.pragma('dart2js:noInline')
  static Reel getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Reel>(Reel.$_createMessage);
  static Reel? _defaultInstance;

  /// Nombre del reel. 1 a 64 caracteres: A-Z, a-z, 0-9, - y _. Único en el
  /// feed y estable: no cambia cuando el servicio recarga el feed.
  @$pb.TagNumber(1)
  $core.String get reelId => $_getSZ(0);
  @$pb.TagNumber(1)
  set reelId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasReelId() => $_has(0);
  @$pb.TagNumber(1)
  void clearReelId() => $_clearField(1);

  /// Las páginas, en orden. 1 a 10. El usuario pasa de una a otra deslizando
  /// en horizontal. Un reel sin páginas válidas no se muestra.
  @$pb.TagNumber(2)
  $pb.PbList<ReelPage> get pages => $_getList(1);

  /// Título del reel. Una línea, 256 bytes o menos.
  @$pb.TagNumber(3)
  $core.String get title => $_getSZ(2);
  @$pb.TagNumber(3)
  set title($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasTitle() => $_has(2);
  @$pb.TagNumber(3)
  void clearTitle() => $_clearField(3);

  /// Autor o fuente. Una línea, 64 bytes o menos.
  @$pb.TagNumber(4)
  $core.String get author => $_getSZ(3);
  @$pb.TagNumber(4)
  set author($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasAuthor() => $_has(3);
  @$pb.TagNumber(4)
  void clearAuthor() => $_clearField(4);

  /// El voto de este usuario que el servicio tiene ahora.
  @$pb.TagNumber(5)
  Vote get myVote => $_getN(4);
  @$pb.TagNumber(5)
  set myVote(Vote value) => $_setField(5, value);
  @$pb.TagNumber(5)
  $core.bool hasMyVote() => $_has(4);
  @$pb.TagNumber(5)
  void clearMyVote() => $_clearField(5);

  /// Color del reel, por su papel: el borde y el fondo de las páginas de
  /// texto.
  @$pb.TagNumber(6)
  ReelTone get tone => $_getN(5);
  @$pb.TagNumber(6)
  set tone(ReelTone value) => $_setField(6, value);
  @$pb.TagNumber(6)
  $core.bool hasTone() => $_has(5);
  @$pb.TagNumber(6)
  void clearTone() => $_clearField(6);
}

enum ReelPage_Content { video, image, text, notSet }

class ReelPage extends $pb.GeneratedMessage {
  factory ReelPage({
    VideoContent? video,
    $1.ImageContent? image,
    ReelText? text,
    $core.String? caption,
  }) {
    final result = ReelPage._();
    if (video != null) result.video = video;
    if (image != null) result.image = image;
    if (text != null) result.text = text;
    if (caption != null) result.caption = caption;
    return result;
  }

  ReelPage._();

  factory ReelPage.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelPage()..mergeFromBuffer(data, registry);
  factory ReelPage.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelPage()..mergeFromJson(json, registry);

  static const $core.Map<$core.int, ReelPage_Content> _ReelPage_ContentByTag = {
    1: ReelPage_Content.video,
    2: ReelPage_Content.image,
    3: ReelPage_Content.text,
    0: ReelPage_Content.notSet
  };
  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReelPage',
      createEmptyInstance: ReelPage.$_createMessage)
    ..oo(0, [1, 2, 3])
    ..aOM<VideoContent>(1, _omitFieldNames ? '' : 'video',
        subBuilder: VideoContent.$_createMessage)
    ..aOM<$1.ImageContent>(2, _omitFieldNames ? '' : 'image',
        subBuilder: $1.ImageContent.$_createMessage)
    ..aOM<ReelText>(3, _omitFieldNames ? '' : 'text',
        subBuilder: ReelText.$_createMessage)
    ..aOS(4, _omitFieldNames ? '' : 'caption')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelPage clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelPage copyWith(void Function(ReelPage) updates) =>
      super.copyWith((message) => updates(message as ReelPage)) as ReelPage;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReelPage() / ReelPage.new instead')
  static ReelPage create() => ReelPage._();
  static $pb.GeneratedMessage $_createMessage() => ReelPage._();
  @$core.override
  ReelPage createEmptyInstance() => ReelPage._();
  @$core.pragma('dart2js:noInline')
  static ReelPage getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ReelPage>(ReelPage.$_createMessage);
  static ReelPage? _defaultInstance;

  @$pb.TagNumber(1)
  @$pb.TagNumber(2)
  @$pb.TagNumber(3)
  ReelPage_Content whichContent() => _ReelPage_ContentByTag[$_whichOneof(0)]!;
  @$pb.TagNumber(1)
  @$pb.TagNumber(2)
  @$pb.TagNumber(3)
  void clearContent() => $_clearField($_whichOneof(0));

  /// Un vídeo corto.
  @$pb.TagNumber(1)
  VideoContent get video => $_getN(0);
  @$pb.TagNumber(1)
  set video(VideoContent value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasVideo() => $_has(0);
  @$pb.TagNumber(1)
  void clearVideo() => $_clearField(1);
  @$pb.TagNumber(1)
  VideoContent ensureVideo() => $_ensure(0);

  /// Una imagen (image/jpeg o image/png).
  @$pb.TagNumber(2)
  $1.ImageContent get image => $_getN(1);
  @$pb.TagNumber(2)
  set image($1.ImageContent value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasImage() => $_has(1);
  @$pb.TagNumber(2)
  void clearImage() => $_clearField(2);
  @$pb.TagNumber(2)
  $1.ImageContent ensureImage() => $_ensure(1);

  /// Un texto sobre el fondo del tono del reel.
  @$pb.TagNumber(3)
  ReelText get text => $_getN(2);
  @$pb.TagNumber(3)
  set text(ReelText value) => $_setField(3, value);
  @$pb.TagNumber(3)
  $core.bool hasText() => $_has(2);
  @$pb.TagNumber(3)
  void clearText() => $_clearField(3);
  @$pb.TagNumber(3)
  ReelText ensureText() => $_ensure(2);

  /// Texto sobre la página, abajo. Texto plano, 512 bytes o menos.
  @$pb.TagNumber(4)
  $core.String get caption => $_getSZ(3);
  @$pb.TagNumber(4)
  set caption($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasCaption() => $_has(3);
  @$pb.TagNumber(4)
  void clearCaption() => $_clearField(4);
}

class VideoContent extends $pb.GeneratedMessage {
  factory VideoContent({
    $1.FileReference? file,
    $1.ImageContent? poster,
    $fixnum.Int64? durationMs,
    $core.String? altText,
  }) {
    final result = VideoContent._();
    if (file != null) result.file = file;
    if (poster != null) result.poster = poster;
    if (durationMs != null) result.durationMs = durationMs;
    if (altText != null) result.altText = altText;
    return result;
  }

  VideoContent._();

  factory VideoContent.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      VideoContent()..mergeFromBuffer(data, registry);
  factory VideoContent.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      VideoContent()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'VideoContent',
      createEmptyInstance: VideoContent.$_createMessage)
    ..aOM<$1.FileReference>(1, _omitFieldNames ? '' : 'file',
        subBuilder: $1.FileReference.$_createMessage)
    ..aOM<$1.ImageContent>(2, _omitFieldNames ? '' : 'poster',
        subBuilder: $1.ImageContent.$_createMessage)
    ..a<$fixnum.Int64>(
        3, _omitFieldNames ? '' : 'durationMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(4, _omitFieldNames ? '' : 'altText')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoContent clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoContent copyWith(void Function(VideoContent) updates) =>
      super.copyWith((message) => updates(message as VideoContent))
          as VideoContent;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use VideoContent() / VideoContent.new instead')
  static VideoContent create() => VideoContent._();
  static $pb.GeneratedMessage $_createMessage() => VideoContent._();
  @$core.override
  VideoContent createEmptyInstance() => VideoContent._();
  @$core.pragma('dart2js:noInline')
  static VideoContent getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<VideoContent>(
          VideoContent.$_createMessage);
  static VideoContent? _defaultInstance;

  /// El archivo de vídeo. Tipo MIME video/mp4 o video/webm; 32 MiB o menos.
  @$pb.TagNumber(1)
  $1.FileReference get file => $_getN(0);
  @$pb.TagNumber(1)
  set file($1.FileReference value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasFile() => $_has(0);
  @$pb.TagNumber(1)
  void clearFile() => $_clearField(1);
  @$pb.TagNumber(1)
  $1.FileReference ensureFile() => $_ensure(0);

  /// Imagen que se ve mientras el vídeo carga, y cuando el cliente no
  /// reproduce solo.
  @$pb.TagNumber(2)
  $1.ImageContent get poster => $_getN(1);
  @$pb.TagNumber(2)
  set poster($1.ImageContent value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasPoster() => $_has(1);
  @$pb.TagNumber(2)
  void clearPoster() => $_clearField(2);
  @$pb.TagNumber(2)
  $1.ImageContent ensurePoster() => $_ensure(1);

  /// Duración en milisegundos, si se conoce.
  @$pb.TagNumber(3)
  $fixnum.Int64 get durationMs => $_getI64(2);
  @$pb.TagNumber(3)
  set durationMs($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasDurationMs() => $_has(2);
  @$pb.TagNumber(3)
  void clearDurationMs() => $_clearField(3);

  /// Descripción del vídeo para un lector de pantalla.
  @$pb.TagNumber(4)
  $core.String get altText => $_getSZ(3);
  @$pb.TagNumber(4)
  set altText($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasAltText() => $_has(3);
  @$pb.TagNumber(4)
  void clearAltText() => $_clearField(4);
}

class ReelText extends $pb.GeneratedMessage {
  factory ReelText({
    $core.String? text,
  }) {
    final result = ReelText._();
    if (text != null) result.text = text;
    return result;
  }

  ReelText._();

  factory ReelText.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelText()..mergeFromBuffer(data, registry);
  factory ReelText.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReelText()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReelText',
      createEmptyInstance: ReelText.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'text')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelText clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReelText copyWith(void Function(ReelText) updates) =>
      super.copyWith((message) => updates(message as ReelText)) as ReelText;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReelText() / ReelText.new instead')
  static ReelText create() => ReelText._();
  static $pb.GeneratedMessage $_createMessage() => ReelText._();
  @$core.override
  ReelText createEmptyInstance() => ReelText._();
  @$core.pragma('dart2js:noInline')
  static ReelText getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ReelText>(ReelText.$_createMessage);
  static ReelText? _defaultInstance;

  /// Texto plano, 1 a 2 048 bytes.
  @$pb.TagNumber(1)
  $core.String get text => $_getSZ(0);
  @$pb.TagNumber(1)
  set text($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasText() => $_has(0);
  @$pb.TagNumber(1)
  void clearText() => $_clearField(1);
}

class SendVoteRequest extends $pb.GeneratedMessage {
  factory SendVoteRequest({
    $core.String? feedId,
    $core.String? reelId,
    Vote? vote,
    $core.String? idempotencyKey,
    $fixnum.Int64? votedAt,
  }) {
    final result = SendVoteRequest._();
    if (feedId != null) result.feedId = feedId;
    if (reelId != null) result.reelId = reelId;
    if (vote != null) result.vote = vote;
    if (idempotencyKey != null) result.idempotencyKey = idempotencyKey;
    if (votedAt != null) result.votedAt = votedAt;
    return result;
  }

  SendVoteRequest._();

  factory SendVoteRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      SendVoteRequest()..mergeFromBuffer(data, registry);
  factory SendVoteRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      SendVoteRequest()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SendVoteRequest',
      createEmptyInstance: SendVoteRequest.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'feedId')
    ..aOS(2, _omitFieldNames ? '' : 'reelId')
    ..aE<Vote>(3, _omitFieldNames ? '' : 'vote', enumValues: Vote.values)
    ..aOS(4, _omitFieldNames ? '' : 'idempotencyKey')
    ..aInt64(5, _omitFieldNames ? '' : 'votedAt')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SendVoteRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SendVoteRequest copyWith(void Function(SendVoteRequest) updates) =>
      super.copyWith((message) => updates(message as SendVoteRequest))
          as SendVoteRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use SendVoteRequest() / SendVoteRequest.new instead')
  static SendVoteRequest create() => SendVoteRequest._();
  static $pb.GeneratedMessage $_createMessage() => SendVoteRequest._();
  @$core.override
  SendVoteRequest createEmptyInstance() => SendVoteRequest._();
  @$core.pragma('dart2js:noInline')
  static SendVoteRequest getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<SendVoteRequest>(
          SendVoteRequest.$_createMessage);
  static SendVoteRequest? _defaultInstance;

  /// El feed y el reel. Un reel o un feed que el servicio ya no tiene no es un
  /// error: el servicio contesta OK y no hace nada (un voto tardío).
  @$pb.TagNumber(1)
  $core.String get feedId => $_getSZ(0);
  @$pb.TagNumber(1)
  set feedId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasFeedId() => $_has(0);
  @$pb.TagNumber(1)
  void clearFeedId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get reelId => $_getSZ(1);
  @$pb.TagNumber(2)
  set reelId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasReelId() => $_has(1);
  @$pb.TagNumber(2)
  void clearReelId() => $_clearField(2);

  /// El voto que el usuario tiene ahora sobre el reel. VOTE_NONE quita el
  /// voto. Es el estado que se quiere, no un cambio: repetirlo no suma.
  @$pb.TagNumber(3)
  Vote get vote => $_getN(2);
  @$pb.TagNumber(3)
  set vote(Vote value) => $_setField(3, value);
  @$pb.TagNumber(3)
  $core.bool hasVote() => $_has(2);
  @$pb.TagNumber(3)
  void clearVote() => $_clearField(3);

  /// Nombre de este envío. 1 a 64 caracteres: A-Z, a-z, 0-9, - y _. Único para
  /// cada voto del cliente. La misma clave otra vez: OK, sin cambio.
  @$pb.TagNumber(4)
  $core.String get idempotencyKey => $_getSZ(3);
  @$pb.TagNumber(4)
  set idempotencyKey($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasIdempotencyKey() => $_has(3);
  @$pb.TagNumber(4)
  void clearIdempotencyKey() => $_clearField(4);

  /// Momento en que el usuario tocó el botón, en milisegundos desde
  /// 1970-01-01 UTC. La cola del cliente puede enviarlo más tarde.
  @$pb.TagNumber(5)
  $fixnum.Int64 get votedAt => $_getI64(4);
  @$pb.TagNumber(5)
  set votedAt($fixnum.Int64 value) => $_setInt64(4, value);
  @$pb.TagNumber(5)
  $core.bool hasVotedAt() => $_has(4);
  @$pb.TagNumber(5)
  void clearVotedAt() => $_clearField(5);
}

class SendVoteResponse extends $pb.GeneratedMessage {
  factory SendVoteResponse() => SendVoteResponse._();

  SendVoteResponse._();

  factory SendVoteResponse.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      SendVoteResponse()..mergeFromBuffer(data, registry);
  factory SendVoteResponse.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      SendVoteResponse()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SendVoteResponse',
      createEmptyInstance: SendVoteResponse.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SendVoteResponse clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SendVoteResponse copyWith(void Function(SendVoteResponse) updates) =>
      super.copyWith((message) => updates(message as SendVoteResponse))
          as SendVoteResponse;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use SendVoteResponse() / SendVoteResponse.new instead')
  static SendVoteResponse create() => SendVoteResponse._();
  static $pb.GeneratedMessage $_createMessage() => SendVoteResponse._();
  @$core.override
  SendVoteResponse createEmptyInstance() => SendVoteResponse._();
  @$core.pragma('dart2js:noInline')
  static SendVoteResponse getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<SendVoteResponse>(
          SendVoteResponse.$_createMessage);
  static SendVoteResponse? _defaultInstance;
}

const $core.bool _omitFieldNames =
    $core.bool.fromEnvironment('protobuf.omit_field_names');
const $core.bool _omitMessageNames =
    $core.bool.fromEnvironment('protobuf.omit_message_names');
