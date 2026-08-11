import 'dart:convert';
import 'dart:io';

import 'package:kugou_api/kugou_api.dart';

Future<void> main(List<String> arguments) async {
  final client = KugouClient.create();
  try {
    if (arguments.length == 2 && arguments.first == '--check') {
      final response = await client.loginQrCheck(key: arguments.last);
      final status = response.intAt(const <Object>['data', 'status']);
      final userId = response.stringAt(const <Object>['data', 'userid']);
      stdout.writeln(
        'status=$status${userId == null ? '' : ' userid=$userId'}',
      );
      if (status == 4) {
        final session = client.exportSession();
        stdout.writeln(
          'session updated: token=${session['token'] == null ? 'no' : 'yes'}, '
          'user_id=${session['user_id'] == null ? 'no' : 'yes'}',
        );
      }
      return;
    }

    final response = await client.loginQrKey();
    final key = response.stringAt(const <Object>['data', 'qrcode']);
    final image = response.stringAt(const <Object>['data', 'qrcode_img']);
    if (key == null || image == null) {
      throw const FormatException('QR key response is missing expected fields');
    }
    stdout
      ..writeln('key=$key')
      ..writeln(
        'content=https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode=$key',
      );

    final imageOption = arguments.indexOf('--image');
    if (imageOption >= 0 && imageOption + 1 < arguments.length) {
      final comma = image.indexOf(',');
      if (comma < 0) {
        throw const FormatException('qrcode_img is not a data URL');
      }
      final output = File(arguments[imageOption + 1]);
      await output.writeAsBytes(base64Decode(image.substring(comma + 1)));
      stdout.writeln('image=${output.absolute.path}');
    } else {
      stdout.writeln('pass --image <path.png> to save the QR image');
    }

    if (arguments.contains('--wait')) {
      int? previousStatus;
      for (var attempt = 0; attempt < 150; attempt += 1) {
        await Future<void>.delayed(const Duration(seconds: 2));
        final state = await client.loginQrCheck(key: key);
        final status = state.intAt(const <Object>['data', 'status']);
        if (status != previousStatus) {
          stdout.writeln('status=$status');
          previousStatus = status;
        }
        if (status == 4) {
          final session = client.exportSession();
          stdout.writeln(
            'authorized: token=${session['token'] == null ? 'no' : 'yes'}, '
            'user_id=${session['user_id'] == null ? 'no' : 'yes'}',
          );
          return;
        }
        if (status == 0) {
          stderr.writeln('QR code expired');
          exitCode = 1;
          return;
        }
      }
      stderr.writeln('QR login timed out');
      exitCode = 1;
    }
  } on KugouApiException catch (error) {
    stderr
      ..writeln(error)
      ..writeln(error.toDiagnosticString());
    exitCode = 1;
  } finally {
    await client.close();
  }
}
