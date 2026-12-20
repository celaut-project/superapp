// This is a generated file - do not edit.
//
// Generated from reels.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports

import 'dart:async' as $async;
import 'dart:core' as $core;

import 'package:grpc/service_api.dart' as $grpc;
import 'package:protobuf/protobuf.dart' as $pb;

import 'reels.pb.dart' as $0;

export 'reels.pb.dart';

@$pb.GrpcServiceName('ReelsService')
class ReelsServiceClient extends $grpc.Client {
  /// The hostname for this service.
  static const $core.String defaultHost = '';

  /// OAuth scopes needed for the client.
  static const $core.List<$core.String> oauthScopes = [
    '',
  ];

  ReelsServiceClient(super.channel, {super.options, super.interceptors});

  /// Estado del feed en tiempo real. El primer evento es siempre una copia
  /// completa (FeedEvent.feed). Después llegan los cambios, en orden.
  $grpc.ResponseStream<$0.FeedEvent> watch(
    $0.ReelsWatchRequest request, {
    $grpc.CallOptions? options,
  }) {
    return $createStreamingCall(_$watch, $async.Stream.fromIterable([request]),
        options: options);
  }

  /// El voto del usuario sobre un reel. El servicio lo acepta y contesta sin
  /// esperar nada más. Repetir la misma idempotency_key no cambia nada.
  $grpc.ResponseFuture<$0.SendVoteResponse> sendVote(
    $0.SendVoteRequest request, {
    $grpc.CallOptions? options,
  }) {
    return $createUnaryCall(_$sendVote, request, options: options);
  }

  // method descriptors

  static final _$watch = $grpc.ClientMethod<$0.ReelsWatchRequest, $0.FeedEvent>(
      '/ReelsService/Watch',
      ($0.ReelsWatchRequest value) => value.writeToBuffer(),
      $0.FeedEvent.fromBuffer);
  static final _$sendVote =
      $grpc.ClientMethod<$0.SendVoteRequest, $0.SendVoteResponse>(
          '/ReelsService/SendVote',
          ($0.SendVoteRequest value) => value.writeToBuffer(),
          $0.SendVoteResponse.fromBuffer);
}

@$pb.GrpcServiceName('ReelsService')
abstract class ReelsServiceBase extends $grpc.Service {
  $core.String get $name => 'ReelsService';

  ReelsServiceBase() {
    $addMethod($grpc.ServiceMethod<$0.ReelsWatchRequest, $0.FeedEvent>(
        'Watch',
        watch_Pre,
        false,
        true,
        ($core.List<$core.int> value) => $0.ReelsWatchRequest.fromBuffer(value),
        ($0.FeedEvent value) => value.writeToBuffer()));
    $addMethod($grpc.ServiceMethod<$0.SendVoteRequest, $0.SendVoteResponse>(
        'SendVote',
        sendVote_Pre,
        false,
        false,
        ($core.List<$core.int> value) => $0.SendVoteRequest.fromBuffer(value),
        ($0.SendVoteResponse value) => value.writeToBuffer()));
  }

  $async.Stream<$0.FeedEvent> watch_Pre($grpc.ServiceCall $call,
      $async.Future<$0.ReelsWatchRequest> $request) async* {
    yield* watch($call, await $request);
  }

  $async.Stream<$0.FeedEvent> watch(
      $grpc.ServiceCall call, $0.ReelsWatchRequest request);

  $async.Future<$0.SendVoteResponse> sendVote_Pre($grpc.ServiceCall $call,
      $async.Future<$0.SendVoteRequest> $request) async {
    return sendVote($call, await $request);
  }

  $async.Future<$0.SendVoteResponse> sendVote(
      $grpc.ServiceCall call, $0.SendVoteRequest request);
}
