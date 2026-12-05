package io.github.edfe.keytune.ui

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import android.view.View
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.fragment.app.DialogFragment
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.download.DownloadAudioQuality
import io.github.edfe.keytune.download.DownloadKind
import io.github.edfe.keytune.download.DownloadOptions
import io.github.edfe.keytune.download.MediaDownloads

/** Mesmas opções para uma faixa ou uma lista, sem mudar a pasta da Biblioteca. */
class DownloadOptionsDialog : DialogFragment() {
    data class Job(val requests: List<MediaDownloads.Request>, val listName: String?, val ignored: Int = 0) {
        val videoAllowed: Boolean get() = requests.all { it.videoId != null }
    }

    // A lista pode ser grande demais para um Bundle. Sobrevive a mudanças de configuração;
    // se o processo morrer, não reinicia um pedido incompleto nem dispara download algum.
    class Pending : ViewModel() {
        var job: Job? = null
    }

    private val pending get() = ViewModelProvider(requireActivity())[Pending::class.java]
    private val downloads get() = (requireActivity().application as KeyTuneApp).downloads
    private val prefs get() = requireContext().getSharedPreferences("media_download_options", Context.MODE_PRIVATE)
    private lateinit var draft: DownloadOptions
    private var job: Job? = null
    private lateinit var summary: TextView
    private lateinit var kind: Button
    private lateinit var audio: Button
    private lateinit var video: Button
    private lateinit var rate: Button
    private lateinit var folder: Button
    private lateinit var resetFolder: Button
    private var draftHasVideo = false
    private var alwaysAsk = true
    private val editingDefaults get() = arguments?.getBoolean(DEFAULTS) == true
    private val resamples get() = draft.kind == DownloadKind.AUDIO &&
        draft.audioQuality != DownloadAudioQuality.ORIGINAL && draft.audioQuality != DownloadAudioQuality.M4A

    private val pickFolder = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode != Activity.RESULT_OK) return@registerForActivityResult
        val data = result.data ?: return@registerForActivityResult
        val uri = data.data ?: return@registerForActivityResult
        val flags = data.flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        val resolver = requireContext().contentResolver
        if (!DocumentsContract.isTreeUri(uri) ||
            flags and Intent.FLAG_GRANT_WRITE_URI_PERMISSION == 0 ||
            runCatching { resolver.takePersistableUriPermission(uri, flags) }.isFailure ||
            !hasWriteGrant(uri)
        ) {
            window().announce(getString(R.string.download_options_folder_denied), AnnounceKind.ERRORS)
            return@registerForActivityResult
        }
        draft = draft.copy(folderUri = uri.toString())
        render()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        job = if (editingDefaults) null else pending.job
        val last = prefs.all
        val options = DownloadOptions(
            kind = enumOrDefault(savedInstanceState?.getString(KIND) ?: last[KIND] as? String, DownloadKind.AUDIO),
            audioQuality = enumOrDefault(savedInstanceState?.getString(AUDIO) ?: last[AUDIO] as? String, DownloadAudioQuality.ORIGINAL),
            videoHeight = (savedInstanceState?.getInt(HEIGHT) ?: last[HEIGHT] as? Int)?.takeIf { it in HEIGHTS } ?: 0,
            sampleRate = (savedInstanceState?.getInt(RATE) ?: last[RATE] as? Int)?.takeIf { it in RATES } ?: 0,
            folderUri = (if (savedInstanceState != null) savedInstanceState.getString(FOLDER) else last[FOLDER] as? String)
                ?.takeIf { hasWriteGrant(Uri.parse(it)) },
        )
        alwaysAsk = savedInstanceState?.getBoolean(ASK, true) ?: prefs.getBoolean(ASK, true)
        draftHasVideo = editingDefaults || job?.videoAllowed == true
        draft = if (draftHasVideo) options else options.copy(kind = DownloadKind.AUDIO)
    }

    override fun onCreateDialog(savedInstanceState: Bundle?): Dialog {
        if (job == null && !editingDefaults) return Dialog(requireContext())
        val context = requireContext()
        val content = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            val padding = (context.resources.displayMetrics.density * 20).toInt()
            setPadding(padding, padding / 2, padding, padding / 2)
        }
        summary = TextView(context).also {
            it.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
            content.addView(it)
        }
        kind = addButton(content) {
            val values = DownloadKind.entries
            choose(R.string.download_options_kind, values.map(::kindLabel), values.indexOf(draft.kind)) {
                draft = draft.copy(kind = values[it])
            }
        }
        audio = addButton(content) {
            val values = DownloadAudioQuality.entries
            choose(R.string.conversion_quality, values.map(::audioLabel), values.indexOf(draft.audioQuality)) {
                draft = draft.copy(audioQuality = values[it])
            }
        }
        video = addButton(content) {
            choose(R.string.conversion_resolution, HEIGHTS.map(::heightLabel), HEIGHTS.indexOf(draft.videoHeight)) {
                draft = draft.copy(videoHeight = HEIGHTS[it])
            }
        }
        rate = addButton(content) {
            choose(R.string.conversion_rate, RATES.map(::rateLabel), RATES.indexOf(draft.sampleRate)) {
                draft = draft.copy(sampleRate = RATES[it])
            }
        }
        folder = addButton(content, ::openPicker)
        resetFolder = addButton(content) {
            draft = draft.copy(folderUri = null)
            render()
        }.apply { setText(R.string.download_options_default_folder) }
        content.addView(CheckBox(context).apply {
            setText(R.string.download_options_always_ask)
            isChecked = alwaysAsk
            setOnCheckedChangeListener { _, asking -> alwaysAsk = asking }
        })
        render()
        return MaterialAlertDialogBuilder(context)
            .setTitle(if (job?.listName == null) R.string.download_options_title else R.string.download_all)
            .setView(ScrollView(context).apply { addView(content) })
            .setPositiveButton(if (editingDefaults) R.string.tags_save else R.string.media_download) { _, _ -> confirm() }
            .setNegativeButton(R.string.cancel, null)
            .create()
    }

    override fun onStart() {
        super.onStart()
        if (job == null && !editingDefaults) dismissAllowingStateLoss()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(KIND, draft.kind.name)
        outState.putString(AUDIO, draft.audioQuality.name)
        outState.putInt(HEIGHT, draft.videoHeight)
        outState.putInt(RATE, draft.sampleRate)
        outState.putString(FOLDER, draft.folderUri)
        outState.putBoolean(ASK, alwaysAsk)
    }

    override fun onDismiss(dialog: android.content.DialogInterface) {
        if (activity?.isChangingConfigurations == false && pending.job === job) pending.job = null
        super.onDismiss(dialog)
    }

    private fun render() {
        val request = job
        if (!::summary.isInitialized || (request == null && !editingDefaults)) return
        summary.visibility = if (request == null) View.GONE else View.VISIBLE
        if (request != null) {
            val batchFolder = request.listName?.let(DownloadNames::folderName)
            val where = downloads.folderText(batchFolder, draft)
            summary.text = buildList {
                add(if (request.listName != null) {
                    getString(R.string.download_all_ask, request.requests.size, where)
                } else request.requests.first().title)
                if (request.ignored > 0) add(getString(R.string.download_all_ignored, request.ignored))
            }.joinToString("\n")
        }
        val isAudio = draft.kind == DownloadKind.AUDIO
        kind.visibility = if (draftHasVideo) View.VISIBLE else View.GONE
        kind.text = choiceLabel(R.string.download_options_kind, kindLabel(draft.kind))
        audio.visibility = if (isAudio) View.VISIBLE else View.GONE
        audio.text = choiceLabel(R.string.conversion_quality, audioLabel(draft.audioQuality))
        video.visibility = if (isAudio) View.GONE else View.VISIBLE
        video.text = choiceLabel(R.string.conversion_resolution, heightLabel(draft.videoHeight))
        rate.visibility = if (resamples) View.VISIBLE else View.GONE
        rate.text = choiceLabel(R.string.conversion_rate, rateLabel(draft.sampleRate))
        folder.text = choiceLabel(R.string.download_options_choose_folder, downloads.folderText(null, draft))
        resetFolder.visibility = if (draft.folderUri == null) View.GONE else View.VISIBLE
    }

    private fun confirm() {
        val request = job
        if (request == null && !editingDefaults) return
        val options = draft.copy(sampleRate = if (resamples) draft.sampleRate else 0)
        prefs.edit().apply {
            if (draftHasVideo) putString(KIND, draft.kind.name)
            if (draft.kind == DownloadKind.AUDIO) {
                putString(AUDIO, draft.audioQuality.name)
                if (resamples) putInt(RATE, draft.sampleRate)
            } else putInt(HEIGHT, draft.videoHeight)
            putString(FOLDER, draft.folderUri)
            putBoolean(ASK, alwaysAsk)
        }.apply()
        if (request == null) return
        DownloadActions.askNotificationsOnce(window())
        if (request.listName == null) downloads.enqueue(request.requests.single().copy(options = options))
        else downloads.enqueueAll(request.requests, request.listName, options = options)
    }

    private fun window() = requireActivity() as MainActivity

    private fun openPicker() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or Intent.FLAG_GRANT_PREFIX_URI_PERMISSION,
        )
        draft.folderUri?.let { intent.putExtra(DocumentsContract.EXTRA_INITIAL_URI, Uri.parse(it)) }
        try {
            pickFolder.launch(intent)
        } catch (_: android.content.ActivityNotFoundException) {
            window().announce(getString(R.string.download_options_folder_denied), AnnounceKind.ERRORS)
        }
    }

    private fun hasWriteGrant(uri: Uri): Boolean = requireContext().contentResolver.persistedUriPermissions
        .any { it.uri == uri && it.isWritePermission }

    private fun addButton(parent: LinearLayout, action: () -> Unit) = Button(parent.context).apply {
        isAllCaps = false
        setOnClickListener { action() }
        parent.addView(this, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT,
        ))
    }

    private fun choose(label: Int, choices: List<String>, checked: Int, change: (Int) -> Unit) {
        Dialogs.choose(requireContext(), getString(label), choices, checked) {
            change(it)
            render()
        }
    }

    private fun choiceLabel(label: Int, value: String) =
        getString(R.string.download_options_label_value, getString(label), value)

    private fun kindLabel(value: DownloadKind) = getString(
        if (value == DownloadKind.AUDIO) R.string.download_options_audio else R.string.download_options_video,
    )

    private fun audioLabel(value: DownloadAudioQuality): String = when (value) {
        DownloadAudioQuality.ORIGINAL -> getString(R.string.download_options_original)
        DownloadAudioQuality.M4A -> "M4A"
        DownloadAudioQuality.MP3_128 -> getString(R.string.download_options_mp3, 128)
        DownloadAudioQuality.MP3_192 -> getString(R.string.download_options_mp3, 192)
        DownloadAudioQuality.MP3_256 -> getString(R.string.download_options_mp3, 256)
        DownloadAudioQuality.MP3_320 -> getString(R.string.download_options_mp3, 320)
        DownloadAudioQuality.FLAC -> getString(R.string.conversion_flac)
    }

    private fun heightLabel(value: Int) = if (value == 0) getString(R.string.download_options_best) else "${value}p"
    private fun rateLabel(value: Int) = if (value == 0) getString(R.string.conversion_rate_original)
        else getString(R.string.conversion_hz, value)

    companion object {
        private const val TAG = "download_options"
        private const val KIND = "kind"
        private const val AUDIO = "audio"
        private const val HEIGHT = "height"
        private const val RATE = "rate"
        private const val FOLDER = "folder"
        private const val ASK = "ask"
        private const val DEFAULTS = "defaults"
        private val HEIGHTS = listOf(0, 2160, 1440, 1080, 720, 480, 360, 240, 144)
        private val RATES = listOf(0, 44100, 48000)

        private inline fun <reified T : Enum<T>> enumOrDefault(name: String?, fallback: T): T =
            enumValues<T>().firstOrNull { it.name == name } ?: fallback

        /** Sem diálogo só para item individual; lotes continuam pedindo confirmação. */
        fun defaultsWithoutPrompt(window: MainActivity, videoAllowed: Boolean): DownloadOptions? {
            val prefs = window.getSharedPreferences("media_download_options", Context.MODE_PRIVATE)
            if (prefs.getBoolean(ASK, true)) return null
            val folder = prefs.getString(FOLDER, null)
            if (folder != null && window.contentResolver.persistedUriPermissions.none {
                it.uri == Uri.parse(folder) && it.isWritePermission
            }) return null
            val kind = if (videoAllowed) enumOrDefault(prefs.getString(KIND, null), DownloadKind.AUDIO) else DownloadKind.AUDIO
            val audio = enumOrDefault(prefs.getString(AUDIO, null), DownloadAudioQuality.ORIGINAL)
            return DownloadOptions(
                kind, audio,
                prefs.getInt(HEIGHT, 0).takeIf { it in HEIGHTS } ?: 0,
                prefs.getInt(RATE, 0).takeIf { it in RATES } ?: 0,
                folder,
            )
        }

        fun showDefaults(window: MainActivity) {
            val manager = window.supportFragmentManager
            if (manager.isStateSaved || manager.findFragmentByTag(TAG) != null) return
            DownloadOptionsDialog().apply {
                arguments = Bundle().apply { putBoolean(DEFAULTS, true) }
            }.showNow(manager, TAG)
        }

        fun show(window: MainActivity, job: Job) {
            val fragments = window.supportFragmentManager
            if (fragments.isStateSaved || fragments.findFragmentByTag(TAG) != null) return
            ViewModelProvider(window)[Pending::class.java].job = job
            DownloadOptionsDialog().showNow(fragments, TAG)
        }
    }
}
