import 'dart:async';
import 'dart:convert';
import 'dart:ffi' as ffi;
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'kugou_api_bindings_generated.dart' as bindings;
import 'models.dart';

final class KugouClient {
  KugouClient._(this._handle) {
    _completion =
        ffi.NativeCallable<bindings.kg_owned_completion_tFunction>.listener(
          _onNativeCompletion,
        );
  }

  factory KugouClient.create({
    KugouClientConfig config = const KugouClientConfig(),
  }) {
    final abiVersion = bindings.kg_abi_version();
    if (abiVersion < 2) {
      throw StateError(
        'kugou-ffi ABI 2 or newer is required; found $abiVersion',
      );
    }

    final handle = using((Arena arena) {
      final configView = _bytesView(arena, utf8.encode(jsonEncode(config)));
      final outClient = arena<ffi.Pointer<bindings.kg_client_t>>();
      final outError = arena<bindings.kg_owned_bytes_t>();
      final status = bindings.kg_client_new(configView, outClient, outError);
      if (status != bindings.KG_STATUS_OK) {
        throw _exceptionFromOwned(status, outError.ref);
      }
      if (outClient.value == ffi.nullptr) {
        throw StateError('kugou-ffi returned a null client');
      }
      return outClient.value;
    });
    return KugouClient._(handle);
  }

  ffi.Pointer<bindings.kg_client_t> _handle;
  late final ffi.NativeCallable<bindings.kg_owned_completion_tFunction>
  _completion;
  final Map<int, Completer<KugouResponse>> _pending =
      <int, Completer<KugouResponse>>{};
  Completer<void>? _closeCompleter;
  bool _closing = false;
  bool _closed = false;

  static int get abiVersion => bindings.kg_abi_version();

  KugouRequest<KugouResponse> startCallRaw(
    KugouEndpoint endpoint, [
    Map<String, Object?> params = const <String, Object?>{},
  ]) {
    _ensureOpen();
    final completer = Completer<KugouResponse>();
    final requestId = using((Arena arena) {
      final endpointView = _bytesView(arena, utf8.encode(endpoint.wireName));
      final paramsView = _bytesView(arena, utf8.encode(jsonEncode(params)));
      return bindings.kg_client_call_owned(
        _handle,
        endpointView,
        paramsView,
        _completion.nativeFunction,
        ffi.nullptr,
      );
    });
    if (requestId == 0) {
      throw StateError('kugou-ffi could not schedule the request');
    }
    _pending[requestId] = completer;
    return KugouRequest<KugouResponse>.internal(
      requestId,
      completer.future,
      () => _cancel(requestId),
    );
  }

  Future<KugouResponse> callRaw(
    KugouEndpoint endpoint, [
    Map<String, Object?> params = const <String, Object?>{},
  ]) => startCallRaw(endpoint, params).result;

  Future<KugouResponse> serverNow() => callRaw(KugouEndpoint.serverNow);

  Future<KugouResponse> search({
    required String keywords,
    int page = 1,
    int pageSize = 30,
  }) {
    return callRaw(KugouEndpoint.search, <String, Object?>{
      'keywords': keywords,
      'page': page,
      'pagesize': pageSize,
    });
  }

  Future<KugouResponse> lyric({
    required String id,
    required String accessKey,
    String client = 'android',
    KugouLyricFormat format = KugouLyricFormat.krc,
    bool decode = true,
  }) {
    return callRaw(KugouEndpoint.lyric, <String, Object?>{
      'id': id,
      'accesskey': accessKey,
      'client': client,
      'fmt': format.name,
      'decode': decode,
    });
  }

  Future<KugouResponse> loginQrKey() => callRaw(KugouEndpoint.loginQrKey);

  Future<KugouResponse> loginQrCheck({required String key}) {
    return callRaw(KugouEndpoint.loginQrCheck, <String, Object?>{'key': key});
  }

  Future<KugouResponse> registerDev({
    Map<String, Object?> device = const <String, Object?>{},
  }) {
    return callRaw(KugouEndpoint.registerDev, device);
  }

  /// Requests an actual SMS from the upstream service.
  Future<KugouResponse> captchaSent({required String mobile}) {
    return callRaw(KugouEndpoint.captchaSent, <String, Object?>{
      'mobile': mobile,
    });
  }

  Future<KugouResponse> loginCellphone({
    required String mobile,
    required String code,
  }) {
    return callRaw(KugouEndpoint.loginCellphone, <String, Object?>{
      'mobile': mobile,
      'code': code,
    });
  }

  Future<KugouResponse> loginToken() => callRaw(KugouEndpoint.loginToken);

  Future<KugouResponse> loginDevice() => callRaw(KugouEndpoint.loginDevice);

  Future<KugouResponse> userDetail() => callRaw(KugouEndpoint.userDetail);

  Future<KugouResponse> userVipDetail() {
    return callRaw(KugouEndpoint.userVipDetail);
  }

  Future<KugouResponse> userPlaylist({int page = 1, int pageSize = 30}) {
    return callRaw(KugouEndpoint.userPlaylist, <String, Object?>{
      'page': page,
      'pagesize': pageSize,
    });
  }

  String exportSessionJson() {
    _ensureOpen();
    return using((Arena arena) {
      final outSession = arena<bindings.kg_owned_bytes_t>();
      final outError = arena<bindings.kg_owned_bytes_t>();
      final status = bindings.kg_client_export_session(
        _handle,
        outSession,
        outError,
      );
      if (status != bindings.KG_STATUS_OK) {
        throw _exceptionFromOwned(status, outError.ref);
      }
      return _takeOwnedText(outSession.ref);
    });
  }

  Map<String, Object?> exportSession() {
    return (jsonDecode(exportSessionJson()) as Map<Object?, Object?>).map(
      (key, value) => MapEntry(key! as String, value),
    );
  }

  Future<void> close() {
    if (_closed) {
      return Future<void>.value();
    }
    final existing = _closeCompleter;
    if (existing != null) {
      return existing.future;
    }

    final completer = Completer<void>();
    _closeCompleter = completer;
    _closing = true;
    bindings.kg_client_free(_handle);
    if (_pending.isEmpty) {
      _finishClose();
    }
    return completer.future;
  }

  void _cancel(int requestId) {
    if (!_closed) {
      bindings.kg_request_cancel(_handle, requestId);
    }
  }

  void _onNativeCompletion(
    int requestId,
    int status,
    bindings.kg_owned_bytes_t payload,
    ffi.Pointer<ffi.Void> _,
  ) {
    final completer = _pending.remove(requestId);
    try {
      final decoded = _decodeOwnedJson(payload);
      if (completer != null) {
        if (status == bindings.KG_STATUS_OK) {
          completer.complete(KugouResponse.fromJson(decoded));
        } else {
          completer.completeError(_exceptionFromJson(status, decoded));
        }
      }
    } on Object catch (error, stackTrace) {
      if (completer != null && !completer.isCompleted) {
        completer.completeError(error, stackTrace);
      }
    } finally {
      if (_closing && _pending.isEmpty) {
        _finishClose();
      }
    }
  }

  void _finishClose() {
    if (_closed) {
      return;
    }
    _closed = true;
    _closing = false;
    _handle = ffi.nullptr;
    _completion.close();
    _closeCompleter?.complete();
  }

  void _ensureOpen() {
    if (_closing || _closed) {
      throw const KugouClientClosedException();
    }
  }
}

bindings.kg_bytes_view_t _bytesView(Arena arena, List<int> bytes) {
  final view = arena<bindings.kg_bytes_view_t>();
  if (bytes.isEmpty) {
    view.ref
      ..ptr = ffi.nullptr
      ..len = 0;
    return view.ref;
  }
  final pointer = arena<ffi.Uint8>(bytes.length);
  pointer.asTypedList(bytes.length).setAll(0, bytes);
  view.ref
    ..ptr = pointer
    ..len = bytes.length;
  return view.ref;
}

Map<String, Object?> _decodeOwnedJson(bindings.kg_owned_bytes_t bytes) {
  final text = _takeOwnedText(bytes);
  if (text.isEmpty) {
    return <String, Object?>{};
  }
  return (jsonDecode(text) as Map<Object?, Object?>).map(
    (key, value) => MapEntry(key! as String, value),
  );
}

String _takeOwnedText(bindings.kg_owned_bytes_t bytes) {
  try {
    if (bytes.len == 0) {
      return '';
    }
    final Uint8List view = bytes.ptr.asTypedList(bytes.len);
    return utf8.decode(view);
  } finally {
    bindings.kg_owned_bytes_free(bytes);
  }
}

KugouApiException _exceptionFromOwned(
  int status,
  bindings.kg_owned_bytes_t bytes,
) {
  return _exceptionFromJson(status, _decodeOwnedJson(bytes));
}

KugouApiException _exceptionFromJson(int status, Map<String, Object?> payload) {
  return KugouApiException(
    status: status,
    kind: payload['kind'] as String? ?? 'internal',
    message: payload['message'] as String? ?? 'native call failed',
    payload: payload,
  );
}
