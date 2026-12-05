package io.github.edfe.keytune.ui

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import android.view.View
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.core.os.bundleOf
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.MediaItem
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.R
import io.github.edfe.keytune.convert.MediaConversion
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.ConversionPlan
import io.github.edfe.keytune.core.ConversionPlan.Mode
import io.github.edfe.keytune.library.LibraryEntry
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** Conversão local: as opções do Windows, com destino limitado à pasta autorizada. */
class ConversionFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.conversion_title)
    private val preferences get() = requireContext().getSharedPreferences("media_conversion", 0)
    private var inputs: List<ConversionInput> = emptyList()
    private var loading = true
    private var mode: Mode? = null
    private var targetFormat: String? = null
    private var bitrate = 192
    private var sampleRate = 0
    private var height = 720
    private var sameFolder = true
    private var explicitTree: Uri? = null
    private var validSessionTree: Uri? = null
    private var startAfterPick = false
    private var conversion: Job? = null
    private var cancelDialog: AlertDialog? = null
    private var progress: Progress? = null
    private var result = ""
    private var failures: List<String> = emptyList()

    private data class Progress(val item: Int, val total: Int, val name: String, val percent: Int? = null)

    private val pickFolder = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { response ->
        val runAfterGrant = startAfterPick
        startAfterPick = false
        if (response.resultCode != Activity.RESULT_OK) return@registerForActivityResult
        val data = response.data ?: return@registerForActivityResult
        val tree = data.data ?: return@registerForActivityResult
        val flags = data.flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        if (flags and Intent.FLAG_GRANT_WRITE_URI_PERMISSION == 0) {
            announce(getString(R.string.conversion_folder_denied), AnnounceKind.ERRORS)
            return@registerForActivityResult
        }
        runCatching { requireContext().contentResolver.takePersistableUriPermission(tree, flags) }
        explicitTree = tree
        validSessionTree = tree
        render()
        if (runAfterGrant) {
            if (loading) startAfterPick = true else start()
        }
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(screenTitle)
        setActions(emptyList())
        sameFolder = savedInstanceState?.getBoolean(STATE_SAME) ?: preferences.getBoolean(STATE_SAME, true)
        explicitTree = savedInstanceState?.getString(STATE_TREE)?.let(Uri::parse)
            ?: preferences.getString(STATE_TREE, null)?.let(Uri::parse)
        startAfterPick = savedInstanceState?.getBoolean(STATE_START_AFTER_PICK) ?: false
        val addresses = requireArguments().getStringArrayList(ARG_URIS).orEmpty()
        val names = requireArguments().getStringArrayList(ARG_NAMES).orEmpty()
        val mimes = requireArguments().getStringArrayList(ARG_MIMES).orEmpty()
        val context = requireContext().applicationContext
        render()
        viewLifecycleOwner.lifecycleScope.launch {
            inputs = withContext(Dispatchers.IO) {
                addresses.mapIndexedNotNull { index, address ->
                    ConversionInput.resolve(
                        context, Uri.parse(address), names.getOrNull(index)?.ifBlank { null }, mimes.getOrNull(index)?.ifBlank { null },
                    )
                }
            }
            val possible = modes()
            val last = savedInstanceState?.getString(STATE_MODE) ?: preferences.getString(STATE_MODE, null)
            mode = possible.firstOrNull { it.name == last } ?: possible.firstOrNull()
            loadOptions()
            targetFormat = savedInstanceState?.getString(STATE_FORMAT)?.takeIf { it in formats() } ?: targetFormat
            bitrate = savedInstanceState?.getInt(STATE_BITRATE)?.takeIf { it in ConversionPlan.AUDIO_BITRATES } ?: bitrate
            sampleRate = savedInstanceState?.getInt(STATE_RATE)?.takeIf { it in ConversionPlan.SAMPLE_RATES } ?: sampleRate
            height = savedInstanceState?.getInt(STATE_HEIGHT)?.takeIf { it in ConversionPlan.VIDEO_HEIGHTS } ?: height
            loading = false
            render()
            if (startAfterPick && validSessionTree != null) {
                startAfterPick = false
                start()
            }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(STATE_SAME, sameFolder)
        outState.putBoolean(STATE_START_AFTER_PICK, startAfterPick)
        outState.putString(STATE_TREE, explicitTree?.toString())
        outState.putString(STATE_MODE, mode?.name)
        outState.putString(STATE_FORMAT, targetFormat)
        outState.putInt(STATE_BITRATE, bitrate)
        outState.putInt(STATE_RATE, sampleRate)
        outState.putInt(STATE_HEIGHT, height)
    }

    private fun modes(): List<Mode> = inputs.flatMap { ConversionPlan.modes(it.kind) }.distinct()
    private fun formats(): List<String> = mode?.let(ConversionPlan::formats).orEmpty()
    private fun inputsFor(selected: Mode) = inputs.filter { selected in ConversionPlan.modes(it.kind) }

    private fun loadOptions() {
        val available = formats()
        targetFormat = preferences.getString("format_${mode?.name}", null)?.takeIf { it in available }
            ?: ("mp3".takeIf { it in available } ?: "mp4".takeIf { it in available } ?: available.firstOrNull())
        bitrate = preferences.getInt(STATE_BITRATE, 192).takeIf { it in ConversionPlan.AUDIO_BITRATES } ?: 192
        sampleRate = preferences.getInt(STATE_RATE, 0).takeIf { it in ConversionPlan.SAMPLE_RATES } ?: 0
        height = preferences.getInt(STATE_HEIGHT, 720).takeIf { it in ConversionPlan.VIDEO_HEIGHTS } ?: 720
    }

    private fun rememberOptions(selected: Mode, format: String, grants: List<Uri>) {
        preferences.edit().putString(STATE_MODE, selected.name).putString("format_${selected.name}", format)
            .putInt(STATE_BITRATE, bitrate).putInt(STATE_RATE, sampleRate).putInt(STATE_HEIGHT, height)
            .putBoolean(STATE_SAME, sameFolder).apply {
                if (!sameFolder) explicitTree?.takeIf { it in grants }?.let { putString(STATE_TREE, it.toString()) }
            }.apply()
    }

    private fun render() {
        if (!isViewReady) return
        val current = mode
        if (loading || current == null) {
            showRows(emptyList(), getString(if (loading) R.string.loading else R.string.conversion_no_local))
            return
        }
        val converting = progress
        if (converting != null) {
            showRows(listOf(progressRow(converting), action("cancel", R.string.cancel) { confirmCancel() }), "")
            return
        }
        val available = formats()
        val format = targetFormat
        val selectedInputs = inputsFor(current)
        val fromCover = current == Mode.AUDIO_TO_VIDEO
        val outputAudio = current == Mode.VIDEO_TO_AUDIO || current == Mode.AUDIO_TO_AUDIO
        val inputLabel = if (selectedInputs.size == 1) selectedInputs.first().name else getString(
            R.string.conversion_file_count, selectedInputs.size,
        )
        val options = buildList {
            if (result.isNotEmpty()) add(Row("result", result))
            if (failures.isNotEmpty()) add(action("failures", R.string.conversion_view_failures) {
                Dialogs.showText(requireContext(), getString(R.string.conversion_view_failures), failures.joinToString("\n"))
            })
            add(Row(id = "source", title = getString(R.string.conversion_source), detail = inputLabel))
            add(choice("mode", R.string.conversion_mode, modeLabel(current)) {
                val modes = modes()
                Dialogs.choose(requireContext(), getString(R.string.conversion_mode), modes.map {
                    getString(R.string.conversion_mode_and_count, modeLabel(it), inputsFor(it).size)
                }, modes.indexOf(current)) { index ->
                    mode = modes[index]
                    loadOptions()
                    render()
                }
            })
            add(choice("format", R.string.conversion_format, format?.let(::formatLabel).orEmpty()) {
                Dialogs.choose(requireContext(), getString(R.string.conversion_format), available.map(::formatLabel), format?.let(available::indexOf) ?: -1) {
                    targetFormat = available[it]
                    render()
                }
            })
            if (outputAudio && format != null && ConversionPlan.isLossy(format)) {
                val values = ConversionPlan.AUDIO_BITRATES
                add(choice("quality", R.string.conversion_quality, getString(R.string.conversion_kbps, bitrate)) {
                    Dialogs.choose(requireContext(), getString(R.string.conversion_quality), values.map { getString(R.string.conversion_kbps, it) }, values.indexOf(bitrate)) {
                        bitrate = values[it]
                        render()
                    }
                })
            }
            if (outputAudio && format == "opus") {
                add(Row(id = "rate", title = getString(R.string.conversion_rate), detail = getString(R.string.conversion_hz, 48000)))
            } else if (outputAudio) {
                val values = ConversionPlan.SAMPLE_RATES
                add(choice("rate", R.string.conversion_rate, rateLabel(sampleRate)) {
                    Dialogs.choose(requireContext(), getString(R.string.conversion_rate), values.map(::rateLabel), values.indexOf(sampleRate)) {
                        sampleRate = values[it]
                        render()
                    }
                })
            }
            if (fromCover) {
                val values = ConversionPlan.VIDEO_HEIGHTS
                add(choice("height", R.string.conversion_resolution, "${height}p") {
                    Dialogs.choose(requireContext(), getString(R.string.conversion_resolution), values.map { "${it}p" }, values.indexOf(height)) {
                        height = values[it]
                        render()
                    }
                })
                add(Row(id = "cover", title = getString(R.string.conversion_cover_hint)))
            }
            if (current == Mode.VIDEO_TO_VIDEO) add(Row(id = "remux", title = getString(R.string.conversion_remux_hint)))
            add(choice("destination", R.string.conversion_destination, getString(if (sameFolder) R.string.conversion_same_folder else R.string.conversion_other_folder)) {
                Dialogs.choose(requireContext(), getString(R.string.conversion_destination), listOf(
                    getString(R.string.conversion_same_folder), getString(R.string.conversion_other_folder),
                ), if (sameFolder) 0 else 1) {
                    sameFolder = it == 0
                    explicitTree = null
                    validSessionTree = null
                    render()
                }
            })
            add(choice("folder", R.string.conversion_choose_folder, explicitTree?.let(::folderLabel).orEmpty()) { openPicker() })
            add(action("start", R.string.conversion_start) { start() })
        }
        showRows(options, "")
    }

    private fun progressRow(state: Progress): Row = Row(
        id = "progress",
        title = getString(R.string.conversion_progress, state.item, state.total, state.name),
        detail = state.percent?.let { getString(R.string.conversion_percent, it) }.orEmpty(),
    )

    private fun choice(id: String, label: Int, value: String, run: () -> Unit) =
        Row(id = id, title = getString(label), detail = value, clickLabel = getString(R.string.prefs_change), onClick = run)

    private fun action(id: String, label: Int, run: () -> Unit) =
        Row(id = id, title = getString(label), clickLabel = getString(label), onClick = run)

    private fun rateLabel(rate: Int) = if (rate == 0) getString(R.string.conversion_rate_original) else getString(R.string.conversion_hz, rate)

    private fun modeLabel(value: Mode) = getString(when (value) {
        Mode.AUDIO_TO_VIDEO -> R.string.conversion_audio_video
        Mode.VIDEO_TO_AUDIO -> R.string.conversion_video_audio
        Mode.AUDIO_TO_AUDIO -> R.string.conversion_audio_audio
        Mode.VIDEO_TO_VIDEO -> R.string.conversion_video_video
    })

    private fun formatLabel(value: String) = when (value) {
        "m4a" -> "M4A (AAC)"
        "ogg" -> "OGG (Vorbis)"
        "opus" -> "Opus"
        "webm" -> "WebM"
        "flac" -> getString(R.string.conversion_flac)
        "wav" -> getString(R.string.conversion_wav)
        else -> value.uppercase(java.util.Locale.ROOT)
    }

    private fun folderLabel(tree: Uri): String = runCatching {
        DocumentsContract.getTreeDocumentId(tree).substringAfterLast('/').substringAfterLast(':').ifBlank {
            getString(R.string.conversion_folder_selected)
        }
    }.getOrDefault(getString(R.string.conversion_folder_selected))

    private fun openPicker(autoStart: Boolean = false) {
        startAfterPick = autoStart
        val initial = if (sameFolder) {
            mode?.let(::inputsFor)?.mapNotNull { it.parentId }?.distinct()?.singleOrNull()
                ?.let { DocumentsContract.buildDocumentUri(ConversionInput.EXTERNAL, it) }
        } else explicitTree
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or Intent.FLAG_GRANT_PREFIX_URI_PERMISSION,
        )
        if (initial != null) intent.putExtra(DocumentsContract.EXTRA_INITIAL_URI, initial)
        if (sameFolder) announce(getString(R.string.conversion_pick_original))
        try {
            pickFolder.launch(intent)
        } catch (_: android.content.ActivityNotFoundException) {
            startAfterPick = false
            announce(getString(R.string.conversion_folder_denied), AnnounceKind.ERRORS)
        }
    }

    private fun writableTrees() = requireContext().contentResolver.persistedUriPermissions
        .filter { it.isWritePermission }.map { it.uri }

    private fun destination(context: android.content.Context, source: ConversionInput, grants: List<Uri>, explicit: Uri?, useSame: Boolean): Uri? {
        if (!useSame) return explicit
        if (source.uri.scheme == "file") {
            val allowed = runCatching {
                val parent = source.uri.path?.let { File(it).canonicalFile.parentFile } ?: return@runCatching null
                val roots = listOfNotNull(context.filesDir, context.getExternalFilesDir(null))
                Uri.fromFile(parent).takeIf {
                    roots.any { root ->
                        val directory = root.canonicalPath
                        parent.path == directory || parent.path.startsWith("$directory${File.separator}")
                    }
                }
            }.getOrNull()
            if (allowed != null) return allowed
        }
        return source.parentId?.let { ConversionInput.writableFolder(context, it, grants) } ?: explicit?.takeIf { source.parentId == null }
    }

    private fun start() {
        if (conversion?.isActive == true) return
        val selectedMode = mode ?: return
        val format = targetFormat ?: return
        val requested = inputsFor(selectedMode)
        if (requested.isEmpty()) return
        val options = ConversionPlan.Options(selectedMode, format, bitrate, sampleRate, height)
        val context = requireContext().applicationContext
        val window = main
        val saved = writableTrees()
        val explicit = explicitTree?.takeIf { it in saved || it == validSessionTree }
        val grants = saved + listOfNotNull(validSessionTree)
        val useSame = sameFolder
        conversion = viewLifecycleOwner.lifecycleScope.launch {
            val destinations = withContext(Dispatchers.IO) {
                requested.map { destination(context, it, grants, explicit, useSame) }
            }
            if (destinations.any { it == null }) {
                if (explicit == null) openPicker(autoStart = true)
                else announce(getString(R.string.conversion_folder_denied), AnnounceKind.ERRORS)
                return@launch
            }
            rememberOptions(selectedMode, format, saved)
            setCanGoBack(true)
            result = ""
            failures = emptyList()
            var done = 0
            val errors = mutableListOf<String>()
            var lastSaved = ""
            try {
                for ((index, source) in requested.withIndex()) {
                    val state = Progress(index + 1, requested.size, source.name)
                    progress = state
                    render()
                    try {
                        lastSaved = withContext(Dispatchers.IO) {
                            MediaConversion.convert(context, source.uri, source.name, options, destinations[index]!!) { percent ->
                                window.runOnUiThread {
                                    if (isViewReady && progress?.item == state.item && progress?.percent != percent) {
                                        progress = state.copy(percent = percent)
                                        replaceRow(progressRow(state.copy(percent = percent)))
                                    }
                                }
                            }
                        }
                        done++
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (failed: Exception) {
                        android.util.Log.w("KeyTuneConversion", "Local conversion failed", failed)
                        errors += source.name
                    }
                }
                result = when {
                    done == 1 && requested.size == 1 -> getString(R.string.conversion_done_one, lastSaved)
                    errors.isEmpty() -> getString(R.string.conversion_done_all, done)
                    else -> getString(R.string.conversion_done_partial, done, errors.size)
                }
                failures = errors.toList()
                announce(result, if (done == 0) AnnounceKind.ERRORS else AnnounceKind.CONFIRMATIONS)
            } catch (_: CancellationException) {
                if (isViewReady && isResumed) {
                    result = getString(R.string.conversion_cancelled, done)
                    announce(result, AnnounceKind.CONFIRMATIONS)
                }
            } finally {
                progress = null
                if (isViewReady) {
                    setCanGoBack(false)
                    render()
                }
            }
        }
    }

    override fun onDestroyView() {
        cancelDialog?.dismiss()
        cancelDialog = null
        super.onDestroyView()
    }

    override fun onBack() {
        confirmCancel()
    }

    /** Assim como no Windows, repetir o atalho diz o andamento e oferece cancelar. */
    fun repeatShortcut() {
        progress?.let { state ->
            val row = progressRow(state)
            announce(listOf(row.title, row.detail).filter { it.isNotEmpty() }.joinToString(". "))
            confirmCancel()
        }
    }

    /** Devolve true quando a ação precisa esperar uma confirmação. */
    internal fun confirmCancel(afterCancel: () -> Unit = {}): Boolean {
        if (cancelDialog?.isShowing == true) return true
        val running = conversion?.takeIf { it.isActive } ?: return false
        val dialog = MaterialAlertDialogBuilder(requireContext())
            .setTitle(R.string.conversion_cancel_title)
            .setPositiveButton(R.string.cancel) { _, _ ->
                running.cancel()
                afterCancel()
            }
            .setNegativeButton(R.string.conversion_keep_running, null)
            .create()
        dialog.setOnDismissListener { if (cancelDialog === dialog) cancelDialog = null }
        cancelDialog = dialog
        dialog.show()
        return true
    }

    companion object {
        private const val ARG_URIS = "uris"
        private const val ARG_NAMES = "names"
        private const val ARG_MIMES = "mimes"
        private const val STATE_MODE = "mode"
        private const val STATE_FORMAT = "format"
        private const val STATE_BITRATE = "bitrate"
        private const val STATE_RATE = "sample_rate"
        private const val STATE_HEIGHT = "height"
        private const val STATE_SAME = "same_folder"
        private const val STATE_START_AFTER_PICK = "start_after_pick"
        private const val STATE_TREE = "tree"
        private const val MAX_FILES = 500

        private fun create(uris: List<String>, names: List<String>, mimes: List<String>) = ConversionFragment().apply {
            arguments = bundleOf(ARG_URIS to ArrayList(uris), ARG_NAMES to ArrayList(names), ARG_MIMES to ArrayList(mimes))
        }

        fun open(window: MainActivity, item: MediaItem) {
            val input = ConversionInput.addressOf(item)
            if (input == null) window.announce(window.getString(R.string.conversion_no_local), AnnounceKind.ERRORS)
            else window.push(create(listOf(input.toString()), emptyList(), emptyList()))
        }

        fun openFolder(window: MainActivity, entries: List<LibraryEntry>) {
            val candidates = entries.filter { entry ->
                !entry.isFolder && !entry.isPlaylist && ConversionPlan.kind(entry.name, entry.mimeType) != null
            }
            if (candidates.isEmpty()) window.announce(window.getString(R.string.conversion_no_local), AnnounceKind.ERRORS)
            else if (candidates.size > MAX_FILES) window.announce(window.getString(R.string.conversion_too_many, MAX_FILES), AnnounceKind.ERRORS)
            else window.push(create(candidates.map { it.uri.toString() }, candidates.map { it.name }, candidates.map { it.mimeType }))
        }
    }
}
