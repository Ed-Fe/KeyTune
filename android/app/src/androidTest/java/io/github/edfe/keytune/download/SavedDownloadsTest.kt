package io.github.edfe.keytune.download

import android.content.ContentValues
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.UUID

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = Build.VERSION_CODES.Q)
class SavedDownloadsTest {
    @Test
    fun listsOnlyCompletedFilesInKeyTuneFolders() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val downloads = SavedDownloads(context)
        val targets = DownloadTargets(context)
        val token = UUID.randomUUID().toString()
        val audio = targets.create("$token.mp3", "audio/mpeg", "Test batch")
        val download = targets.create("$token.mp4", "video/mp4", null)
        val resolver = context.contentResolver
        var outside: android.net.Uri? = null
        try {
            outside = resolver.insert(MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, "$token-outside.mp3")
                put(MediaStore.MediaColumns.MIME_TYPE, "audio/mpeg")
                put(MediaStore.MediaColumns.RELATIVE_PATH, "${Environment.DIRECTORY_MUSIC}/${DownloadTargets.FOLDER}-other")
            })
            checkNotNull(outside)
            assertFalse(downloads.entries().any { token in it.name })
            for (target in listOf(audio, download)) {
                target.open().use { it.write(byteArrayOf(1, 2, 3)) }
                target.finish()
            }
            val saved = downloads.entries().filter { token in it.name }
            assertEquals(setOf("$token.mp3", "$token.mp4"), saved.map { it.name }.toSet())
            assertTrue(saved.any { it.folder.endsWith("/KeyTune/Test batch") })
            assertTrue(saved.all { entry -> resolver.openInputStream(entry.uri)?.use { it.read() } == 1 })
        } finally {
            audio.discard()
            download.discard()
            outside?.let { resolver.delete(it, null, null) }
        }
    }
}
