// Several copied files as one body for the Rust side: before each file its length, as four bytes, the lowest first.

/** The most that a .torrent file may have. */
const MAX_BYTES = 16 * 1024 * 1024;
/** The Rust side takes at most 50 torrents in one go. */
const ENOUGH = 51;

/**
 * A file that cannot be a .torrent file goes without its bytes, so that it is still counted: one that is too large, does
 * not start like one, or cannot be read, such as a folder. Reading ends once there are too many torrents anyway.
 */
export async function copiedFiles(files: Iterable<Blob>): Promise<Uint8Array<ArrayBuffer>> {
  const parts: BlobPart[] = [];
  let torrents = 0;
  for (const file of files) {
    const bytes = await torrentBytes(file);
    const length = new DataView(new ArrayBuffer(4));
    length.setUint32(0, bytes.byteLength, true);
    parts.push(length, bytes);
    if (bytes.byteLength > 0) torrents += 1;
    if (torrents === ENOUGH) break;
  }
  return new Uint8Array(await new Blob(parts).arrayBuffer());
}

async function torrentBytes(file: Blob): Promise<ArrayBuffer> {
  const none = new ArrayBuffer(0);
  if (file.size > MAX_BYTES) return none;
  try {
    return (await file.slice(0, 1).text()) === "d" ? await file.arrayBuffer() : none;
  } catch {
    return none;
  }
}
