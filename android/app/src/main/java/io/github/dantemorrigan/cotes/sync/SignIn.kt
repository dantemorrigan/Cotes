package io.github.dantemorrigan.cotes.sync

import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.io.EOFException
import kotlinx.coroutines.delay

internal fun transientConnection(e: Throwable): Boolean =
    e is SocketException || e is SocketTimeoutException || e is UnknownHostException || e is EOFException

// Retry only the selected account, never the picker or the consent activity.
// A returned consent Intent is single-use. Re-query Play Services instead of replaying it.
internal suspend fun resolveAuthorization(
    consentResult: GoogleAuth.Result? = null,
    networkError: (Throwable) -> Boolean = GoogleAuth::isNetworkError,
    pause: suspend () -> Unit = { delay(600) },
    authorize: suspend () -> GoogleAuth.Result,
): GoogleAuth.Result {
    val first = consentResult ?: authorize()
    if (first !is GoogleAuth.Result.Failed || !networkError(first.error)) return first
    pause()
    val next = authorize()
    return if (consentResult != null && next is GoogleAuth.Result.NeedsConsent) first else next
}

internal data class VerifiedProfile(val profile: GoogleProfile, val token: String)

// Only GET about is replayed. Never reset the sync base or write account state on failure.
internal suspend fun verifyProfile(
    email: String,
    initial: String,
    renew: suspend (String) -> String,
    pause: suspend () -> Unit = { delay(600) },
    fetch: suspend (String) -> GoogleProfile,
): VerifiedProfile {
    var token = initial
    var refreshed = false
    var retried = false
    while (true) {
        val profile = try {
            fetch(token)
        } catch (e: AuthExpiredException) {
            if (refreshed) throw e
            refreshed = true
            token = renew(token)
            continue
        } catch (e: Exception) {
            if (retried || !transientConnection(e)) throw e
            retried = true
            pause()
            continue
        }
        check(profile.email.isNotBlank() && profile.email.equals(email, ignoreCase = true))
        return VerifiedProfile(profile, token)
    }
}
