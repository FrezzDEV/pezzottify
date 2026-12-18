package com.lelloman.pezzottify.android.permission

import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import java.net.InetAddress
import java.net.URI
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Asks for the access Android 17 requires before an app may reach an address on the local network,
 * which is where the home DNS sends this app when it is at home.
 *
 * The manifest must keep declaring the permission: once a version has declared it, Android keeps
 * the access off until the user allows it, even after an update stops declaring it.
 *
 * Create it with the activity, because it registers for the activity's results.
 */
class LocalNetworkPermission(private val activity: ComponentActivity) {
    private var answer: CompletableDeferred<Unit>? = null
    private val launcher = activity.registerForActivityResult(ActivityResultContracts.RequestPermission()) {
        answer?.complete(Unit)
    }

    val isMissing: Boolean
        get() = Build.VERSION.SDK_INT >= 37 &&
            ContextCompat.checkSelfPermission(activity, PERMISSION) != PackageManager.PERMISSION_GRANTED

    /**
     * Returns once the user has answered, or at once when there is nothing to ask: access is already
     * allowed, [serverUrl] is not on the local network, or this process has asked before.
     * Returns whether the server is out of reach because access is missing.
     */
    suspend fun request(serverUrl: String): Boolean {
        if (!isMissing || !isOnLocalNetwork(serverUrl)) return false
        if (!asked) {
            asked = true
            val pending = CompletableDeferred<Unit>()
            answer = pending
            launcher.launch(PERMISSION)
            pending.await()
        }
        return isMissing
    }

    private suspend fun isOnLocalNetwork(serverUrl: String): Boolean = withTimeoutOrNull(LOOKUP_TIMEOUT_MS) {
        runInterruptible(Dispatchers.IO) {
            runCatching { InetAddress.getAllByName(URI(serverUrl).host).any(::isLocalNetworkAddress) }
                .getOrDefault(false)
        }
    } ?: false

    private companion object {
        // Manifest.permission has it only from compile SDK 37.
        const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
        const val LOOKUP_TIMEOUT_MS = 2_000L
        var asked = false
    }
}

/** The private ranges Android 17 guards. Loopback is not one of them. */
internal fun isLocalNetworkAddress(address: InetAddress): Boolean {
    val bytes = address.address.map { it.toInt() and 0xff }
    val isCarrierGradeNat = bytes.size == 4 && bytes[0] == 100 && bytes[1] in 64..127
    val isUniqueLocalIpv6 = bytes.size == 16 && bytes[0] and 0xfe == 0xfc
    return address.isSiteLocalAddress || address.isLinkLocalAddress || isCarrierGradeNat || isUniqueLocalIpv6
}
