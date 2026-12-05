package dev.botjaeger.rift.term

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import kotlin.math.ceil

/**
 * Draws the colour emoji the core asks for with the platform's own text stack (Paint reaches the
 * system emoji font, COLRv1 included) and hands back straight RGBA. Runs on the UI thread after a
 * frame; a screen asks for a handful of clusters once, then they are cached in the core.
 */
object EmojiRaster {
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

  /** Answers every pending request; true when any picture was kept (draw another frame). */
  fun answer(core: Long): Boolean {
    val requests = RiftCore.nativeTakeEmojiRequests(core) ?: return false
    var kept = false
    for (line in requests.split('\n')) {
      if (line.isEmpty()) continue
      val parts = line.split('\t', limit = 3)
      if (parts.size != 3) continue
      val key = parts[0].toLongOrNull() ?: continue
      val px = parts[1].toIntOrNull() ?: continue
      val picture = draw(parts[2], px)
      if (picture == null) {
        RiftCore.nativeForgetEmoji(core, key)
      } else {
        kept = RiftCore.nativePutEmoji(core, key, picture.first, picture.second, picture.third) || kept
      }
    }
    return kept
  }

  private fun draw(text: String, px: Int): Triple<Int, Int, ByteArray>? {
    paint.textSize = px.toFloat()
    val m = paint.fontMetrics
    val w = ceil(paint.measureText(text)).toInt()
    val h = ceil(m.descent - m.ascent).toInt()
    if (w <= 0 || h <= 0 || w > 4096 || h > 4096) return null
    val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    Canvas(bmp).drawText(text, 0f, -m.ascent, paint)
    // getPixels gives straight (unpremultiplied) ARGB; the core wants RGBA bytes
    val argb = IntArray(w * h)
    bmp.getPixels(argb, 0, w, 0, 0, w, h)
    bmp.recycle()
    val out = ByteArray(w * h * 4)
    for (i in argb.indices) {
      val p = argb[i]
      out[i * 4] = (p shr 16 and 0xff).toByte()
      out[i * 4 + 1] = (p shr 8 and 0xff).toByte()
      out[i * 4 + 2] = (p and 0xff).toByte()
      out[i * 4 + 3] = (p ushr 24).toByte()
    }
    return Triple(w, h, out)
  }
}
