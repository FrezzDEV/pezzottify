package com.lelloman.pezzottify.android.permission

import java.net.InetAddress
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LocalNetworkPermissionTest {
    @Test fun privateAddressesAreLocal() =
        listOf("192.168.1.101", "10.0.0.1", "172.16.0.1", "172.31.255.1", "169.254.1.1", "100.64.0.1", "100.127.1.1", "fe80::1", "fda5:fd00::1")
            .forEach { assertTrue(it, isLocalNetworkAddress(InetAddress.getByName(it))) }

    @Test fun publicAndLoopbackAddressesAreNot() =
        listOf("82.165.77.75", "172.32.0.1", "100.63.0.1", "100.128.0.1", "127.0.0.1", "::1", "2a01:b600::1")
            .forEach { assertFalse(it, isLocalNetworkAddress(InetAddress.getByName(it))) }
}
