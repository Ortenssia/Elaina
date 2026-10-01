export const MAX_CONVERSATION_CHARACTER_CARD_FILE_BYTES = 16 * 1024 * 1024;

/** Preserve raw file bytes; the backend identifies containers and card data. */
export async function conversationCharacterCardFileBase64(file: Pick<File, "size" | "arrayBuffer">): Promise<string> {
  if (!Number.isFinite(file.size) || file.size < 0 || file.size > MAX_CONVERSATION_CHARACTER_CARD_FILE_BYTES) {
    throw new Error("角色卡文件超过 16 MiB，已拒绝读取。");
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes.length > MAX_CONVERSATION_CHARACTER_CARD_FILE_BYTES) {
    throw new Error("角色卡文件超过 16 MiB，已拒绝导入。");
  }
  if (bytes.length === 0) throw new Error("角色卡文件为空。");

  // Whole chunks contain complete base64 groups. Limit each spread so large
  // cards never exceed the JavaScript function-argument limit.
  const chunkSize = 24 * 1024;
  const encodedChunks: string[] = [];
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    encodedChunks.push(btoa(String.fromCharCode(...bytes.subarray(offset, offset + chunkSize))));
  }
  return encodedChunks.join("");
}
