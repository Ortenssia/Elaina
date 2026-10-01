export const MAX_STARDUST_RESOURCE_FILE_BYTES = 16 * 1024 * 1024;
export const MAX_STARDUST_RESOURCE_IMAGE_BYTES = 8 * 1024 * 1024;

const isImageContainer = (bytes: Uint8Array) => {
  const startsWith = (prefix: number[]) => prefix.every((value, index) => bytes[index] === value);
  return startsWith([137, 80, 78, 71, 13, 10, 26, 10])
    || startsWith([255, 216, 255])
    || (startsWith([82, 73, 70, 70]) && bytes[8] === 87 && bytes[9] === 69 && bytes[10] === 66 && bytes[11] === 80);
};

/** Send selected bytes intact; native extraction validates the actual content. */
export async function stardustResourceFileBase64(file: Pick<File, "size" | "arrayBuffer">): Promise<string> {
  if (!Number.isSafeInteger(file.size) || file.size < 0 || file.size > MAX_STARDUST_RESOURCE_FILE_BYTES) {
    throw new Error("文件超过 16 MiB，已拒绝读取。");
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes.length > MAX_STARDUST_RESOURCE_FILE_BYTES) throw new Error("文件超过 16 MiB，已拒绝导入。");
  if (bytes.length !== file.size) throw new Error("文件读取不完整，请重新选择文件。");
  if (!bytes.length) throw new Error("文件为空。");
  if (isImageContainer(bytes) && bytes.length > MAX_STARDUST_RESOURCE_IMAGE_BYTES) throw new Error("图片超过 8 MiB，已拒绝导入。");

  // Every complete chunk has three-byte groups and a bounded argument count.
  const chunks: string[] = [];
  for (let offset = 0; offset < bytes.length; offset += 24 * 1024) {
    chunks.push(btoa(String.fromCharCode(...bytes.subarray(offset, offset + 24 * 1024))));
  }
  return chunks.join("");
}
