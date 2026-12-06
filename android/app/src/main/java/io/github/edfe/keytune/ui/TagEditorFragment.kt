package io.github.edfe.keytune.ui

import android.net.Uri
import android.os.Bundle
import android.text.InputType
import android.text.format.Formatter
import android.view.View
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.TagRules
import io.github.edfe.keytune.core.TagRules.CoverAction
import io.github.edfe.keytune.core.TagRules.Field
import io.github.edfe.keytune.tags.TagEditing
import io.github.edfe.keytune.tags.TagFiles

/**
 * O editor de tags, como o Ctrl+I do Windows: título, artista, álbum, número da faixa e
 * capa de um arquivo ou de vários de uma vez. Cada campo é uma linha que mostra o valor e
 * expande a edição no mesmo lugar; **Salvar**, ao lado do título, grava.
 *
 * Com vários arquivos, um campo em que eles diferem fica vazio, e vazio mantém o valor de
 * cada um; **Numerar as faixas na ordem da lista** dá a cada um o número da sua posição.
 * Só se grava o que mudou. Se o arquivo está tocando, ele é reaberto no mesmo ponto.
 */
class TagEditorFragment : ListScreen() {
    private lateinit var editing: TagEditing
    private var batch: List<TagEditing.Loaded> = emptyList()
    private var scope = 0
    private var files: List<TagEditing.Loaded> = emptyList()
    private var initial: Map<Field, Pair<String, Boolean>> = emptyMap()
    private val edited = mutableMapOf<Field, String>()
    private val clearFields = mutableSetOf<Field>()
    private var expanded: Field? = null
    private var numberInOrder = false
    private var coverAction = CoverAction.KEEP
    private var cover: TagRules.Cover? = null
    private var coverName = ""
    private var saving = false
    /** O plano que espera a pasta da biblioteca liberar a gravação. */
    private var pendingPlan: List<Pair<TagEditing.Loaded, TagRules.Changes>>? = null

    private val targets: List<TagEditing.Target>
        get() {
            val args = requireArguments()
            val uris = args.getStringArrayList(ARG_URIS).orEmpty()
            val names = args.getStringArrayList(ARG_NAMES).orEmpty()
            return uris.mapIndexed { index, uri -> TagEditing.Target(Uri.parse(uri), names.getOrNull(index).orEmpty()) }
        }

    override val screenTitle: String get() = getString(R.string.tags_title)

    private val pickImage = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) loadCover(uri)
    }

    private val allowWrite = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree: Uri? ->
        val plan = pendingPlan
        pendingPlan = null
        if (tree == null || plan == null) {
            announce(getString(R.string.tags_not_saved))
            return@registerForActivityResult
        }
        if (tree != app.library.rootUri) {
            announce(getString(R.string.tags_wrong_folder))
            return@registerForActivityResult
        }
        try {
            app.library.setRoot(tree)
        } catch (exc: SecurityException) {
            announce(getString(R.string.tags_not_saved))
            return@registerForActivityResult
        }
        if (!app.library.hasWriteAccess()) {
            announce(getString(R.string.tags_still_read_only))
            return@registerForActivityResult
        }
        write(plan)
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        editing = TagEditing(requireContext().applicationContext)
        setCanGoBack(false)
        load()
    }

    override fun onDestroy() {
        if (::editing.isInitialized && !saving) editing.cleanUp()
        super.onDestroy()
    }

    /** Enquanto grava, o Voltar só avisa: sair no meio deixaria um arquivo pela metade. */
    override fun onBack() {
        announce(getString(R.string.tags_wait))
    }

    // --- Ler ---------------------------------------------------------------------

    private fun load() {
        val list = targets
        setHeading(heading(list))
        setActions(emptyList())
        showRows(emptyList(), getString(R.string.tags_reading))
        announce(getString(R.string.tags_reading))
        background(work = { editing.load(list) }, onError = { showRows(emptyList(), getString(R.string.tags_error_damaged)) }) { result ->
            val oldScope = scope
            val selectedUri = if (oldScope > 0) files.singleOrNull()?.target?.uri else null
            batch = result.files
            scope = if (selectedUri == null) 0 else batch.indexOfFirst { it.target.uri == selectedUri } + 1
            setScope(scope, reset = oldScope != scope && scope == 0)
            if (files.isEmpty()) {
                val message = result.failures.firstOrNull()?.second?.let(::problemText) ?: getString(R.string.tags_error_damaged)
                showRows(emptyList(), message)
                announce(message)
                return@background
            }
            setActions(listOf(ScreenAction(getString(R.string.tags_save)) { save() }))
            refresh(focus = 0)
            if (result.failures.isNotEmpty()) {
                announce(getString(R.string.tags_some_skipped, result.failures.size))
            }
        }
    }

    private fun heading(list: List<TagEditing.Target>): String =
        if (list.size == 1) {
            getString(R.string.tags_heading_one, list.first().name)
        } else {
            getString(R.string.tags_heading_many, list.size)
        }

    // --- As linhas ---------------------------------------------------------------

    private fun refresh(focus: Int? = null) {
        if (!isViewReady) return
        val rows = buildList {
            if (batch.size > 1) add(scopeRow())
            for (field in Field.entries) {
                add(fieldRow(field))
                if (field == expanded && !(field == Field.TRACK && numberInOrder)) add(editorRow(field))
            }
            if (files.size > 1) add(numberRow())
            add(coverRow())
        }
        showRows(rows, "", focus)
    }

    private fun label(field: Field): String = getString(
        when (field) {
            Field.TITLE -> R.string.tags_field_title
            Field.ARTIST -> R.string.tags_field_artist
            Field.ALBUM -> R.string.tags_field_album
            Field.TRACK -> R.string.tags_field_track
        },
    )

    private fun scopeRow(): Row = Row(
        id = "scope",
        title = getString(R.string.tags_apply_to),
        detail = if (scope == 0) getString(R.string.tags_all_selected) else files.single().target.name,
        clickLabel = getString(R.string.prefs_change),
        onClick = ::chooseScope,
    )

    private fun chooseScope() {
        if (saving) return
        val options = listOf(getString(R.string.tags_all_selected)) + batch.mapIndexed { index, file ->
            getString(R.string.tags_file_line, index + 1, file.target.name)
        }
        Dialogs.choose(requireContext(), getString(R.string.tags_apply_to), options, scope) { index ->
            if (index == scope) return@choose
            val changeScope = {
                setScope(index)
                refresh(focus = 0)
            }
            if (makePlan().isNotEmpty() || !trackIsValid()) {
                Dialogs.confirm(
                    requireContext(),
                    getString(R.string.tags_apply_to),
                    getString(R.string.tags_finish_scope),
                    getString(R.string.tags_discard),
                    onConfirm = changeScope,
                )
            } else {
                changeScope()
            }
        }
    }

    private fun setScope(index: Int, reset: Boolean = true) {
        scope = index
        files = if (index == 0) batch else listOf(batch[index - 1])
        initial = TagRules.initialValues(files.map { it.tags })
        if (reset) {
            edited.clear()
            clearFields.clear()
            expanded = null
            numberInOrder = false
            coverAction = CoverAction.KEEP
        }
        if (files.isNotEmpty()) setHeading(heading(files.map { it.target }))
    }

    private fun valueOf(field: Field): String = edited[field] ?: initial[field]?.first.orEmpty()

    private fun fieldRow(field: Field): Row {
        if (field == Field.TRACK && numberInOrder) {
            return Row(id = field.name, title = label(field), detail = getString(R.string.tags_numbering_detail))
        }
        val value = valueOf(field).trim()
        val detail = when {
            field in clearFields -> getString(R.string.tags_clear_pending)
            value.isNotEmpty() -> value
            initial[field]?.second == true -> getString(R.string.tags_differs)
            initial[field]?.first?.isNotEmpty() == true -> getString(R.string.tags_keep_existing)
            else -> getString(R.string.tags_empty)
        }
        val open = expanded == field
        return Row(
            id = field.name,
            title = label(field),
            detail = if (open) getString(R.string.prefs_value_help, detail, getString(R.string.tags_field_expanded)) else detail,
            clickLabel = getString(if (open) R.string.tags_close_field else R.string.prefs_change),
            onClick = {
                if (!saving) {
                    expanded = if (open) null else field
                    refresh()
                }
            },
        )
    }

    private fun editorRow(field: Field): Row {
        val help = if (field == Field.TRACK) getString(R.string.tags_track_help) else ""
        val inputType = if (field == Field.TRACK) InputType.TYPE_CLASS_TEXT
        else InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_WORDS
        val clearLabel = getString(when (field) {
            Field.TITLE -> R.string.tags_clear_title
            Field.ARTIST -> R.string.tags_clear_artist
            Field.ALBUM -> R.string.tags_clear_album
            Field.TRACK -> R.string.tags_clear_track
        })
        return Row(
            id = "${field.name}_edit",
            title = label(field),
            detail = help,
            editor = RowEditor(
                value = valueOf(field),
                inputType = inputType,
                clearLabel = clearLabel,
                clear = field in clearFields,
                enabled = !saving,
                onText = { if (!saving) edited[field] = it },
                onClear = { checked ->
                    if (!saving) {
                        if (checked) clearFields.add(field) else clearFields.remove(field)
                        replaceRow(fieldRow(field))
                    }
                },
            ),
        )
    }

    private fun numberRow(): Row = Row(
        id = "number",
        title = getString(R.string.tags_number_in_order),
        detail = getString(R.string.tags_number_in_order_help),
        clickLabel = getString(R.string.prefs_switch),
        checked = numberInOrder,
        onClick = {
            if (!saving) {
                numberInOrder = !numberInOrder
                if (numberInOrder && expanded == Field.TRACK) expanded = null
                refresh()
            }
        },
    )

    private fun coverRow(): Row {
        val choice = when (coverAction) {
            CoverAction.KEEP -> getString(R.string.tags_cover_keep)
            CoverAction.REMOVE -> getString(R.string.tags_cover_remove)
            CoverAction.REPLACE -> getString(R.string.tags_cover_use, coverName)
        }
        return Row(
            id = "cover",
            title = getString(R.string.tags_cover),
            detail = getString(R.string.prefs_value_help, choice, coverSummary()),
            clickLabel = getString(R.string.prefs_change),
            onClick = ::chooseCover,
        )
    }

    /** O que os arquivos têm de capa hoje, com as frases do Windows. */
    private fun coverSummary(): String {
        val tags = files.map { it.tags }
        if (tags.size == 1) {
            val only = tags.first()
            if (!only.hasCover) return getString(R.string.tags_cover_none)
            val kind = TagRules.coverKind(only.coverMime).ifEmpty { getString(R.string.tags_cover_image) }
            return getString(R.string.tags_cover_has, kind, Formatter.formatShortFileSize(requireContext(), only.coverSize.toLong()))
        }
        val withCover = tags.count { it.hasCover }
        return when (withCover) {
            0 -> getString(R.string.tags_cover_none_all)
            tags.size -> getString(R.string.tags_cover_all)
            else -> getString(R.string.tags_cover_some, withCover, tags.size)
        }
    }

    private fun chooseCover() {
        if (saving) return
        val options = buildList {
            add(getString(R.string.tags_cover_keep) to { coverAction = CoverAction.KEEP })
            add(getString(R.string.tags_cover_remove) to { coverAction = CoverAction.REMOVE })
            if (cover != null) add(getString(R.string.tags_cover_use, coverName) to { coverAction = CoverAction.REPLACE })
            add(getString(R.string.tags_cover_pick) to { pickImage.launch(arrayOf(TagRules.MIME_JPEG, TagRules.MIME_PNG)) })
        }
        val checked = when (coverAction) {
            CoverAction.KEEP -> 0
            CoverAction.REMOVE -> 1
            CoverAction.REPLACE -> 2
        }
        Dialogs.choose(requireContext(), getString(R.string.tags_cover), options.map { it.first }, checked) { which ->
            options.getOrNull(which)?.second?.invoke()
            replaceRow(coverRow())
        }
    }

    private fun loadCover(uri: Uri) {
        val context = requireContext().applicationContext
        val atScope = files
        background(
            work = {
                val name = TagEditing.displayName(context, uri)
                val bytes = context.contentResolver.openInputStream(uri)?.use { input ->
                    // Lê só até passar do limite: uma imagem enorme não vai toda para a memória.
                    val buffer = java.io.ByteArrayOutputStream()
                    val chunk = ByteArray(64 * 1024)
                    while (buffer.size() <= TagRules.MAX_COVER_BYTES) {
                        val read = input.read(chunk)
                        if (read < 0) break
                        buffer.write(chunk, 0, read)
                    }
                    buffer.toByteArray()
                } ?: ByteArray(0)
                name to bytes
            },
            onError = { announce(getString(R.string.tags_error_cover_type)) },
        ) { (name, bytes) ->
            if (saving || atScope !== files) return@background
            val mime = TagRules.coverMimeFor(bytes)
            when {
                bytes.size > TagRules.MAX_COVER_BYTES -> announce(getString(R.string.tags_error_cover_size))
                mime.isEmpty() -> announce(getString(R.string.tags_error_cover_type))
                else -> {
                    cover = TagRules.Cover(bytes, mime)
                    coverName = name
                    coverAction = CoverAction.REPLACE
                    replaceRow(coverRow())
                    announce(
                        getString(
                            R.string.tags_cover_chosen,
                            name,
                            TagRules.coverKind(mime),
                            Formatter.formatShortFileSize(requireContext(), bytes.size.toLong()),
                        ),
                    )
                }
            }
        }
    }

    // --- Gravar ------------------------------------------------------------------

    private fun save() {
        if (saving) {
            announce(getString(R.string.tags_wait))
            return
        }
        if (!trackIsValid()) {
            expanded = Field.TRACK
            val trackIndex = Field.entries.indexOf(Field.TRACK) + if (batch.size > 1) 1 else 0
            refresh(focus = trackIndex)
            announce(getString(R.string.tags_error_track))
            return
        }
        val plan = makePlan()
        if (plan.isEmpty()) {
            announce(getString(R.string.tags_nothing_changed))
            return
        }
        setBusy(true)
        announce(getString(R.string.tags_saving))
        background(
            work = { plan.filterNot { editing.canWrite(it.first.target.uri) } },
            onError = { setBusy(false) },
        ) { readOnly ->
            setBusy(false)
            val library = app.library
            if (readOnly.isNotEmpty() && readOnly.all { library.contains(it.first.target.uri) } && !library.hasWriteAccess()) {
                askWriteAccess(plan)
            } else {
                write(plan)
            }
        }
    }

    private fun trackIsValid(): Boolean =
        numberInOrder || Field.TRACK in clearFields || edited[Field.TRACK]?.let(TagRules::trackIsValid) != false

    private fun makePlan(): List<Pair<TagEditing.Loaded, TagRules.Changes>> {
        val values = Field.entries.associateWith(::valueOf)
        val byId = files.associateBy { it.tags.id }
        return TagRules.plan(files.map { it.tags }, values, numberInOrder, coverAction, cover, clearFields)
            .mapNotNull { (tags, changes) -> byId[tags.id]?.let { it to changes } }
    }

    /**
     * A pasta da biblioteca foi escolhida só para leitura (antes desta versão, o app guardava
     * só a leitura). O seletor do sistema abre de novo, na mesma pasta, para liberar a gravação.
     */
    private fun askWriteAccess(plan: List<Pair<TagEditing.Loaded, TagRules.Changes>>) {
        val root = app.library.rootEntry()
        Dialogs.confirm(
            requireContext(),
            getString(R.string.tags_allow_write_title),
            getString(R.string.tags_allow_write_message, root?.name.orEmpty()),
            getString(R.string.tags_allow_write_continue),
        ) {
            pendingPlan = plan
            allowWrite.launch(app.library.rootUri)
        }
    }

    private fun write(plan: List<Pair<TagEditing.Loaded, TagRules.Changes>>) {
        setBusy(true)
        announce(getString(R.string.tags_saving))
        val playing = playingTargets(plan.map { it.first.target.uri })
        background(
            work = { editing.save(plan) },
            onError = {
                setBusy(false)
                announce(getString(R.string.tags_not_saved))
            },
        ) { result ->
            setBusy(false)
            reopenIfPlaying(playing, result.written.map { it.uri })
            if (result.failures.isEmpty()) {
                announce(
                    if (result.written.size == 1) getString(R.string.tags_saved_one)
                    else getString(R.string.tags_saved_many, result.written.size),
                )
                parentFragmentManager.popBackStack()
                return@background
            }
            val lines = result.failures.joinToString("\n") { (target, problem) -> "${target.name}: ${problemText(problem)}" }
            val summary = getString(R.string.tags_saved_with_failures, result.written.size, result.failures.size)
            announce(summary)
            Dialogs.showText(requireContext(), summary, lines)
        }
    }

    private fun setBusy(busy: Boolean) {
        saving = busy
        setCanGoBack(busy)
        if (expanded != null) refresh()
    }

    /** Se o arquivo que toca agora vai ser gravado: a posição para reabrir no mesmo ponto. */
    private fun playingTargets(uris: List<Uri>): Pair<Int, Long>? {
        val player = main.hub.controller ?: return null
        if (player.mediaItemCount == 0) return null
        val current = player.currentMediaItem ?: return null
        val location = current.requestMetadata.mediaUri ?: return null
        if (uris.none { it == location }) return null
        return player.currentMediaItemIndex to player.currentPosition
    }

    /**
     * O player já abriu o arquivo antigo; ele é reaberto no mesmo ponto para tocar o novo e
     * mostrar as tags novas. A repetição A-B se desfaz, como no Windows.
     */
    private fun reopenIfPlaying(playing: Pair<Int, Long>?, written: List<Uri>) {
        playing ?: return
        main.hub.run { player ->
            val (index, position) = playing
            val location = player.getMediaItemAt(index.coerceAtMost(player.mediaItemCount - 1)).requestMetadata.mediaUri
            if (location == null || written.none { it == location }) return@run
            val items = (0 until player.mediaItemCount).map { player.getMediaItemAt(it) }
            val playWhenReady = player.playWhenReady
            player.setMediaItems(items, index, position)
            player.playWhenReady = playWhenReady
            player.prepare()
        }
    }

    private fun problemText(problem: TagFiles.Problem): String = getString(
        when (problem) {
            TagFiles.Problem.UNSUPPORTED -> R.string.tags_error_unsupported
            TagFiles.Problem.READ_ONLY -> R.string.tags_error_read_only
            TagFiles.Problem.DAMAGED -> R.string.tags_error_damaged
        },
    )

    companion object {
        private const val ARG_URIS = "uris"
        private const val ARG_NAMES = "names"

        fun create(targets: List<TagEditing.Target>): TagEditorFragment = TagEditorFragment().apply {
            arguments = bundleOf(
                ARG_URIS to ArrayList(targets.map { it.uri.toString() }),
                ARG_NAMES to ArrayList(targets.map { it.name }),
            )
        }

        /** O editor de um item do player, se ele é um arquivo cujas tags dá para editar. */
        fun targetOf(item: androidx.media3.common.MediaItem): TagEditing.Target? {
            val location = item.requestMetadata.mediaUri?.toString() ?: item.mediaId
            if (!TagEditing.isTaggable(location)) return null
            val uri = Uri.parse(location)
            return TagEditing.Target(uri, TagEditing.nameFromUri(uri))
        }

        /** Abre o editor para [targets], só com os arquivos que aceitam tags. */
        fun open(main: MainActivity, targets: List<TagEditing.Target>) {
            val taggable = targets.filter { it.isTaggable }
            if (taggable.isEmpty()) {
                main.announce(main.getString(R.string.tags_none_taggable))
                return
            }
            main.push(create(taggable))
        }
    }
}
