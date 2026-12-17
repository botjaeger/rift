// A photo for the Attach menu, from the library or the camera: the rules, with the picker passed
// in (pickPhoto.ts is the phone's, a fake in tests).

import { photoAttachment } from "./pending";
import { MAX_UPLOAD_BYTES } from "./protocol/types";
import type { ClipboardImage, ImageSize } from "./upload";

/** A picked photo's JPEG quality: well within the upload limit, sharp enough to read. */
export const PICKED_QUALITY = 0.8;

/** An image longer than this is a camera's: a screenshot, the largest iPad's too, is shorter and goes as it is, its small text sharp. */
export const SHRINK_OVER = 3000;
/** The long side of a photo scaled down. */
export const PHOTO_LONG_SIDE = 2000;

/** What a photo is scaled to (its long side; the other follows), or null when it goes as it is. */
export function shrunkSize({ width, height }: ImageSize): { width: number } | { height: number } | null {
  if (Math.max(width, height) <= SHRINK_OVER) return null;
  return width >= height ? { width: PHOTO_LONG_SIDE } : { height: PHOTO_LONG_SIDE };
}

export const CAMERA_DENIED = "Rift cannot use the camera. Turn it on in the phone's Settings under Rift, then try again.";
export const PHOTO_UNREADABLE = "The phone could not open that photo. Try another.";

/** The pieces of expo-image-picker a pick uses. */
export interface PhotoPicker {
  /** Asks for the camera (iOS refuses a launch without it); absent for the library, which needs no permission. */
  camera?: () => Promise<{ granted: boolean }>;
  launch(): Promise<{ canceled: boolean; assets?: ({ base64?: string | null; uri?: string } & Partial<ImageSize>)[] | null }>;
  /** Scales a large photo down (shrink.ts); null: it goes as it is. */
  shrink?(uri: string, size: ImageSize): Promise<string | null>;
}

/** The photo the user picks or takes; null when they cancel, else the photo or why not (as a message). */
export async function pickedPhoto(picker: PhotoPicker): Promise<{ ok: true; b64: string } | { ok: false; message: string } | null> {
  if (picker.camera) {
    const granted = await picker.camera().then(
      (r) => r.granted,
      () => false,
    );
    if (!granted) return { ok: false, message: CAMERA_DENIED };
  }
  let r;
  try {
    r = await picker.launch();
  } catch {
    return { ok: false, message: PHOTO_UNREADABLE };
  }
  if (r.canceled) return null;
  const asset = r.assets?.[0];
  const small = asset?.uri && asset.width && asset.height ? await picker.shrink?.(asset.uri, { width: asset.width, height: asset.height }) : null;
  const data = small ?? asset?.base64 ?? null;
  if (data === null) return { ok: false, message: PHOTO_UNREADABLE };
  const photo: ClipboardImage = photoAttachment(data);
  if (photo?.ok) return { ok: true, b64: photo.b64 };
  return { ok: false, message: photo?.reason === "too_large" ? `The photo is larger than ${MAX_UPLOAD_BYTES >> 20} MB.` : PHOTO_UNREADABLE };
}
