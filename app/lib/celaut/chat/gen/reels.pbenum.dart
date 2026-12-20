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

import 'package:protobuf/protobuf.dart' as $pb;

/// El voto del usuario. Una persona tiene un voto por reel: elegir uno
/// reemplaza el otro.
class Vote extends $pb.ProtobufEnum {
  /// Sin voto. Como petición, quita el voto.
  static const Vote VOTE_NONE = Vote._(0, _omitEnumNames ? '' : 'VOTE_NONE');
  static const Vote VOTE_LIKE = Vote._(1, _omitEnumNames ? '' : 'VOTE_LIKE');
  static const Vote VOTE_DISLIKE =
      Vote._(2, _omitEnumNames ? '' : 'VOTE_DISLIKE');

  static const $core.List<Vote> values = <Vote>[
    VOTE_NONE,
    VOTE_LIKE,
    VOTE_DISLIKE,
  ];

  static final $core.List<Vote?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 2);
  static Vote? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const Vote._(super.value, super.name);
}

/// El conjunto base de colores. Un valor que el cliente no conoce es
/// REEL_TONE_NEUTRAL.
class ReelTone extends $pb.ProtobufEnum {
  static const ReelTone REEL_TONE_NEUTRAL =
      ReelTone._(0, _omitEnumNames ? '' : 'REEL_TONE_NEUTRAL');
  static const ReelTone REEL_TONE_POSITIVE =
      ReelTone._(1, _omitEnumNames ? '' : 'REEL_TONE_POSITIVE');
  static const ReelTone REEL_TONE_NEGATIVE =
      ReelTone._(2, _omitEnumNames ? '' : 'REEL_TONE_NEGATIVE');
  static const ReelTone REEL_TONE_WARNING =
      ReelTone._(3, _omitEnumNames ? '' : 'REEL_TONE_WARNING');
  static const ReelTone REEL_TONE_ACCENT =
      ReelTone._(4, _omitEnumNames ? '' : 'REEL_TONE_ACCENT');

  static const $core.List<ReelTone> values = <ReelTone>[
    REEL_TONE_NEUTRAL,
    REEL_TONE_POSITIVE,
    REEL_TONE_NEGATIVE,
    REEL_TONE_WARNING,
    REEL_TONE_ACCENT,
  ];

  static final $core.List<ReelTone?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 4);
  static ReelTone? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const ReelTone._(super.value, super.name);
}

const $core.bool _omitEnumNames =
    $core.bool.fromEnvironment('protobuf.omit_enum_names');
