package io.github.edfe.keytune.data

import android.util.Log
import androidx.core.util.AtomicFile
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException

/**
 * Um arquivo JSON na pasta de dados do app, gravado de forma atômica: um corte de
 * energia não deixa o arquivo pela metade. Um arquivo estragado é guardado ao lado
 * (`.damaged`) e a leitura recomeça vazia, como no KeyTune do Windows.
 */
class JsonFile(directory: File, name: String) {
    private val file = File(directory, name)
    private val atomic = AtomicFile(file)
    private var readFailed = false

    fun read(): JSONObject {
        if (!file.exists()) return JSONObject()
        return try {
            JSONObject(String(atomic.readFully(), Charsets.UTF_8)).also { readFailed = false }
        } catch (exc: JSONException) {
            Log.e(TAG, "Damaged file $file", exc)
            file.renameTo(File(file.parentFile, "${file.nameWithoutExtension}.damaged.json"))
            readFailed = false
            JSONObject()
        } catch (exc: IOException) {
            Log.e(TAG, "Could not read $file", exc)
            readFailed = true
            JSONObject()
        }
    }

    /**
     * Grava; `false` quando não deu, ou quando a última leitura falhou e gravar apagaria o que
     * existe. Uma leitura que dá certo depois libera a gravação de novo.
     */
    fun write(payload: JSONObject): Boolean {
        if (readFailed) return false
        var stream: java.io.FileOutputStream? = null
        return try {
            file.parentFile?.mkdirs()
            stream = atomic.startWrite()
            stream.write(payload.toString(2).toByteArray(Charsets.UTF_8))
            atomic.finishWrite(stream)
            true
        } catch (exc: IOException) {
            Log.e(TAG, "Could not write $file", exc)
            stream?.let { atomic.failWrite(it) }
            false
        }
    }

    private companion object {
        const val TAG = "KeyTuneJson"
    }
}
