import 'dart:async';
import 'dart:convert';

enum KugouPlatform { standard, lite }

enum KugouEndpoint {
  serverNow('server_now'),
  search('search'),
  lyric('lyric'),
  loginQrKey('login_qr_key'),
  loginQrCheck('login_qr_check'),
  registerDev('register_dev'),
  captchaSent('captcha_sent'),
  loginCellphone('login_cellphone'),
  loginToken('login_token'),
  loginDevice('login_device'),
  userDetail('user_detail'),
  userVipDetail('user_vip_detail'),
  userPlaylist('user_playlist');

  const KugouEndpoint(this.wireName);

  final String wireName;
}

enum KugouLyricFormat { krc, lrc }

final class KugouClientConfig {
  const KugouClientConfig({
    this.platform = KugouPlatform.standard,
    this.timeout = const Duration(seconds: 30),
    this.proxy,
    this.userAgent,
    this.session,
  });

  factory KugouClientConfig.fromSessionJson(
    String sessionJson, {
    KugouPlatform platform = KugouPlatform.standard,
    Duration timeout = const Duration(seconds: 30),
    String? proxy,
    String? userAgent,
  }) {
    final decoded = jsonDecode(sessionJson);
    if (decoded is! Map<Object?, Object?>) {
      throw const FormatException('session JSON must contain an object');
    }
    final nestedCookie = decoded['cookie'];
    final session = nestedCookie is Map<Object?, Object?>
        ? nestedCookie
        : decoded;
    return KugouClientConfig(
      platform: platform,
      timeout: timeout,
      proxy: proxy,
      userAgent: userAgent,
      session: session.map((key, value) => MapEntry(key! as String, value)),
    );
  }

  final KugouPlatform platform;
  final Duration timeout;
  final String? proxy;
  final String? userAgent;
  final Map<String, Object?>? session;

  Map<String, Object?> toJson() {
    if (timeout.inMilliseconds <= 0) {
      throw ArgumentError.value(timeout, 'timeout', 'must be positive');
    }
    return <String, Object?>{
      'platform': platform.name,
      'timeout_ms': timeout.inMilliseconds,
      if (proxy != null) 'proxy': proxy,
      if (userAgent != null) 'user_agent': userAgent,
      if (session != null) 'session': session,
    };
  }
}

final class KugouResponse {
  const KugouResponse({
    required this.upstreamStatus,
    required this.body,
    required this.setCookies,
    this.ssaCode,
    this.requestId,
  });

  factory KugouResponse.fromJson(Map<String, Object?> json) {
    return KugouResponse(
      upstreamStatus: (json['upstream_status'] as num).toInt(),
      body: json['body'],
      setCookies: (json['set_cookies'] as List<Object?>? ?? const <Object?>[])
          .cast<String>(),
      ssaCode: json['ssa_code'] as String?,
      requestId: json['request_id'] as String?,
    );
  }

  final int upstreamStatus;
  final Object? body;
  final List<String> setCookies;
  final String? ssaCode;
  final String? requestId;

  Object? valueAt(List<Object> path) => body.valueAt(path);

  String? stringAt(List<Object> path) => body.stringAt(path);

  int? intAt(List<Object> path) => body.intAt(path);

  double? doubleAt(List<Object> path) => body.doubleAt(path);

  bool? boolAt(List<Object> path) => body.boolAt(path);

  Map<String, Object?>? mapAt(List<Object> path) => body.mapAt(path);

  List<Object?>? listAt(List<Object> path) => body.listAt(path);
}

extension KugouJsonAccess on Object? {
  Object? valueAt(List<Object> path) {
    Object? current = this;
    for (final segment in path) {
      if (segment is String && current is Map<Object?, Object?>) {
        current = current[segment];
      } else if (segment is int && current is List<Object?>) {
        if (segment < 0 || segment >= current.length) {
          return null;
        }
        current = current[segment];
      } else {
        return null;
      }
    }
    return current;
  }

  String? stringAt(List<Object> path) {
    final value = valueAt(path);
    return switch (value) {
      String() => value,
      num() || bool() => value.toString(),
      _ => null,
    };
  }

  int? intAt(List<Object> path) {
    final value = valueAt(path);
    return switch (value) {
      int() => value,
      num() => value.toInt(),
      String() => int.tryParse(value),
      _ => null,
    };
  }

  double? doubleAt(List<Object> path) {
    final value = valueAt(path);
    return switch (value) {
      num() => value.toDouble(),
      String() => double.tryParse(value),
      _ => null,
    };
  }

  bool? boolAt(List<Object> path) {
    final value = valueAt(path);
    return switch (value) {
      bool() => value,
      num() when value == 1 => true,
      num() when value == 0 => false,
      String() when value.toLowerCase() == 'true' || value == '1' => true,
      String() when value.toLowerCase() == 'false' || value == '0' => false,
      _ => null,
    };
  }

  Map<String, Object?>? mapAt(List<Object> path) {
    final value = valueAt(path);
    if (value is! Map<Object?, Object?>) {
      return null;
    }
    return value.map((key, value) => MapEntry(key.toString(), value));
  }

  List<Object?>? listAt(List<Object> path) {
    final value = valueAt(path);
    return value is List<Object?> ? value : null;
  }
}

final class KugouRequest<T> {
  const KugouRequest.internal(this.id, this.result, this._cancel);

  final int id;
  final Future<T> result;
  final void Function() _cancel;

  void cancel() => _cancel();
}

final class KugouApiException implements Exception {
  const KugouApiException({
    required this.status,
    required this.kind,
    required this.message,
    required this.payload,
  });

  final int status;
  final String kind;
  final String message;
  final Map<String, Object?> payload;

  bool get retryable => payload['retryable'] == true;

  int? get upstreamCode => (payload['code'] as num?)?.toInt();

  Object? get upstreamBody => payload['body'];

  String toDiagnosticString() {
    return const JsonEncoder.withIndent(
      '  ',
    ).convert(<String, Object?>{'status': status, ...payload});
  }

  @override
  String toString() {
    final code = upstreamCode;
    final codeText = code == null ? '' : ', upstreamCode: $code';
    return 'KugouApiException($kind, status: $status$codeText): $message';
  }
}

final class KugouClientClosedException implements Exception {
  const KugouClientClosedException();

  @override
  String toString() =>
      'KugouClientClosedException: client is closing or closed';
}
