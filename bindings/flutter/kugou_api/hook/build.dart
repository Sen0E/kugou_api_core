import 'dart:io';

import 'package:code_assets/code_assets.dart';
import 'package:hooks/hooks.dart';
import 'package:native_toolchain_rust/native_toolchain_rust.dart';

const _assetName = 'src/kugou_api_bindings_generated.dart';
const _cratePath = '../../../crates/kugou-ffi';
const _crateName = 'kugou-ffi';
const _linuxTarget = 'x86_64-unknown-linux-gnu';

void main(List<String> args) async {
  await build(args, (input, output) async {
    if (await _commandSucceeds('rustup', const <String>['--version'])) {
      await const RustBuilder(
        assetName: _assetName,
        cratePath: _cratePath,
      ).run(input: input, output: output);
      return;
    }

    await _buildWithSystemCargo(input, output);
  });
}

Future<void> _buildWithSystemCargo(
  BuildInput input,
  BuildOutputBuilder output,
) async {
  if (!input.config.buildCodeAssets) {
    return;
  }
  final code = input.config.code;
  if (code.targetOS != OS.linux ||
      code.targetArchitecture != Architecture.x64 ||
      code.linkModePreference == LinkModePreference.static ||
      code.linkModePreference == LinkModePreference.preferStatic) {
    throw UnsupportedError(
      'rustup is required for ${code.targetOS.name}/'
      '${code.targetArchitecture.name} or static builds. Install rustup and '
      'ensure it appears before the system Rust tools on PATH.',
    );
  }

  final crateRoot = input.packageRoot.resolve('$_cratePath/');
  final toolchainFile = File.fromUri(crateRoot.resolve('rust-toolchain.toml'));
  final requiredVersion = RegExp(
    r'^channel\s*=\s*"([^"]+)"',
    multiLine: true,
  ).firstMatch(await toolchainFile.readAsString())?.group(1);
  if (requiredVersion == null) {
    throw StateError('Unable to read the pinned Rust channel.');
  }

  final rustc = await Process.run('rustc', const <String>['--version']);
  if (rustc.exitCode != 0 ||
      !(rustc.stdout as String).startsWith('rustc $requiredVersion ')) {
    throw StateError(
      'rustup is not installed and system rustc does not match the pinned '
      '$requiredVersion toolchain. Found: ${(rustc.stdout as String).trim()}',
    );
  }

  final targetDirectory = input.outputDirectory.resolve('target/');
  await Directory.fromUri(targetDirectory).create(recursive: true);
  final manifest = crateRoot.resolve('Cargo.toml');
  final result = await Process.run('cargo', <String>[
    'build',
    '--release',
    '--manifest-path',
    File.fromUri(manifest).path,
    '--package',
    _crateName,
    '--target',
    _linuxTarget,
    '--target-dir',
    Directory.fromUri(targetDirectory).path,
  ]);
  if (result.exitCode != 0) {
    throw StateError(
      'system cargo build failed:\n${result.stdout}\n${result.stderr}',
    );
  }

  final library = targetDirectory.resolve(
    '$_linuxTarget/release/libkugou_ffi.so',
  );
  if (!File.fromUri(library).existsSync()) {
    throw StateError('Rust build succeeded but ${library.path} was not found.');
  }

  _addWorkspaceDependencies(input.packageRoot.resolve('../../../'), output);
  output.assets.code.add(
    CodeAsset(
      package: input.packageName,
      name: _assetName,
      linkMode: DynamicLoadingBundled(),
      file: library,
    ),
  );
}

void _addWorkspaceDependencies(Uri workspaceRoot, BuildOutputBuilder output) {
  final roots = <Uri>[
    workspaceRoot.resolve('Cargo.toml'),
    workspaceRoot.resolve('Cargo.lock'),
    workspaceRoot.resolve('crates/kugou-api/'),
    workspaceRoot.resolve('crates/kugou-ffi/'),
  ];
  for (final root in roots) {
    final type = FileSystemEntity.typeSync(root.toFilePath());
    if (type == FileSystemEntityType.file) {
      output.dependencies.add(root);
    } else if (type == FileSystemEntityType.directory) {
      for (final entity in Directory.fromUri(root).listSync(recursive: true)) {
        if (entity is File &&
            (entity.path.endsWith('.rs') ||
                entity.path.endsWith('.toml') ||
                entity.path.endsWith('.lock'))) {
          output.dependencies.add(entity.uri);
        }
      }
    }
  }
}

Future<bool> _commandSucceeds(String command, List<String> arguments) async {
  try {
    return (await Process.run(command, arguments)).exitCode == 0;
  } on ProcessException {
    return false;
  }
}
