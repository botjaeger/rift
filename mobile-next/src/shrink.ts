// Photos scaled down before they go to the computer: a camera's 12 or 48 megapixels are megabytes
// over the relay, and the agents read images at about 2,000 px anyway.

import { ImageManipulator, SaveFormat } from "expo-image-manipulator";
import { shrunkSize } from "./photo";
import { imageBase64, JPEG_QUALITY, type ImageSize } from "./upload";

/** The image at `uri` (a file or a `data:` URI) scaled down, as JPEG base64; null when it is small enough or could not be read. */
export async function shrinkImage(uri: string, size: ImageSize): Promise<string | null> {
  const to = shrunkSize(size);
  if (!to) return null;
  try {
    const image = await ImageManipulator.manipulate(uri).resize(to).renderAsync();
    const saved = await image.saveAsync({ base64: true, compress: JPEG_QUALITY, format: SaveFormat.JPEG });
    return saved.base64 ? imageBase64(saved.base64) : null;
  } catch {
    return null;
  }
}
