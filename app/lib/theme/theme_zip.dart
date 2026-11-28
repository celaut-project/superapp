import 'dart:io' show ZLibDecoder;
import 'dart:math' as math;
import 'dart:typed_data';

// A small reader of .zip files for the theme packages (docs/themes.md). It reads the central
// directory and inflates one file in memory, with a limit on its size: nothing goes to the
// disk, and a "zip bomb" stops at the limit. It reads the two methods that every zip tool
// writes (stored and deflate). Zip64, encryption and archives in more than one part are not
// for a theme of 1 MiB or less: the reader refuses them.

/// The zip cannot be read, or a file in it is larger than the limit.
class ZipReadException implements Exception {
  const ZipReadException(this.message, {this.tooLarge = false});
  final String message;

  /// The file is larger than the limit of [readZipEntry].
  final bool tooLarge;

  @override
  String toString() => 'ZipReadException: $message';
}

/// One file in a zip, from its central directory.
class ZipEntry {
  const ZipEntry._(this.name, this._method, this._flags, this._crc, this.compressedSize, this.size, this._offset);

  /// The path of the file in the zip, with "/" between the folders.
  final String name;
  final int _method;
  final int _flags;
  final int _crc;
  final int compressedSize;

  /// The size of the file that the zip declares. [readZipEntry] does not trust it.
  final int size;
  final int _offset;

  bool get isDirectory => name.endsWith('/');
}

/// True when [bytes] start as a zip does ("PK\x03\x04", or "PK\x05\x06" for an empty one).
bool looksLikeZip(Uint8List bytes) =>
    bytes.length >= 4 && bytes[0] == 0x50 && bytes[1] == 0x4B && (bytes[2] == 3 || bytes[2] == 5) &&
    (bytes[3] == 4 || bytes[3] == 6);

/// The files of [zip], in the order of its central directory.
List<ZipEntry> listZip(Uint8List zip) {
  final data = ByteData.sublistView(zip);
  int u16(int at) => data.getUint16(at, Endian.little);
  int u32(int at) => data.getUint32(at, Endian.little);

  // The end of central directory record: 22 bytes and a comment of 64 KiB or less.
  var end = -1;
  for (var i = zip.length - 22; i >= math.max(0, zip.length - 22 - 0xFFFF); i--) {
    if (u32(i) == 0x06054b50) {
      end = i;
      break;
    }
  }
  if (end < 0) throw const ZipReadException('no end of central directory');
  if (u16(end + 4) != 0 || u16(end + 6) != 0) throw const ZipReadException('an archive in more than one part');
  final count = u16(end + 10);
  final dirSize = u32(end + 12);
  final dirOffset = u32(end + 16);
  if (count == 0xFFFF || dirOffset == 0xFFFFFFFF) throw const ZipReadException('zip64');
  if (dirOffset + dirSize > end) throw const ZipReadException('the central directory is out of the file');

  final entries = <ZipEntry>[];
  var at = dirOffset;
  for (var n = 0; n < count; n++) {
    if (at + 46 > end || u32(at) != 0x02014b50) throw const ZipReadException('a bad central directory');
    final nameLength = u16(at + 28);
    final extraLength = u16(at + 30);
    final commentLength = u16(at + 32);
    if (at + 46 + nameLength > end) throw const ZipReadException('a bad central directory');
    final name = String.fromCharCodes(zip, at + 46, at + 46 + nameLength).replaceAll(r'\', '/');
    entries.add(ZipEntry._(name, u16(at + 10), u16(at + 8), u32(at + 16), u32(at + 20), u32(at + 24), u32(at + 42)));
    at += 46 + nameLength + extraLength + commentLength;
  }
  return entries;
}

/// The bytes of [entry] of [zip], [maxBytes] or less. Throws [ZipReadException] when the file
/// is larger (with [ZipReadException.tooLarge]), encrypted, in another method, or damaged
/// (its CRC-32 differs).
Uint8List readZipEntry(Uint8List zip, ZipEntry entry, {required int maxBytes}) {
  if (entry._flags & 1 != 0) throw const ZipReadException('an encrypted file');
  if (entry.size > maxBytes) throw ZipReadException('${entry.name} is too large', tooLarge: true);
  final data = ByteData.sublistView(zip);
  final at = entry._offset;
  if (at + 30 > zip.length || data.getUint32(at, Endian.little) != 0x04034b50) {
    throw const ZipReadException('a bad local header');
  }
  final start = at + 30 + data.getUint16(at + 26, Endian.little) + data.getUint16(at + 28, Endian.little);
  final stop = start + entry.compressedSize;
  if (stop > zip.length) throw const ZipReadException('the data is out of the file');
  final raw = Uint8List.sublistView(zip, start, stop);

  final Uint8List bytes;
  switch (entry._method) {
    case 0:
      if (raw.length > maxBytes) throw ZipReadException('${entry.name} is too large', tooLarge: true);
      bytes = Uint8List.fromList(raw);
    case 8:
      bytes = _inflate(raw, maxBytes, entry.name);
    default:
      throw ZipReadException('the compression method ${entry._method}');
  }
  if (crc32(bytes) != entry._crc) throw const ZipReadException('the CRC-32 differs');
  return bytes;
}

/// Inflates raw deflate [data] a kilobyte at a time, and stops when the output passes
/// [maxBytes]: a kilobyte inflates to about a megabyte at most.
Uint8List _inflate(Uint8List data, int maxBytes, String name) {
  final sink = _CappedSink(maxBytes);
  final input = ZLibDecoder(raw: true).startChunkedConversion(sink);
  try {
    for (var i = 0; i < data.length; i += 1024) {
      input.add(Uint8List.sublistView(data, i, math.min(i + 1024, data.length)));
    }
    input.close();
  } on _TooLarge {
    throw ZipReadException('$name is too large', tooLarge: true);
  } on FormatException {
    throw const ZipReadException('bad deflate data');
  }
  return sink.out.takeBytes();
}

class _TooLarge implements Exception {
  const _TooLarge();
}

class _CappedSink implements Sink<List<int>> {
  _CappedSink(this.max);
  final int max;
  final out = BytesBuilder(copy: false);

  @override
  void add(List<int> chunk) {
    out.add(chunk);
    if (out.length > max) throw const _TooLarge();
  }

  @override
  void close() {}
}

final Uint32List _crcTable = () {
  final table = Uint32List(256);
  for (var n = 0; n < 256; n++) {
    var c = n;
    for (var k = 0; k < 8; k++) {
      c = c & 1 != 0 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1;
    }
    table[n] = c;
  }
  return table;
}();

/// The CRC-32 of [bytes], as zip writes it.
int crc32(List<int> bytes) {
  var c = 0xFFFFFFFF;
  for (final b in bytes) {
    c = _crcTable[(c ^ b) & 0xFF] ^ (c >>> 8);
  }
  return (c ^ 0xFFFFFFFF) >>> 0;
}
