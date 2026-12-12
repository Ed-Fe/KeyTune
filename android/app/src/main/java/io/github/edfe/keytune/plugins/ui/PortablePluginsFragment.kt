package io.github.edfe.keytune.plugins.ui

import android.net.Uri
import android.os.Bundle
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.lifecycle.lifecycleScope
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.plugins.PluginCompatibility
import io.github.edfe.keytune.plugins.PluginPlatform
import io.github.edfe.keytune.plugins.PluginRuntime
import io.github.edfe.keytune.plugins.PortableMarketplace
import io.github.edfe.keytune.plugins.exec.PortablePlaybackSnapshot
import io.github.edfe.keytune.plugins.exec.PortablePluginWorkerClient
import io.github.edfe.keytune.plugins.install.PortablePluginPackage
import io.github.edfe.keytune.plugins.install.PortablePluginStore
import io.github.edfe.keytune.ui.Dialogs
import io.github.edfe.keytune.ui.ListScreen
import io.github.edfe.keytune.ui.MainActivity
import io.github.edfe.keytune.ui.ReadingDialog
import io.github.edfe.keytune.ui.Row
import io.github.edfe.keytune.ui.RowAction
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Discover, inspect and manage portable plugins without activating any package on download. */
class PortablePluginsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.portable_plugins_title)

    private val launcherOnly: Boolean get() = arguments?.getBoolean(ARG_LAUNCHER) == true

    private val store: PortablePluginStore
        get() = PortablePluginStore(File(requireContext().noBackupFilesDir, STORE_DIRECTORY))
    private var pendingDocument: Uri? = null
    private val picker = registerForActivityResult(ActivityResultContracts.OpenDocument()) { result ->
        if (result != null) {
            pendingDocument = result
            consumePickedDocument()
        }
    }
    private var installed = emptyList<PortablePluginStore.Installed>()
    private var status: String? = null
    private var catalog: List<PortablePluginStore.Candidate>? = null
    private var catalogLoading = false
    private var catalogFailed = false
    private var query = ""

    private var busy = false
    private var modal: AlertDialog? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(screenTitle)
        refresh()
        if (!launcherOnly) refreshCatalog()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (launcherOnly && !hidden && isViewReady && !busy) refresh()
    }

    override fun onDestroyView() {
        modal?.dismiss()
        modal = null
        status = null
        busy = false
        catalogLoading = false
        super.onDestroyView()
    }

    private fun render() {
        if (!isViewReady) return
        val available = !busy
        showRows(buildList {
            if (!launcherOnly) {
                add(Row("plugin_marketplace", getString(R.string.portable_plugins_marketplace), heading = true))
                marketplaceRows(available)
                add(Row(
                    "plugin_import", getString(R.string.portable_plugins_import),
                    detail = getString(R.string.portable_plugins_import_info),
                    clickLabel = getString(R.string.open).takeIf { available },
                    // .ktplugin is not a registered MIME in every document provider.
                    onClick = if (available) ({ picker.launch(arrayOf("*/*")) }) else null,
                ))
            }
            status?.let { add(Row("plugin_status", it)) }
            add(Row("plugin_installed", getString(R.string.portable_plugins_installed), heading = true))
            if (installed.isEmpty() && !busy) add(Row("plugin_empty", getString(R.string.portable_plugins_none)))
            installed.forEach { packageInfo ->
                val manifest = packageInfo.manifest
                val runnable = canOpen(manifest)
                add(Row(
                    "installed|${manifest.id}", manifest.name,
                    detail = getString(if (runnable) R.string.portable_plugins_installed_row
                        else R.string.portable_plugins_installed_unavailable, manifest.author, manifest.version),
                    clickLabel = getString(if (runnable) R.string.portable_plugins_open else R.string.portable_plugins_details)
                        .takeIf { available },
                    onClick = if (!available) null else ({
                        if (runnable) openPluginSession(packageInfo) else showDetails(packageInfo)
                    }),
                    actions = if (available) buildList {
                        if (runnable) add(RowAction(getString(R.string.portable_plugins_details)) { showDetails(packageInfo) })
                        add(RowAction(getString(R.string.portable_plugins_remove)) { confirmRemoval(packageInfo) })
                    } else emptyList(),
                ))
            }
            if (launcherOnly && available) {
                add(Row(
                    "plugin_manage", getString(R.string.portable_plugins_manage),
                    clickLabel = getString(R.string.open),
                    onClick = { main.push(PortablePluginsFragment()) },
                ))
            }
        }, "")
    }

    private fun MutableList<Row>.marketplaceRows(available: Boolean) {
        val entries = catalog.orEmpty()
        add(Row(
            "plugin_search", getString(R.string.portable_plugins_search),
            detail = query.takeIf(String::isNotEmpty).orEmpty(),
            clickLabel = getString(R.string.portable_plugins_search).takeIf { available },
            onClick = if (available) ::searchCatalog else null,
        ))
        add(Row(
            "plugin_refresh", getString(R.string.portable_plugins_refresh_catalog),
            clickLabel = getString(R.string.portable_plugins_refresh_catalog).takeIf { available && !catalogLoading },
            onClick = if (available && !catalogLoading) ::refreshCatalog else null,
        ))
        when {
            catalogLoading -> add(Row("plugin_catalog_status", getString(R.string.portable_plugins_catalog_loading)))
            catalogFailed -> add(Row("plugin_catalog_status", getString(R.string.portable_plugins_catalog_error)))
            catalog != null && entries.isEmpty() ->
                add(Row("plugin_catalog_status", getString(R.string.portable_plugins_catalog_empty)))
        }
        val matches = entries.filter { PortableMarketplace.matches(it.entry, query) }
        if (entries.isNotEmpty() && matches.isEmpty()) {
            add(Row("plugin_no_matches", getString(R.string.portable_plugins_no_matches)))
        }
        matches.forEach { candidate ->
            val entry = candidate.entry
            val issue = candidate.runtimeIssue
            val current = installed.firstOrNull { it.manifest.id == entry.id }
            val currentVersion = current?.sha256 == entry.sha256
            val trustedAddress = PortableMarketplace.isPackageUrl(entry.downloadUrl)
            val download = available && !catalogFailed && !catalogLoading && !currentVersion &&
                issue == null && trustedAddress
            val action = if (current == null) R.string.portable_plugins_download else R.string.portable_plugins_update
            val label = when {
                currentVersion -> R.string.portable_plugins_catalog_installed
                issue == PluginCompatibility.Issue.APP_VERSION -> R.string.portable_plugins_requires_update
                issue != null || !trustedAddress -> R.string.portable_plugins_catalog_unsupported
                else -> action
            }
            add(Row(
                "catalog|${entry.id}", entry.name,
                detail = listOf(entry.description, getString(R.string.portable_plugins_catalog_identity, entry.author, entry.version),
                    getString(label)).filter(String::isNotBlank).joinToString("\n"),
                clickLabel = getString(action).takeIf { download },
                onClick = if (download) ({ downloadPlugin(candidate) }) else null,
            ))
        }
    }

    private fun refreshCatalog() {
        if (!isViewReady || catalogLoading) return
        catalogLoading = true
        val localStore = store
        render()
        viewLifecycleOwner.lifecycleScope.launch {
            try {
                catalog = withContext(Dispatchers.IO) {
                    localStore.discover(PortableMarketplace.catalogBytes(), PortableMarketplace.HOST_API,
                        BuildConfig.VERSION_NAME, setOf(PluginRuntime.JAVASCRIPT))
                }.sortedBy { it.entry.name.lowercase(java.util.Locale.ROOT) }
                catalogFailed = false
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                catalogFailed = true
            }
            catalogLoading = false
            render()
            if (!isHidden && catalogFailed) announce(getString(R.string.portable_plugins_catalog_error), AnnounceKind.ERRORS)
        }
    }

    private fun searchCatalog() {
        Dialogs.askFields(
            requireContext(), getString(R.string.portable_plugins_search),
            getString(R.string.portable_plugins_search_help),
            listOf(Dialogs.Field(getString(R.string.portable_plugins_search_term), initial = query)),
        ) { values ->
            query = values.single().take(160)
            render()
            if (catalog != null && !catalogFailed) {
                val matches = catalog.orEmpty().count { PortableMarketplace.matches(it.entry, query) }
                announce(if (matches == 0) getString(R.string.portable_plugins_no_matches)
                    else getString(R.string.portable_plugins_catalog_results, matches))
            }
            null
        }
    }

    private fun downloadPlugin(candidate: PortablePluginStore.Candidate) {
        if (busy || catalogLoading || catalogFailed || candidate.runtimeIssue != null) return
        val localStore = store
        begin(R.string.portable_plugins_downloading)
        onIo(
            work = {
                val bytes = PortableMarketplace.packageBytes(candidate.entry)
                val review = bytes.inputStream().use { localStore.inspect(it, candidate) }
                review to localStore.installed(review.manifest.id)
            },
            errorMessage = R.string.portable_plugins_download_error,
        ) { (review, old) ->
            finish()
            if (isHidden) return@onIo
            if (old?.sha256 == review.sha256) finish(R.string.portable_plugins_already_installed)
            else confirmImport(review, old, fromCatalog = true)
        }
    }

    private fun begin(@androidx.annotation.StringRes message: Int) {
        busy = true
        status = getString(message)
        render()
    }

    private fun finish(@androidx.annotation.StringRes message: Int? = null, failure: Boolean = false) {
        busy = false
        status = message?.let { getString(it) }
        render()
        status?.let { announce(it, if (failure) AnnounceKind.ERRORS else AnnounceKind.GENERAL) }
        consumePickedDocument()
    }

    private fun consumePickedDocument() {
        if (!isViewReady || isHidden || busy) return
        val uri = pendingDocument ?: return
        pendingDocument = null
        importDocument(uri)
    }

    private fun <T> onIo(
        work: () -> T,
        @androidx.annotation.StringRes errorMessage: Int,
        result: (T) -> Unit,
    ) = viewLifecycleOwner.lifecycleScope.launch {
        val outcome = try {
            withContext(Dispatchers.IO) { work() }
        } catch (error: CancellationException) {
            throw error
        } catch (_: Exception) {
            if (isViewReady) finish(errorMessage, failure = true)
            return@launch
        }
        if (isViewReady) result(outcome)
    }

    private fun refresh() {
        val localStore = store
        begin(R.string.portable_plugins_loading)
        onIo(
            work = { localStore.listInstalled() },
            errorMessage = R.string.portable_plugins_storage_error,
        ) { rows ->
            installed = rows
            finish()
        }
    }

    private fun importDocument(uri: Uri) {
        if (!isViewReady || isHidden || busy) return
        if (uri.scheme != "content") {
            finish(R.string.portable_plugins_invalid, failure = true)
            return
        }
        val resolver = requireContext().contentResolver
        val localStore = store
        begin(R.string.portable_plugins_inspecting)
        onIo(
            work = {
                val review = requireNotNull(resolver.openInputStream(uri)).use { localStore.inspect(it) }
                review to localStore.installed(review.manifest.id)
            },
            errorMessage = R.string.portable_plugins_invalid,
        ) { (review, old) ->
            finish()
            if (isHidden) return@onIo
            if (old?.sha256 == review.sha256) {
                finish(R.string.portable_plugins_already_installed)
            } else {
                confirmImport(review, old)
            }
        }
    }

    private fun confirmImport(
        review: PortablePluginPackage.Inspection,
        old: PortablePluginStore.Installed?,
        fromCatalog: Boolean = false,
    ) {
        val message = buildString {
            append(getString(if (fromCatalog) R.string.portable_plugins_catalog_review else R.string.portable_plugins_local_unverified))
            if (old != null) append("\n\n").append(getString(R.string.portable_plugins_replaces, old.manifest.version))
            if (!canOpen(review.manifest)) {
                append("\n\n").append(getString(R.string.portable_plugins_cannot_open))
            }
            append("\n\n").append(metadata(review.manifest, review.sha256))
        }
        Cues.play(Cue.QUESTION)
        showModal(
            ReadingDialog.setPlainText(MaterialAlertDialogBuilder(requireContext()), message)
                .setTitle(if (old == null) R.string.portable_plugins_review else R.string.portable_plugins_review_update)
                .setNegativeButton(R.string.cancel, null)
                .setPositiveButton(if (old == null) R.string.portable_plugins_install else R.string.portable_plugins_replace) { _, _ ->
                    if (!isViewReady || isHidden || busy) return@setPositiveButton
                    val localStore = store
                    mutate {
                        localStore.install(review, PortablePluginStore.Consent(review.sha256, old?.sha256))
                    }
                },
        )
    }

    private fun canOpen(manifest: PortablePluginPackage.Manifest): Boolean =
        PortablePluginStore.supportsView(manifest) &&
            manifest.compatibility.apiVersion == PortableMarketplace.HOST_API &&
            manifest.compatibility.issue(PluginPlatform.ANDROID, PortableMarketplace.HOST_API, BuildConfig.VERSION_NAME,
                setOf(PluginRuntime.JAVASCRIPT)) == null

    private fun showDetails(item: PortablePluginStore.Installed) {
        showModal(
            ReadingDialog.setPlainText(
                MaterialAlertDialogBuilder(requireContext()),
                getString(R.string.portable_plugins_inactive) + "\n\n" + metadata(item.manifest, item.sha256),
            )
                .setTitle(R.string.portable_plugins_details)
                .setNegativeButton(R.string.close, null)
                .apply {
                    if (canOpen(item.manifest)) setPositiveButton(R.string.portable_plugins_open) { _, _ ->
                        view?.post { if (isViewReady && !isHidden && !busy) openPluginSession(item) }
                    }
                }
                .setNeutralButton(R.string.portable_plugins_remove) { _, _ ->
                    // Run after the current Dialog has dismissed, without overriding its listener.
                    view?.post { if (isViewReady && !isHidden && !busy) confirmRemoval(item) }
                },
        )
    }

    private fun confirmRemoval(item: PortablePluginStore.Installed) {
        Cues.play(Cue.QUESTION)
        showModal(
            MaterialAlertDialogBuilder(requireContext())
                .setTitle(R.string.portable_plugins_remove)
                .setMessage(getString(R.string.portable_plugins_remove_question, item.manifest.name, item.manifest.version))
                .setNegativeButton(R.string.cancel, null)
                .setPositiveButton(R.string.portable_plugins_remove) { _, _ ->
                    if (!isViewReady || isHidden || busy) return@setPositiveButton
                    val localStore = store
                    mutate(removing = true) {
                        check(localStore.uninstall(item.manifest.id, item.sha256))
                    }
                },
        )
    }

    private fun mutate(removing: Boolean = false, action: () -> Unit) {
        val localStore = store
        begin(if (removing) R.string.portable_plugins_removing else R.string.portable_plugins_installing)
        onIo(
            work = {
                action()
                localStore.listInstalled()
            },
            errorMessage = R.string.portable_plugins_storage_error,
        ) { rows ->
            installed = rows
            finish(if (removing) R.string.portable_plugins_removed else R.string.portable_plugins_saved)
        }
    }

    private fun metadata(manifest: PortablePluginPackage.Manifest, digest: String): String = buildList {
        add(getString(R.string.portable_plugins_identity, manifest.name, manifest.author, manifest.version))
        manifest.description.takeIf(String::isNotBlank)?.let(::add)
        add(getString(R.string.portable_plugins_identifier, manifest.id))
        add(getString(R.string.portable_plugins_target, manifest.compatibility.apiVersion.orEmpty(),
            manifest.compatibility.minimumAppVersion.orEmpty()))
        val unknown = getString(R.string.portable_plugins_no_requests)
        val permissions = manifest.permissions.sorted().joinToString("\n") { permission ->
            getString(permissionLabels.getValue(permission))
        }
        add(getString(R.string.portable_plugins_permissions, permissions.ifEmpty { unknown }))
        if (manifest.origins.isNotEmpty()) {
            add(getString(R.string.portable_plugins_origins, manifest.origins.sorted().joinToString("\n")))
        }
        add(getString(R.string.portable_plugins_fingerprint, digest))
    }.joinToString("\n\n")

    private fun openPluginSession(item: PortablePluginStore.Installed) {
        if (!isViewReady || isHidden || busy || !canOpen(item.manifest)) return
        if (PortablePluginStore.PLAYBACK_READ !in item.manifest.permissions) {
            openPlugin(item)
            return
        }
        Cues.play(Cue.QUESTION)
        showModal(MaterialAlertDialogBuilder(requireContext())
            .setTitle(R.string.portable_permission_playback_read)
            .setMessage(getString(R.string.portable_plugins_playback_question, item.manifest.name))
            .setNegativeButton(R.string.cancel, null)
            .setPositiveButton(R.string.portable_plugins_open) { _, _ ->
                view?.post { openPlugin(item, playbackAllowed = true) }
            })
    }

    private fun openPlugin(
        item: PortablePluginStore.Installed,
        event: Map<String, Any?>? = null,
        values: Map<String, Any?> = emptyMap(),
        playbackAllowed: Boolean = false,
    ) {
        if (!isViewReady || isHidden || busy || !canOpen(item.manifest)) return
        val appContext = requireContext().applicationContext
        val localStore = store
        val playback = if (playbackAllowed && PortablePluginStore.PLAYBACK_READ in item.manifest.permissions) {
            (activity as? MainActivity)?.hub?.controller?.takeIf { it.currentMediaItem != null }?.let {
                val metadata = it.mediaMetadata
                PortablePlaybackSnapshot.create(metadata.title, metadata.artist, it.isPlaying)
            }
        } else null
        val input = JSONObject().put("event", event?.let { JSONObject(it) } ?: JSONObject.NULL)
            .put("values", JSONObject(values)).toString()
        begin(R.string.portable_plugins_opening)
        viewLifecycleOwner.lifecycleScope.launch {
            try {
                val raw = PortablePluginWorkerClient.runInstalledView(appContext, localStore, item.manifest.id, item.sha256, input, playback)
                require(raw.length <= 32_768)
                finish()
                if (!isHidden) showPlugin(item, JSONObject(raw).nativeObject(1), playbackAllowed)
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                finish(R.string.portable_plugins_open_failed, failure = true)
            }
        }
    }

    private fun showPlugin(
        item: PortablePluginStore.Installed,
        raw: Map<String, Any?>,
        playbackAllowed: Boolean,
    ) {
        val builder = MaterialAlertDialogBuilder(requireContext())
        val context = builder.context
        val pad = (24 * resources.displayMetrics.density).toInt()
        val column = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, pad / 2)
        }
        val values = mutableMapOf<String, Any?>()
        val view = PortableViewRenderer.populate(column, raw) { event ->
            val id = event["controlId"] as? String ?: return@populate
            when (event["type"]) {
                "change" -> values[id] = event["value"]
                "activate" -> openPlugin(item, event, values.toMap(), playbackAllowed)
            }
        }
        view.controls.filter { it.value != null }.forEach { values[it.id] = it.value }
        showModal(
            builder.setTitle(view.title)
                .setView(ScrollView(context).apply { addView(column) })
                .setPositiveButton(R.string.close, null),
        )
    }

    private fun showModal(builder: MaterialAlertDialogBuilder) {
        modal?.dismiss()
        val dialog = builder.create()
        modal = dialog
        dialog.setOnDismissListener { if (modal === dialog) modal = null }
        dialog.show()
    }

    private fun JSONObject.nativeObject(depth: Int): Map<String, Any?> {
        require(depth <= 8)
        return keys().asSequence().associateWith { nativeValue(get(it), depth + 1) }
    }

    private fun nativeValue(value: Any?, depth: Int): Any? {
        require(depth <= 8)
        return when {
            value == null || value === JSONObject.NULL -> null
            value is JSONObject -> value.nativeObject(depth)
            value is JSONArray -> {
                require(value.length() <= 32)
                List(value.length()) { nativeValue(value.get(it), depth + 1) }
            }
            value is Int || value is Boolean || value is String -> value
            else -> throw IllegalArgumentException("Unexpected plugin view data")
        }
    }

    companion object {
        private const val ARG_LAUNCHER = "launcher"

        fun launcher() = PortablePluginsFragment().apply {
            arguments = Bundle().apply { putBoolean(ARG_LAUNCHER, true) }
        }

        internal const val STORE_DIRECTORY = "portable-plugin-preview-archives"
        private val permissionLabels = mapOf(
            "playback.read" to R.string.portable_permission_playback_read,
            "playback.control" to R.string.portable_permission_playback_control,
            "library.read" to R.string.portable_permission_library_read,
            "library.write" to R.string.portable_permission_library_write,
            "network" to R.string.portable_permission_network,
            "filesystem.read" to R.string.portable_permission_filesystem_read,
            "filesystem.write" to R.string.portable_permission_filesystem_write,
            "clipboard" to R.string.portable_permission_clipboard,
            "notifications" to R.string.portable_permission_notifications,
            "ui.menu" to R.string.portable_permission_menu,
            "ui.tab" to R.string.portable_permission_tab,
            "ui.view" to R.string.portable_permission_view,
            "settings" to R.string.portable_permission_settings,
            "youtube_music.read" to R.string.portable_permission_youtube_read,
            "youtube_music.write" to R.string.portable_permission_youtube_write,
            "yt_dlp" to R.string.portable_permission_ytdlp,
            "autodj.analyze" to R.string.portable_permission_autodj,
            "media.source" to R.string.portable_permission_media_source,
        )
    }
}
