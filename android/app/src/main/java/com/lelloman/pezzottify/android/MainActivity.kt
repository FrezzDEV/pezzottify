package com.lelloman.pezzottify.android

import android.app.AlertDialog
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.lifecycle.lifecycleScope
import coil3.ImageLoader
import coil3.compose.setSingletonImageLoaderFactory
import com.lelloman.pezzottify.android.domain.config.ConfigStore
import com.lelloman.pezzottify.android.domain.notifications.NotificationRepository
import com.lelloman.pezzottify.android.domain.settings.UserSettingsStore
import com.lelloman.pezzottify.android.notifications.AndroidSystemNotificationHelper
import com.lelloman.pezzottify.android.oidc.OidcCallbackHandler
import com.lelloman.pezzottify.android.permission.LocalNetworkPermission
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import com.lelloman.pezzottify.android.ui.AppUi
import com.lelloman.pezzottify.android.mapping.toAppFontFamily
import com.lelloman.pezzottify.android.mapping.toColorPalette as toColorPalette
import com.lelloman.pezzottify.android.mapping.toThemeMode as toThemeMode
import dagger.hilt.android.AndroidEntryPoint
import javax.inject.Inject
private typealias DomainThemeMode = com.lelloman.pezzottify.android.domain.settings.ThemeMode
private typealias UiColorPalette = com.lelloman.pezzottify.android.ui.theme.ColorPalette
private typealias DomainColorPalette = com.lelloman.pezzottify.android.domain.settings.ColorPalette
private typealias UiAppFontFamily = com.lelloman.pezzottify.android.ui.theme.AppFontFamily
private typealias DomainAppFontFamily = com.lelloman.pezzottify.android.domain.settings.AppFontFamily

@AndroidEntryPoint
class MainActivity : ComponentActivity() {

    @Inject
    lateinit var imageLoader: ImageLoader

    @Inject
    lateinit var userSettingsStore: UserSettingsStore

    @Inject
    lateinit var notificationRepository: NotificationRepository

    @Inject
    lateinit var oidcCallbackHandler: OidcCallbackHandler

    @Inject
    lateinit var pushRegistration: com.lelloman.pezzottify.android.domain.push.PushRegistration

    @Inject
    lateinit var configStore: ConfigStore

    private val localNetworkPermission = LocalNetworkPermission(this)

    // The first screen loads from the server, so it waits for the answer.
    private val networkChecked = MutableStateFlow(false)

    override fun onResume() {
        super.onResume()
        // Picks up distributor installs/removals and retries a failed registration.
        pushRegistration.refresh()
    }

    private val markAsReadScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        requestLocalNetworkIfNeeded()

        // Check for OIDC callback in initial intent
        handleOidcCallback(intent)

        // Mark internal notifications as read when launched from system notification click
        markNotificationsAsReadFromIntent(intent)

        setContent {
            setSingletonImageLoaderFactory { imageLoader }
            val themeMode by userSettingsStore.themeMode.collectAsState()
            val colorPalette by userSettingsStore.colorPalette.collectAsState()
            val fontFamily by userSettingsStore.fontFamily.collectAsState()
            val isNetworkChecked by networkChecked.collectAsState()
            if (isNetworkChecked) AppUi(
                darkTheme = isSystemInDarkTheme(),
                themeMode = themeMode.toThemeMode(),
                colorPalette = colorPalette.toColorPalette(),
                fontFamily = fontFamily.toAppFontFamily(),
            )
        }
        // The theme's launch background (logo) only covers cold start; keep a plain color behind the UI.
        window.setBackgroundDrawableResource(R.color.launch_background)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleOidcCallback(intent)
        markNotificationsAsReadFromIntent(intent)
    }

    private fun requestLocalNetworkIfNeeded() {
        networkChecked.value = !localNetworkPermission.isMissing
        lifecycleScope.launch {
            val blocked = localNetworkPermission.request(configStore.baseUrl.value)
            networkChecked.value = true
            if (blocked) showLocalNetworkDenied()
        }
    }

    private fun showLocalNetworkDenied() {
        if (isFinishing || isDestroyed) return
        AlertDialog.Builder(this)
            .setTitle(R.string.local_network_denied_title)
            .setMessage(R.string.local_network_denied_text)
            .setPositiveButton(R.string.local_network_open_settings) { _, _ ->
                startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
            }
            .setNegativeButton(R.string.local_network_not_now, null)
            .show()
    }

    private fun handleOidcCallback(intent: Intent) {
        if (oidcCallbackHandler.isOidcCallback(intent)) {
            oidcCallbackHandler.handleCallback(intent)
        }
    }

    private fun markNotificationsAsReadFromIntent(intent: Intent) {
        val notificationIds = intent.getStringArrayExtra(AndroidSystemNotificationHelper.EXTRA_NOTIFICATION_IDS)
            ?: return
        if (notificationIds.isEmpty()) return

        // Remove the extra so it doesn't get processed again on config change
        intent.removeExtra(AndroidSystemNotificationHelper.EXTRA_NOTIFICATION_IDS)

        markAsReadScope.launch {
            for (id in notificationIds) {
                notificationRepository.markAsRead(id)
            }
        }
    }
}
