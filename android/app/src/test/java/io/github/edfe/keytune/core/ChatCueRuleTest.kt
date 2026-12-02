package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatCueRuleTest {
    private fun message(author: String, text: String, paid: Boolean = false) = ChatCueRule.Message(author, text, paid)

    @Test
    fun mentionIgnoresCaseAndAt() {
        assertTrue(ChatCueRule.mentionsViewer(message("Ana", "oi @eduardo, tudo bem?"), "Eduardo"))
        assertTrue(ChatCueRule.mentionsViewer(message("Ana", "valeu EDUARDO"), "@eduardo"))
        assertFalse(ChatCueRule.mentionsViewer(message("Ana", "oi pessoal"), "Eduardo"))
    }

    @Test
    fun ownMessagesAndUnknownViewerAreNotMentions() {
        assertFalse(ChatCueRule.mentionsViewer(message("@Eduardo", "eu sou o Eduardo"), "eduardo"))
        assertFalse(ChatCueRule.mentionsViewer(message("Ana", "oi Eduardo"), null))
        assertFalse(ChatCueRule.mentionsViewer(message("Ana", "oi Eduardo"), "  "))
    }

    @Test
    fun mentionBeatsPaidBeatsMessage() {
        val plain = message("Ana", "oi")
        val paid = message("Bia", "parabéns", paid = true)
        val mention = message("Caio", "olá Eduardo")
        assertEquals(Cue.CHAT_MENTION, ChatCueRule.cueFor(listOf(plain, paid, mention), "Eduardo"))
        assertEquals(Cue.CHAT_PAID, ChatCueRule.cueFor(listOf(plain, paid), "Eduardo"))
        assertEquals(Cue.CHAT_MESSAGE, ChatCueRule.cueFor(listOf(plain), "Eduardo"))
        assertEquals(Cue.CHAT_PAID, ChatCueRule.cueFor(listOf(plain, paid, mention), null))
    }
}
