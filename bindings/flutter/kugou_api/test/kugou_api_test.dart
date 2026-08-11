import 'package:kugou_api/kugou_api.dart';
import 'package:test/test.dart';

void main() {
  test('loads ABI and exports an isolated session', () async {
    expect(KugouClient.abiVersion, greaterThanOrEqualTo(2));

    final client = KugouClient.create(
      config: const KugouClientConfig(platform: KugouPlatform.lite),
    );
    addTearDown(client.close);

    final session = client.exportSession();
    expect(session['mid'], isA<String>());
    expect(session['guid'], isA<String>());
    expect(session['mid'], isNotEmpty);

    final restored = KugouClient.create(
      config: KugouClientConfig.fromSessionJson(
        client.exportSessionJson(),
        platform: KugouPlatform.lite,
      ),
    );
    addTearDown(restored.close);
    expect(restored.exportSession()['mid'], session['mid']);
  });

  test('maps an asynchronous native validation error', () async {
    final client = KugouClient.create();
    addTearDown(client.close);

    await expectLater(
      client.callRaw(KugouEndpoint.lyric),
      throwsA(
        isA<KugouApiException>()
            .having((error) => error.status, 'status', -1)
            .having((error) => error.kind, 'kind', 'invalid_argument'),
      ),
    );

    await expectLater(
      client.loginQrCheck(key: ''),
      throwsA(
        isA<KugouApiException>()
            .having((error) => error.status, 'status', -1)
            .having((error) => error.kind, 'kind', 'invalid_argument'),
      ),
    );

    await expectLater(
      client.userVipDetail(),
      throwsA(
        isA<KugouApiException>()
            .having((error) => error.status, 'status', -1)
            .having((error) => error.kind, 'kind', 'invalid_argument'),
      ),
    );

    await expectLater(
      client.userPlaylist(),
      throwsA(
        isA<KugouApiException>()
            .having((error) => error.status, 'status', -1)
            .having((error) => error.kind, 'kind', 'invalid_argument'),
      ),
    );

    await expectLater(
      client.captchaSent(mobile: '123'),
      throwsA(isA<KugouApiException>().having(
        (error) => error.kind,
        'kind',
        'invalid_argument',
      )),
    );

    await expectLater(
      client.loginCellphone(mobile: '13800138000', code: ''),
      throwsA(isA<KugouApiException>().having(
        (error) => error.kind,
        'kind',
        'invalid_argument',
      )),
    );

    for (final call in <Future<KugouResponse> Function()>[
      client.loginToken,
      client.loginDevice,
      client.userDetail,
    ]) {
      await expectLater(
        call(),
        throwsA(isA<KugouApiException>().having(
          (error) => error.kind,
          'kind',
          'invalid_argument',
        )),
      );
    }
  });

  test('closed clients reject new work', () async {
    final client = KugouClient.create();
    await client.close();

    expect(client.serverNow, throwsA(isA<KugouClientClosedException>()));
    await client.close();
  });

  test('upstream errors expose structured diagnostics', () {
    const error = KugouApiException(
      status: -7,
      kind: 'upstream',
      message: 'Parameter Error',
      payload: <String, Object?>{
        'kind': 'upstream',
        'message': 'Parameter Error',
        'code': 152,
        'body': <String, Object?>{'error_code': 152},
      },
    );

    expect(error.upstreamCode, 152);
    expect(error.upstreamBody, <String, Object?>{'error_code': 152});
    expect(error.toString(), contains('upstreamCode: 152'));
    expect(error.toDiagnosticString(), contains('"error_code": 152'));
  });

  test('accepts a nested reference cookie object as a session', () {
    final config = KugouClientConfig.fromSessionJson(
      '{"cookie":{"token":"secret","userid":"42",'
      '"KUGOU_API_MID":"device-mid"}}',
    );

    expect(config.session?['token'], 'secret');
    expect(config.session?['userid'], '42');
    expect(config.session?['KUGOU_API_MID'], 'device-mid');
  });

  test('reads selected fields from arbitrary response JSON', () {
    const response = KugouResponse(
      upstreamStatus: 200,
      body: <String, Object?>{
        'data': <String, Object?>{
          'page': 1,
          'pagesize': 30,
          'total': 1,
          'lists': <Object?>[
            <String, Object?>{
              'ID': '32155307',
              'MixSongID': '32155307',
              'SongName': '海阔天空',
              'SingerName': 'BEYOND',
              'AlbumID': '973001',
              'AlbumName': '乐与怒',
              'FileHash': 'C41E80A18D1448FA47086372999C7F43',
              'Duration': 324,
              'Image': 'http://example/{size}/cover.jpg',
            },
          ],
        },
      },
      setCookies: <String>[],
    );

    expect(response.intAt(const <Object>['data', 'total']), 1);
    expect(
      response.stringAt(const <Object>['data', 'lists', 0, 'ID']),
      '32155307',
    );
    expect(
      response.stringAt(const <Object>['data', 'lists', 0, 'SongName']),
      '海阔天空',
    );
    final songs = response.listAt(const <Object>['data', 'lists']);
    expect(songs, hasLength(1));
    expect(songs?.single.stringAt(const <Object>['SingerName']), 'BEYOND');
    expect(songs?.single.intAt(const <Object>['Duration']), 324);
    expect(response.valueAt(const <Object>['missing']), isNull);
  });
}
