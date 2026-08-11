import 'dart:convert';
import 'dart:io';

import 'package:kugou_api/kugou_api.dart';

Future<void> main() async {
  final client = KugouClient.create();
  try {
    final response = await client.serverNow();
    stdout.writeln(const JsonEncoder.withIndent('  ').convert(response.body));
  } on KugouApiException catch (error) {
    stderr
      ..writeln(error)
      ..writeln(error.toDiagnosticString());
    exitCode = 1;
  } finally {
    await client.close();
  }
}
