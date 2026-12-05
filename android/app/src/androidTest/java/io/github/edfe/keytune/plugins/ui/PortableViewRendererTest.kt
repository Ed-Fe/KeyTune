package io.github.edfe.keytune.plugins.ui

import android.content.Context
import android.view.View
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.Spinner
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PortableViewRendererTest {
    @Test
    fun nativeNamesAndActionsFollowDeclaredOrder() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val fixture = instrumentation.context.assets.open("portable-view-parity.json")
            .bufferedReader(Charsets.UTF_8).use { JSONObject(it.readText()) }
        val raw = fixture.getJSONObject("view").toTestMap()
        val expectedEvents = fixture.getJSONArray("events").let { events ->
            List(events.length()) { index -> events.getJSONObject(index).toTestMap() }
        }
        instrumentation.runOnMainSync {
            val container = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
            val actions = mutableListOf<Map<String, Any?>>()
            PortableViewRenderer.populate(container, raw) { actions.add(it) }
            assertEquals(5, container.childCount)
            assertTrue(ViewCompat.isAccessibilityHeading(container.getChildAt(0)))
            val caption = container.getChildAt(1) as TextView
            val input = container.getChildAt(2) as EditText
            val check = container.getChildAt(3) as CheckBox
            val button = container.getChildAt(4) as Button
            assertEquals("Pesquisar mídia", caption.text.toString())
            assertEquals(input.id, caption.labelFor)
            assertEquals("Somente áudio", check.text.toString())
            assertFalse(input.hasFocus())
            assertTrue(actions.isEmpty())
            input.setText("rádio")
            check.performClick()
            button.performClick()
            assertEquals(expectedEvents, actions)
        }
    }
    @Test
    fun selectAndListUseOptionIdsAndSuppressInitialSelection() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            val container = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
            val choices = listOf(
                mapOf("id" to "first", "label" to "Primeira faixa"),
                mapOf("id" to "second", "label" to "Segunda faixa"),
            )
            val raw = mapOf(
                "version" to 1, "id" to "search", "title" to "Busca",
                "controls" to listOf(
                    mapOf("id" to "sort", "kind" to "select", "label" to "Ordenar por",
                        "value" to "first", "options" to choices),
                    mapOf("id" to "results", "kind" to "list", "label" to "Resultados", "options" to choices),
                ),
            )
            val actions = mutableListOf<Map<String, Any?>>()
            PortableViewRenderer.populate(container, raw) { actions.add(it) }
            val spinner = container.getChildAt(1) as Spinner
            val list = container.getChildAt(3) as ListView
            assertEquals(spinner.id, (container.getChildAt(0) as TextView).labelFor)
            assertEquals(list.id, (container.getChildAt(2) as TextView).labelFor)
            val listener = requireNotNull(spinner.onItemSelectedListener)
            listener.onItemSelected(spinner, null, 0, 0)
            assertTrue(actions.isEmpty())
            listener.onItemSelected(spinner, null, 1, 1)
            list.performItemClick(View(context), 0, 0)
            assertEquals(listOf("sort", "results"), actions.map { it["controlId"] })
            assertEquals(listOf("second", "first"), actions.map { it["value"] })
        }
    }

}

private fun JSONObject.toTestMap(): Map<String, Any?> = keys().asSequence().associateWith { key ->
    get(key).toTestValue()
}

private fun Any.toTestValue(): Any? = when {
    this === JSONObject.NULL -> null
    this is JSONObject -> toTestMap()
    this is JSONArray -> List(length()) { index -> get(index).toTestValue() }
    else -> this
}
