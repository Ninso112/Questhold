// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.hero

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import androidx.core.graphics.scale
import java.io.ByteArrayOutputStream
import java.io.IOException

/** Edge of the square picture sent to the server; it accepts at most 1 MB. */
const val PICTURE_SIZE = 512
private const val JPEG_QUALITY = 85

/** The largest centred square of a w×h image: (left, top, edge). */
fun centerSquare(
    width: Int,
    height: Int,
): Triple<Int, Int, Int> {
    val edge = minOf(width, height)
    return Triple((width - edge) / 2, (height - edge) / 2, edge)
}

/** Largest power of two that keeps the shorter side at least [target] when decoding. */
fun sampleSize(
    width: Int,
    height: Int,
    target: Int,
): Int {
    var sample = 1
    while (minOf(width, height) / (sample * 2) >= target) sample *= 2
    return sample
}

/**
 * The picked photo as a square JPEG of [PICTURE_SIZE] px, or null if it cannot be read. Android 9+
 * also applies the photo's rotation (EXIF).
 */
fun squareJpeg(
    resolver: ContentResolver,
    uri: Uri,
): ByteArray? =
    try {
        decode(resolver, uri)?.let { bitmap ->
            val (left, top, edge) = centerSquare(bitmap.width, bitmap.height)
            val square = Bitmap.createBitmap(bitmap, left, top, edge, edge)
            val scaled = square.scale(PICTURE_SIZE, PICTURE_SIZE)
            ByteArrayOutputStream().use { out ->
                scaled.compress(Bitmap.CompressFormat.JPEG, JPEG_QUALITY, out)
                out.toByteArray()
            }
        }
    } catch (ignored: IOException) {
        null
    }

private fun decode(
    resolver: ContentResolver,
    uri: Uri,
): Bitmap? =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(resolver, uri)) { decoder, info, _ ->
            val sample = sampleSize(info.size.width, info.size.height, PICTURE_SIZE)
            decoder.setTargetSize(info.size.width / sample, info.size.height / sample)
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
    } else {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        val options =
            BitmapFactory.Options().apply {
                inSampleSize = sampleSize(bounds.outWidth, bounds.outHeight, PICTURE_SIZE)
            }
        resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
    }
