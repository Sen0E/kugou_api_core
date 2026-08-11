import 'dart:io';

import 'package:kugou_api/kugou_api.dart';

Future<void> main(List<String> arguments) async {
  final keywords = arguments.isEmpty ? '海阔天空' : arguments.join(' ');
  final client = KugouClient.create();
  try {
    final response = await client.search(keywords: keywords, pageSize: 5);
    final songs =
        response.listAt(const <Object>['data', 'lists']) ?? const <Object?>[];
    for (final song in songs) {
      stdout.writeln(
        '${song.stringAt(const <Object>['ID']) ?? ''}\t'
        '${song.stringAt(const <Object>['SongName']) ?? ''}\t'
        '${song.stringAt(const <Object>['SingerName']) ?? ''}\t'
        '${song.stringAt(const <Object>['FileHash']) ?? ''}',
      );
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
