package com.k4music.desktop

import com.k4music.desktop.player.runCatchingCancellable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith

class ResolverCancellationTest {
    @Test fun `resolver soft failures do not swallow cancellation`() = runBlocking {
        val cancelled = CancellationException("track skipped")
        val thrown = assertFailsWith<CancellationException> {
            runCatchingCancellable<Int> { throw cancelled }
        }
        assertEquals(cancelled, thrown)
    }

    @Test fun `resolver soft failures still become a failed result`() = runBlocking {
        val result = runCatchingCancellable<Int> { error("offline") }
        assertEquals("offline", result.exceptionOrNull()?.message)
    }
}
