package io.github.edfe.keytune.convert

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.arthenica.ffmpegkit.FFprobeKit
import com.arthenica.ffmpegkit.ReturnCode
import io.github.edfe.keytune.core.ConversionPlan
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.sin

@RunWith(AndroidJUnit4::class)
class MediaConversionTest {
    @Test
    fun nativeEncodersWritePlayableFilesAndDoNotOverwriteSource() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val directory = File(context.filesDir, "conversion-test").apply { mkdirs() }
        val source = File(directory, "tone.wav")
        val bytes = shortTone()
        source.writeBytes(bytes)
        try {
            suspend fun encode(mode: ConversionPlan.Mode, input: File, format: String): File {
                val name = MediaConversion.convert(
                    context, Uri.fromFile(input), input.name,
                    ConversionPlan.Options(mode, format, videoHeight = 480),
                    Uri.fromFile(directory),
                ) {}
                return File(directory, name).also { assertTrue(it.length() > 0L) }
            }

            val expected = mapOf("mp3" to "mp3", "m4a" to "aac", "ogg" to "vorbis",
                "opus" to "opus", "flac" to "flac", "wav" to "pcm_s16le")
            for ((format, codec) in expected) {
                val result = encode(ConversionPlan.Mode.AUDIO_TO_AUDIO, source, format)
                assertEquals(codec, firstCodec(result, "audio"))
                if (format == "wav") assertEquals("tone (1).wav", result.name)
            }
            val video = encode(ConversionPlan.Mode.AUDIO_TO_VIDEO, source, "mp4")
            assertEquals("h264", firstCodec(video, "video"))
            val webm = encode(ConversionPlan.Mode.VIDEO_TO_VIDEO, video, "webm")
            assertEquals("vp9", firstCodec(webm, "video"))
            assertEquals("opus", firstCodec(webm, "audio"))
            val audio = encode(ConversionPlan.Mode.VIDEO_TO_AUDIO, video, "mp3")
            assertEquals("mp3", firstCodec(audio, "audio"))
            assertTrue(bytes.contentEquals(source.readBytes()))
        } finally {
            directory.deleteRecursively()
        }
    }

    private fun firstCodec(file: File, kind: String): String? {
        val session = FFprobeKit.getMediaInformation(file.absolutePath)
        assertTrue(ReturnCode.isSuccess(session.returnCode))
        return session.mediaInformation.streams.firstOrNull { it.type == kind }?.codec
    }

    private fun shortTone(): ByteArray {
        val rate = 48000
        val frames = 12000
        val data = frames * 2
        return ByteBuffer.allocate(44 + data).order(ByteOrder.LITTLE_ENDIAN).apply {
            put("RIFF".toByteArray()); putInt(36 + data); put("WAVEfmt ".toByteArray())
            putInt(16); putShort(1); putShort(1); putInt(rate); putInt(rate * 2)
            putShort(2); putShort(16); put("data".toByteArray()); putInt(data)
            repeat(frames) { putShort((4000 * sin(2 * PI * 440 * it / rate)).toInt().toShort()) }
        }.array()
    }
}
