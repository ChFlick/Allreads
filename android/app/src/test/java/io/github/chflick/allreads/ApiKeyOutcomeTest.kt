package io.github.chflick.allreads

import io.github.chflick.allreads.data.Stored
import io.github.chflick.allreads.data.keyIfPresent
import io.github.chflick.allreads.data.outcomeOf
import java.security.InvalidKeyException
import java.security.KeyStoreException
import java.security.ProviderException
import javax.crypto.AEADBadTagException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class ApiKeyOutcomeTest {
    @Test
    fun aBadTagIsLostForGood() = assertEquals(Stored.Lost, outcomeOf(AEADBadTagException()))

    @Test
    fun anInvalidKeyIsLostForGood() = assertEquals(Stored.Lost, outcomeOf(InvalidKeyException()))

    @Test
    fun aCorruptValueIsLostForGood() = assertEquals(Stored.Lost, outcomeOf(IllegalArgumentException()))

    @Test
    fun aKeystoreErrorIsKept() = assertEquals(Stored.Unavailable, outcomeOf(KeyStoreException()))

    @Test
    fun aProviderErrorIsKept() = assertEquals(Stored.Unavailable, outcomeOf(ProviderException()))

    @Test
    fun anyOtherErrorIsKept() = assertEquals(Stored.Unavailable, outcomeOf(RuntimeException()))

    @Test
    fun noAliasMeansNoKeyAndNothingIsRead() {
        var read = false
        assertNull(keyIfPresent(present = false) { read = true; "key" })
        assertFalse(read)
    }

    @Test
    fun aReadableKeyIsReturned() = assertEquals("key", keyIfPresent(present = true) { "key" })

    @Test
    fun anUnreadableKeyFailsAndIsKept() {
        val error = assertThrows(KeyStoreException::class.java) { keyIfPresent<String>(present = true) { null } }
        assertEquals(Stored.Unavailable, outcomeOf(error))
    }
}
