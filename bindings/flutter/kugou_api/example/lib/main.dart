import 'dart:async';
import 'package:flutter/material.dart';
import 'package:kugou_api/kugou_api.dart';

void main() => runApp(const KugouApiExample());

class KugouApiExample extends StatelessWidget {
  const KugouApiExample({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'kugou-api Flutter example',
      theme: ThemeData(colorSchemeSeed: Colors.blue, useMaterial3: true),
      home: const SearchPage(),
    );
  }
}

class SearchPage extends StatefulWidget {
  const SearchPage({super.key});

  @override
  State<SearchPage> createState() => _SearchPageState();
}

class _SearchPageState extends State<SearchPage> {
  final KugouClient _client = KugouClient.create();
  final TextEditingController _keywords = TextEditingController(text: '海阔天空');
  List<Object?> _songs = const <Object?>[];
  String _message = 'ABI ${KugouClient.abiVersion} ready';
  bool _loading = false;

  @override
  void dispose() {
    _keywords.dispose();
    unawaited(_client.close());
    super.dispose();
  }

  Future<void> _search() async {
    setState(() {
      _loading = true;
      _songs = const <Object?>[];
      _message = 'Searching…';
    });
    try {
      final response = await _client.search(keywords: _keywords.text);
      if (mounted) {
        setState(() {
          _songs =
              response.listAt(const <Object>['data', 'lists']) ??
              const <Object?>[];
          _message =
              '${response.intAt(const <Object>['data', 'total']) ?? 0} '
              'results';
        });
      }
    } on KugouApiException catch (error) {
      final diagnostic = error.toDiagnosticString();
      debugPrint('kugou-api request failed:\n$diagnostic');
      if (mounted) {
        setState(() => _message = error.toString());
      }
    } finally {
      if (mounted) {
        setState(() => _loading = false);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('kugou-api')),
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          children: <Widget>[
            TextField(
              controller: _keywords,
              decoration: const InputDecoration(labelText: 'Keywords'),
              onSubmitted: (_) => _search(),
            ),
            const SizedBox(height: 12),
            FilledButton(
              onPressed: _loading ? null : _search,
              child: Text(_loading ? 'Searching…' : 'Search'),
            ),
            const SizedBox(height: 12),
            Text(_message),
            const SizedBox(height: 8),
            Expanded(
              child: ListView.separated(
                itemCount: _songs.length,
                separatorBuilder: (_, _) => const Divider(height: 1),
                itemBuilder: (context, index) {
                  final song = _songs[index];
                  final name = song.stringAt(const <Object>['SongName']) ?? '';
                  final singer =
                      song.stringAt(const <Object>['SingerName']) ?? '';
                  final album =
                      song.stringAt(const <Object>['AlbumName']) ?? '';
                  final id = song.stringAt(const <Object>['ID']) ?? '';
                  final mixSongId =
                      song.stringAt(const <Object>['MixSongID']) ?? '';
                  final hash = song.stringAt(const <Object>['FileHash']) ?? '';
                  return ListTile(
                    title: Text(name),
                    subtitle: SelectableText(
                      '$singer · $album\n'
                      'id: $id  mixSongId: $mixSongId\n'
                      'hash: $hash',
                    ),
                  );
                },
              ),
            ),
          ],
        ),
      ),
    );
  }
}
