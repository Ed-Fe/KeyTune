package io.github.edfe.keytune.plugins.ui

import android.net.Uri
import android.os.Bundle
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.lifecycle.lifecycleScope
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.plugins.exec.PortablePluginWorkerClient
import io.github.edfe.keytune.plugins.install.PortablePluginPackage
import io.github.edfe.keytune.plugins.install.PortablePluginStore
import io.github.edfe.keytune.ui.ListScreen
import io.github.edfe.keytune.ui.Row
import io.github.edfe.keytune.ui.RowAction
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Local package management preview. No installed package is loaded or granted capabilities. */
class PortablePluginsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.portable_plugins_title)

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
    private var busy = false
    private var modal: AlertDialog? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(screenTitle)
        refresh()
    }

    override fun onDestroyView() {
        modal?.dismiss()
        modal = null
        status = null
        busy = false
        super.onDestroyView()
    }

    private fun render() {
        if (!isViewReady) return
        val available = !busy
        showRows(buildList {
            add(Row("plugin_preview", getString(R.string.portable_plugins_preview), getString(R.string.portable_plugins_preview_info)))
            add(Row(
                "plugin_demo", getString(R.string.portable_plugins_demo),
                detail = getString(R.string.portable_plugins_demo_info),
                clickLabel = getString(R.string.open).takeIf { available },
                onClick = if (available) ::runDemo else null,
            ))
            add(Row(
                "plugin_import", getString(R.string.portable_plugins_import),
                detail = getString(R.string.portable_plugins_import_info),
                clickLabel = getString(R.string.open).takeIf { available },
                // .ktplugin is not a registered MIME in every document provider.
                onClick = if (available) ({ picker.launch(arrayOf("*/*")) }) else null,
            ))
            status?.let { add(Row("plugin_status", it)) }
            add(Row("plugin_installed", getString(R.string.portable_plugins_installed), heading = true))
            if (installed.isEmpty() && !busy) add(Row("plugin_empty", getString(R.string.portable_plugins_none)))
            installed.forEach { packageInfo ->
                val manifest = packageInfo.manifest
                add(Row(
                    "installed|${manifest.id}", manifest.name,
                    detail = getString(R.string.portable_plugins_installed_row, manifest.author, manifest.version),
                    clickLabel = getString(R.string.portable_plugins_details).takeIf { available },
                    onClick = if (available) ({ showDetails(packageInfo) }) else null,
                    actions = if (available) listOf(RowAction(getString(R.string.portable_plugins_remove)) {
                        confirmRemoval(packageInfo)
                    }) else emptyList(),
                ))
            }
        }, "")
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
    ) {
        val message = buildString {
            append(getString(R.string.portable_plugins_local_unverified))
            if (old != null) append("\n\n").append(getString(R.string.portable_plugins_replaces, old.manifest.version))
            append("\n\n").append(metadata(review.manifest, review.sha256))
        }
        showModal(
            MaterialAlertDialogBuilder(requireContext())
                .setTitle(if (old == null) R.string.portable_plugins_review else R.string.portable_plugins_review_update)
                .setMessage(message)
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

    private fun showDetails(item: PortablePluginStore.Installed) {
        showModal(
            MaterialAlertDialogBuilder(requireContext())
                .setTitle(R.string.portable_plugins_details)
                .setMessage(getString(R.string.portable_plugins_inactive) + "\n\n" + metadata(item.manifest, item.sha256))
                .setNegativeButton(R.string.close, null)
                .setNeutralButton(R.string.portable_plugins_remove) { _, _ ->
                    // Run after the current Dialog has dismissed, without overriding its listener.
                    view?.post { if (isViewReady && !isHidden && !busy) confirmRemoval(item) }
                },
        )
    }

    private fun confirmRemoval(item: PortablePluginStore.Installed) {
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

    private fun runDemo() {
        if (!isViewReady || busy) return
        val appContext = requireContext().applicationContext
        begin(R.string.portable_plugins_demo_loading)
        viewLifecycleOwner.lifecycleScope.launch {
            try {
                val raw = PortablePluginWorkerClient.runBuiltInDemo(appContext)
                // Still validate the isolated worker's output; the host owns window and actions.
                require(raw.length <= 4096)
                if (!isHidden) showDemo(JSONObject(raw).nativeObject(1))
                finish()
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                finish(R.string.portable_plugins_demo_failed, failure = true)
            }
        }
    }

    private fun showDemo(raw: Map<String, Any?>) {
        val builder = MaterialAlertDialogBuilder(requireContext())
        val context = builder.context
        val pad = (24 * resources.displayMetrics.density).toInt()
        val column = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, pad / 2)
        }
        val sample = PortableViewRenderer.populate(column, raw) { event ->
            if (event["viewId"] == "portable-demo" && event["controlId"] == "preview" && event["type"] == "activate") {
                // This is a local UI acknowledgement, not an invocation or capability grant.
                announce(getString(R.string.portable_plugins_demo_action))
            }
        }
        require(sample.id == "portable-demo")
        column.addView(TextView(context).apply { setText(R.string.portable_plugins_demo_limit) })
        showModal(
            builder.setTitle(R.string.portable_plugins_demo)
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
            else -> throw IllegalArgumentException("Unexpected demo view data")
        }
    }

    companion object {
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
