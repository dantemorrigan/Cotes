package io.github.dantemorrigan.cotes.sync

import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import javax.net.ssl.SSLHandshakeException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class SignInTest {
    private val email = "fixture@example.invalid"
    private val profile = GoogleProfile("Test", email, null)

    @Test fun coldConsentThenSuccessfulProfileAndWarmLogin() = runBlocking {
        var calls = 0
        val network = GoogleAuth.Result.Failed(UnknownHostException())
        val granted = GoogleAuth.Result.Token("synthetic")
        val cold = resolveAuthorization(network, ::transientConnection, {}) { calls++; granted }
        assertSame(granted, cold)
        assertEquals(1, calls)
        val verified = verifyProfile(email, (cold as GoogleAuth.Result.Token).token, { error("unexpected refresh") }, {}) { profile }
        assertEquals(profile, verified.profile)
        val warm = resolveAuthorization(null, ::transientConnection, { error("unexpected delay") }) { calls++; granted }
        assertSame(granted, warm)
        assertEquals(2, calls)
    }

    @Test fun initialAuthorizationRetryIsBoundedAndOtherFailuresAreNotRetried() = runBlocking {
        val offline = GoogleAuth.Result.Failed(ConnectException())
        var calls = 0
        assertSame(offline, resolveAuthorization(null, ::transientConnection, {}) { calls++; offline })
        assertEquals(2, calls)
        val denied = GoogleAuth.Result.Failed(SecurityException())
        assertSame(denied, resolveAuthorization(denied, ::transientConnection, {}) { error("cannot retry") })
    }

    @Test fun profileUsesFreshTokenAfterUnauthorizedAndHandlesOneColdTimeout() = runBlocking {
        val calls = mutableListOf<String>()
        val verified = verifyProfile(email, "old", { "new" }, {}) {
            calls.add(it)
            when (calls.size) {
                1 -> throw AuthExpiredException()
                2 -> throw SocketTimeoutException()
                else -> profile
            }
        }
        assertEquals(listOf("old", "new", "new"), calls)
        assertEquals("new", verified.token)
    }

    @Test fun persistentOfflineTlsCancellationAndDeniedAccessAreReported() = runBlocking {
        for (failure in listOf(UnknownHostException(), SocketTimeoutException(), SSLHandshakeException("fixture"),
            CancellationException(), DriveException(403, "forbidden", "fixture"))) {
            var count = 0
            val error = runCatching {
                verifyProfile(email, "fixture", { error("unexpected refresh") }, {}) { count++; throw failure }
            }.exceptionOrNull()
            assertSame(failure, error)
            assertEquals(if (failure is UnknownHostException || failure is SocketTimeoutException) 2 else 1, count)
        }
        assertTrue(runCatching { verifyProfile("other@example.invalid", "fixture", { "" }) { profile } }.isFailure)
    }

    @Test fun realConnectionRefusalCannotBecomeASuccessfulSignIn() = runBlocking {
        val host = java.net.InetAddress.getLoopbackAddress()
        val port = java.net.ServerSocket(0, 1, host).use { it.localPort }
        var calls = 0
        val result = runCatching {
            verifyProfile(email, "fixture", { error("unexpected refresh") }, {}) {
                calls++
                java.net.Socket().use { socket -> socket.connect(java.net.InetSocketAddress(host, port), 1000) }
                profile
            }
        }
        assertTrue(result.exceptionOrNull() is ConnectException)
        assertEquals(2, calls)
    }
}
