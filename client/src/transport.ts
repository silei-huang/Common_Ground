/** Snapshot payload compression is negotiated per connection; text remains supported. */
export function supportsGzip(): boolean {
  try {
    return (
      typeof DecompressionStream !== "undefined" &&
      !!new DecompressionStream("gzip")
    );
  } catch {
    return false;
  }
}
export async function decodeFrame(
  raw: string | ArrayBuffer,
): Promise<{ text: string; bytes: number }> {
  if (typeof raw === "string")
    return { text: raw, bytes: new TextEncoder().encode(raw).length };
  const text = await new Response(
    new Blob([raw]).stream().pipeThrough(new DecompressionStream("gzip")),
  ).text();
  return { text, bytes: raw.byteLength };
}
