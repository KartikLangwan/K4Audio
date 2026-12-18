package com.k4music.desktop

import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotSame
import kotlin.test.assertTrue

class ShutdownTest {
    @Test fun `shutdown work runs away from the UI caller before completion`() {
        val caller = Thread.currentThread()
        val worker = AtomicReference<Thread>()
        val finished = CountDownLatch(1)
        val completed = CountDownLatch(1)
        launchBackgroundShutdown(
            shutdown = { worker.set(Thread.currentThread()); finished.countDown() },
            onComplete = { completed.countDown() }
        )
        assertTrue(finished.await(5, TimeUnit.SECONDS))
        assertTrue(completed.await(5, TimeUnit.SECONDS))
        assertNotSame(caller, worker.get())
    }

    @Test fun `a failed cleanup step does not skip the remaining steps`() {
        val completed = mutableListOf<String>()
        runShutdownSteps(
            "broken" to { error("close failed") },
            "database" to { completed += "database" }
        )
        assertEquals(listOf("database"), completed)
    }
}
