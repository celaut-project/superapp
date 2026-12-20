// This is a generated file - do not edit.
//
// Generated from reels.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports
// ignore_for_file: unused_import

import 'dart:convert' as $convert;
import 'dart:core' as $core;
import 'dart:typed_data' as $typed_data;

@$core.Deprecated('Use voteDescriptor instead')
const Vote$json = {
  '1': 'Vote',
  '2': [
    {'1': 'VOTE_NONE', '2': 0},
    {'1': 'VOTE_LIKE', '2': 1},
    {'1': 'VOTE_DISLIKE', '2': 2},
  ],
};

/// Descriptor for `Vote`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List voteDescriptor = $convert.base64Decode(
    'CgRWb3RlEg0KCVZPVEVfTk9ORRAAEg0KCVZPVEVfTElLRRABEhAKDFZPVEVfRElTTElLRRAC');

@$core.Deprecated('Use reelToneDescriptor instead')
const ReelTone$json = {
  '1': 'ReelTone',
  '2': [
    {'1': 'REEL_TONE_NEUTRAL', '2': 0},
    {'1': 'REEL_TONE_POSITIVE', '2': 1},
    {'1': 'REEL_TONE_NEGATIVE', '2': 2},
    {'1': 'REEL_TONE_WARNING', '2': 3},
    {'1': 'REEL_TONE_ACCENT', '2': 4},
  ],
};

/// Descriptor for `ReelTone`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List reelToneDescriptor = $convert.base64Decode(
    'CghSZWVsVG9uZRIVChFSRUVMX1RPTkVfTkVVVFJBTBAAEhYKElJFRUxfVE9ORV9QT1NJVElWRR'
    'ABEhYKElJFRUxfVE9ORV9ORUdBVElWRRACEhUKEVJFRUxfVE9ORV9XQVJOSU5HEAMSFAoQUkVF'
    'TF9UT05FX0FDQ0VOVBAE');

@$core.Deprecated('Use reelsWatchRequestDescriptor instead')
const ReelsWatchRequest$json = {
  '1': 'ReelsWatchRequest',
};

/// Descriptor for `ReelsWatchRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelsWatchRequestDescriptor =
    $convert.base64Decode('ChFSZWVsc1dhdGNoUmVxdWVzdA==');

@$core.Deprecated('Use feedEventDescriptor instead')
const FeedEvent$json = {
  '1': 'FeedEvent',
  '2': [
    {'1': 'version', '3': 1, '4': 1, '5': 4, '10': 'version'},
    {'1': 'feed_id', '3': 2, '4': 1, '5': 9, '10': 'feedId'},
    {'1': 'feed', '3': 3, '4': 1, '5': 11, '6': '.Feed', '9': 0, '10': 'feed'},
    {
      '1': 'reels_added',
      '3': 4,
      '4': 1,
      '5': 11,
      '6': '.ReelsAdded',
      '9': 0,
      '10': 'reelsAdded'
    },
    {
      '1': 'reels_removed',
      '3': 5,
      '4': 1,
      '5': 11,
      '6': '.ReelsRemoved',
      '9': 0,
      '10': 'reelsRemoved'
    },
    {
      '1': 'reel_moved',
      '3': 6,
      '4': 1,
      '5': 11,
      '6': '.ReelMoved',
      '9': 0,
      '10': 'reelMoved'
    },
    {
      '1': 'reel_changed',
      '3': 7,
      '4': 1,
      '5': 11,
      '6': '.ReelChanged',
      '9': 0,
      '10': 'reelChanged'
    },
  ],
  '8': [
    {'1': 'event'},
  ],
};

/// Descriptor for `FeedEvent`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List feedEventDescriptor = $convert.base64Decode(
    'CglGZWVkRXZlbnQSGAoHdmVyc2lvbhgBIAEoBFIHdmVyc2lvbhIXCgdmZWVkX2lkGAIgASgJUg'
    'ZmZWVkSWQSGwoEZmVlZBgDIAEoCzIFLkZlZWRIAFIEZmVlZBIuCgtyZWVsc19hZGRlZBgEIAEo'
    'CzILLlJlZWxzQWRkZWRIAFIKcmVlbHNBZGRlZBI0Cg1yZWVsc19yZW1vdmVkGAUgASgLMg0uUm'
    'VlbHNSZW1vdmVkSABSDHJlZWxzUmVtb3ZlZBIrCgpyZWVsX21vdmVkGAYgASgLMgouUmVlbE1v'
    'dmVkSABSCXJlZWxNb3ZlZBIxCgxyZWVsX2NoYW5nZWQYByABKAsyDC5SZWVsQ2hhbmdlZEgAUg'
    'tyZWVsQ2hhbmdlZEIHCgVldmVudA==');

@$core.Deprecated('Use reelsAddedDescriptor instead')
const ReelsAdded$json = {
  '1': 'ReelsAdded',
  '2': [
    {'1': 'reels', '3': 1, '4': 3, '5': 11, '6': '.Reel', '10': 'reels'},
    {
      '1': 'before_reel_id',
      '3': 2,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'beforeReelId',
      '17': true
    },
  ],
  '8': [
    {'1': '_before_reel_id'},
  ],
};

/// Descriptor for `ReelsAdded`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelsAddedDescriptor = $convert.base64Decode(
    'CgpSZWVsc0FkZGVkEhsKBXJlZWxzGAEgAygLMgUuUmVlbFIFcmVlbHMSKQoOYmVmb3JlX3JlZW'
    'xfaWQYAiABKAlIAFIMYmVmb3JlUmVlbElkiAEBQhEKD19iZWZvcmVfcmVlbF9pZA==');

@$core.Deprecated('Use reelsRemovedDescriptor instead')
const ReelsRemoved$json = {
  '1': 'ReelsRemoved',
  '2': [
    {'1': 'reel_ids', '3': 1, '4': 3, '5': 9, '10': 'reelIds'},
  ],
};

/// Descriptor for `ReelsRemoved`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelsRemovedDescriptor = $convert
    .base64Decode('CgxSZWVsc1JlbW92ZWQSGQoIcmVlbF9pZHMYASADKAlSB3JlZWxJZHM=');

@$core.Deprecated('Use reelMovedDescriptor instead')
const ReelMoved$json = {
  '1': 'ReelMoved',
  '2': [
    {'1': 'reel_id', '3': 1, '4': 1, '5': 9, '10': 'reelId'},
    {
      '1': 'before_reel_id',
      '3': 2,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'beforeReelId',
      '17': true
    },
  ],
  '8': [
    {'1': '_before_reel_id'},
  ],
};

/// Descriptor for `ReelMoved`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelMovedDescriptor = $convert.base64Decode(
    'CglSZWVsTW92ZWQSFwoHcmVlbF9pZBgBIAEoCVIGcmVlbElkEikKDmJlZm9yZV9yZWVsX2lkGA'
    'IgASgJSABSDGJlZm9yZVJlZWxJZIgBAUIRCg9fYmVmb3JlX3JlZWxfaWQ=');

@$core.Deprecated('Use reelChangedDescriptor instead')
const ReelChanged$json = {
  '1': 'ReelChanged',
  '2': [
    {'1': 'reel', '3': 1, '4': 1, '5': 11, '6': '.Reel', '10': 'reel'},
  ],
};

/// Descriptor for `ReelChanged`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelChangedDescriptor = $convert
    .base64Decode('CgtSZWVsQ2hhbmdlZBIZCgRyZWVsGAEgASgLMgUuUmVlbFIEcmVlbA==');

@$core.Deprecated('Use feedDescriptor instead')
const Feed$json = {
  '1': 'Feed',
  '2': [
    {'1': 'feed_id', '3': 1, '4': 1, '5': 9, '10': 'feedId'},
    {'1': 'title', '3': 2, '4': 1, '5': 9, '9': 0, '10': 'title', '17': true},
    {'1': 'reels', '3': 3, '4': 3, '5': 11, '6': '.Reel', '10': 'reels'},
    {
      '1': 'end_text',
      '3': 4,
      '4': 1,
      '5': 9,
      '9': 1,
      '10': 'endText',
      '17': true
    },
    {'1': 'has_more', '3': 5, '4': 1, '5': 8, '10': 'hasMore'},
  ],
  '8': [
    {'1': '_title'},
    {'1': '_end_text'},
  ],
};

/// Descriptor for `Feed`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List feedDescriptor = $convert.base64Decode(
    'CgRGZWVkEhcKB2ZlZWRfaWQYASABKAlSBmZlZWRJZBIZCgV0aXRsZRgCIAEoCUgAUgV0aXRsZY'
    'gBARIbCgVyZWVscxgDIAMoCzIFLlJlZWxSBXJlZWxzEh4KCGVuZF90ZXh0GAQgASgJSAFSB2Vu'
    'ZFRleHSIAQESGQoIaGFzX21vcmUYBSABKAhSB2hhc01vcmVCCAoGX3RpdGxlQgsKCV9lbmRfdG'
    'V4dA==');

@$core.Deprecated('Use reelDescriptor instead')
const Reel$json = {
  '1': 'Reel',
  '2': [
    {'1': 'reel_id', '3': 1, '4': 1, '5': 9, '10': 'reelId'},
    {'1': 'pages', '3': 2, '4': 3, '5': 11, '6': '.ReelPage', '10': 'pages'},
    {'1': 'title', '3': 3, '4': 1, '5': 9, '9': 0, '10': 'title', '17': true},
    {'1': 'author', '3': 4, '4': 1, '5': 9, '9': 1, '10': 'author', '17': true},
    {'1': 'my_vote', '3': 5, '4': 1, '5': 14, '6': '.Vote', '10': 'myVote'},
    {'1': 'tone', '3': 6, '4': 1, '5': 14, '6': '.ReelTone', '10': 'tone'},
  ],
  '8': [
    {'1': '_title'},
    {'1': '_author'},
  ],
};

/// Descriptor for `Reel`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelDescriptor = $convert.base64Decode(
    'CgRSZWVsEhcKB3JlZWxfaWQYASABKAlSBnJlZWxJZBIfCgVwYWdlcxgCIAMoCzIJLlJlZWxQYW'
    'dlUgVwYWdlcxIZCgV0aXRsZRgDIAEoCUgAUgV0aXRsZYgBARIbCgZhdXRob3IYBCABKAlIAVIG'
    'YXV0aG9yiAEBEh4KB215X3ZvdGUYBSABKA4yBS5Wb3RlUgZteVZvdGUSHQoEdG9uZRgGIAEoDj'
    'IJLlJlZWxUb25lUgR0b25lQggKBl90aXRsZUIJCgdfYXV0aG9y');

@$core.Deprecated('Use reelPageDescriptor instead')
const ReelPage$json = {
  '1': 'ReelPage',
  '2': [
    {
      '1': 'video',
      '3': 1,
      '4': 1,
      '5': 11,
      '6': '.VideoContent',
      '9': 0,
      '10': 'video'
    },
    {
      '1': 'image',
      '3': 2,
      '4': 1,
      '5': 11,
      '6': '.ImageContent',
      '9': 0,
      '10': 'image'
    },
    {
      '1': 'text',
      '3': 3,
      '4': 1,
      '5': 11,
      '6': '.ReelText',
      '9': 0,
      '10': 'text'
    },
    {
      '1': 'caption',
      '3': 4,
      '4': 1,
      '5': 9,
      '9': 1,
      '10': 'caption',
      '17': true
    },
  ],
  '8': [
    {'1': 'content'},
    {'1': '_caption'},
  ],
};

/// Descriptor for `ReelPage`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelPageDescriptor = $convert.base64Decode(
    'CghSZWVsUGFnZRIlCgV2aWRlbxgBIAEoCzINLlZpZGVvQ29udGVudEgAUgV2aWRlbxIlCgVpbW'
    'FnZRgCIAEoCzINLkltYWdlQ29udGVudEgAUgVpbWFnZRIfCgR0ZXh0GAMgASgLMgkuUmVlbFRl'
    'eHRIAFIEdGV4dBIdCgdjYXB0aW9uGAQgASgJSAFSB2NhcHRpb26IAQFCCQoHY29udGVudEIKCg'
    'hfY2FwdGlvbg==');

@$core.Deprecated('Use videoContentDescriptor instead')
const VideoContent$json = {
  '1': 'VideoContent',
  '2': [
    {'1': 'file', '3': 1, '4': 1, '5': 11, '6': '.FileReference', '10': 'file'},
    {
      '1': 'poster',
      '3': 2,
      '4': 1,
      '5': 11,
      '6': '.ImageContent',
      '9': 0,
      '10': 'poster',
      '17': true
    },
    {
      '1': 'duration_ms',
      '3': 3,
      '4': 1,
      '5': 4,
      '9': 1,
      '10': 'durationMs',
      '17': true
    },
    {
      '1': 'alt_text',
      '3': 4,
      '4': 1,
      '5': 9,
      '9': 2,
      '10': 'altText',
      '17': true
    },
  ],
  '8': [
    {'1': '_poster'},
    {'1': '_duration_ms'},
    {'1': '_alt_text'},
  ],
};

/// Descriptor for `VideoContent`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List videoContentDescriptor = $convert.base64Decode(
    'CgxWaWRlb0NvbnRlbnQSIgoEZmlsZRgBIAEoCzIOLkZpbGVSZWZlcmVuY2VSBGZpbGUSKgoGcG'
    '9zdGVyGAIgASgLMg0uSW1hZ2VDb250ZW50SABSBnBvc3RlcogBARIkCgtkdXJhdGlvbl9tcxgD'
    'IAEoBEgBUgpkdXJhdGlvbk1ziAEBEh4KCGFsdF90ZXh0GAQgASgJSAJSB2FsdFRleHSIAQFCCQ'
    'oHX3Bvc3RlckIOCgxfZHVyYXRpb25fbXNCCwoJX2FsdF90ZXh0');

@$core.Deprecated('Use reelTextDescriptor instead')
const ReelText$json = {
  '1': 'ReelText',
  '2': [
    {'1': 'text', '3': 1, '4': 1, '5': 9, '10': 'text'},
  ],
};

/// Descriptor for `ReelText`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List reelTextDescriptor =
    $convert.base64Decode('CghSZWVsVGV4dBISCgR0ZXh0GAEgASgJUgR0ZXh0');

@$core.Deprecated('Use sendVoteRequestDescriptor instead')
const SendVoteRequest$json = {
  '1': 'SendVoteRequest',
  '2': [
    {'1': 'feed_id', '3': 1, '4': 1, '5': 9, '10': 'feedId'},
    {'1': 'reel_id', '3': 2, '4': 1, '5': 9, '10': 'reelId'},
    {'1': 'vote', '3': 3, '4': 1, '5': 14, '6': '.Vote', '10': 'vote'},
    {'1': 'idempotency_key', '3': 4, '4': 1, '5': 9, '10': 'idempotencyKey'},
    {'1': 'voted_at', '3': 5, '4': 1, '5': 3, '10': 'votedAt'},
  ],
};

/// Descriptor for `SendVoteRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List sendVoteRequestDescriptor = $convert.base64Decode(
    'Cg9TZW5kVm90ZVJlcXVlc3QSFwoHZmVlZF9pZBgBIAEoCVIGZmVlZElkEhcKB3JlZWxfaWQYAi'
    'ABKAlSBnJlZWxJZBIZCgR2b3RlGAMgASgOMgUuVm90ZVIEdm90ZRInCg9pZGVtcG90ZW5jeV9r'
    'ZXkYBCABKAlSDmlkZW1wb3RlbmN5S2V5EhkKCHZvdGVkX2F0GAUgASgDUgd2b3RlZEF0');

@$core.Deprecated('Use sendVoteResponseDescriptor instead')
const SendVoteResponse$json = {
  '1': 'SendVoteResponse',
};

/// Descriptor for `SendVoteResponse`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List sendVoteResponseDescriptor =
    $convert.base64Decode('ChBTZW5kVm90ZVJlc3BvbnNl');
