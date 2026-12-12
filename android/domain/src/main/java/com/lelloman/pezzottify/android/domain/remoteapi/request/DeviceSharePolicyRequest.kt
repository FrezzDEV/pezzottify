package com.lelloman.pezzottify.android.domain.remoteapi.request

import kotlinx.serialization.Serializable

/** [mode] is `everyone`, `only_me` or `never`. */
@Serializable
data class DeviceSharePolicyRequest(
    val mode: String,
)
