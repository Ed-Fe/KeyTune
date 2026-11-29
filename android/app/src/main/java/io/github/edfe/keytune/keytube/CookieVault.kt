package io.github.edfe.keytune.keytube

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.io.File
import java.nio.ByteBuffer
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Guarda o cookie da sessão do YouTube Music cifrado com uma chave do Android Keystore,
 * que não sai do aparelho. O arquivo fica na pasta que o backup do Android não copia;
 * mesmo copiado, ele não abriria em outro aparelho, porque a chave fica para trás.
 */
class CookieVault(directory: File) {
    private val file = File(directory, "keytube_session.bin")

    fun save(cookie: String): Boolean = try {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val iv = cipher.iv
        val sealed = cipher.doFinal(cookie.toByteArray(Charsets.UTF_8))
        val data = ByteBuffer.allocate(1 + iv.size + sealed.size).put(iv.size.toByte()).put(iv).put(sealed).array()
        val temp = File(file.parentFile, file.name + ".tmp")
        temp.writeBytes(data)
        if (!temp.renameTo(file)) {
            temp.delete()
            false
        } else {
            true
        }
    } catch (exc: Exception) {
        Log.w(TAG, "Could not store the KeyTube session", exc)
        false
    }

    fun load(): String? {
        if (!file.exists()) return null
        return try {
            val data = ByteBuffer.wrap(file.readBytes())
            val ivSize = data.get().toInt()
            if (ivSize !in 12..16) throw IllegalStateException("bad iv")
            val iv = ByteArray(ivSize).also { data.get(it) }
            val sealed = ByteArray(data.remaining()).also { data.get(it) }
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, iv))
            String(cipher.doFinal(sealed), Charsets.UTF_8)
        } catch (exc: Exception) {
            // Chave perdida (o app foi restaurado em outro aparelho) ou arquivo estragado.
            Log.w(TAG, "Could not read the KeyTube session", exc)
            clear()
            null
        }
    }

    /** Apaga a sessão e a chave. */
    fun clear() {
        file.delete()
        try {
            KeyStore.getInstance(KEYSTORE).apply { load(null) }.deleteEntry(ALIAS)
        } catch (exc: Exception) {
            Log.w(TAG, "Could not delete the KeyTube session key", exc)
        }
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val TAG = "CookieVault"
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "keytube_session"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val TAG_BITS = 128
    }
}
