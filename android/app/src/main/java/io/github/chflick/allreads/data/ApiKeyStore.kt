package io.github.chflick.allreads.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Keeps the API keys (DeepL, and the AI provider's for "Explain") encrypted. An AES key that never leaves the Android
 * Keystore encrypts it; only the ciphertext is written to `SharedPreferences`.
 * The key is never logged and never reaches the database.
 */
class ApiKeyStore(context: Context) {
    private val prefs = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)
    private val _hasDeeplKey = MutableStateFlow(prefs.contains(DEEPL))
    val hasDeeplKey: StateFlow<Boolean> = _hasDeeplKey.asStateFlow()

    /**
     * The saved key's last four characters, to show which key is saved without
     * showing it. Kept beside the ciphertext so the screen never decrypts.
     */
    private val _deeplKeyHint = MutableStateFlow(prefs.getString(DEEPL_HINT, null))
    val deeplKeyHint: StateFlow<String?> = _deeplKeyHint.asStateFlow()

    /** Each AI provider's key for "Explain", stored the same way; here the hints of those saved. */
    private val _aiKeyHints = MutableStateFlow(
        AiProviderChoice.entries.mapNotNull { provider ->
            prefs.getString(aiHint(provider), null)?.takeIf { prefs.contains(ai(provider)) }?.let { provider to it }
        }.toMap(),
    )
    val aiKeyHints: StateFlow<Map<AiProviderChoice, String>> = _aiKeyHints.asStateFlow()

    /**
     * The saved key, or null if there is none. A key is removed only when it
     * can never be decrypted (e.g. restored onto a new phone without its
     * Keystore key), so the app asks for it again. A passing Keystore error
     * keeps it, and the next call can try again. Call off the main thread.
     */
    fun deeplKey(): String? = when (val stored = read(DEEPL)) {
        is Stored.Key -> stored.value
        Stored.Lost -> null.also { clearDeeplKey() }
        Stored.None, Stored.Unavailable -> null
    }

    /** Encrypts and saves the key. Call off the main thread. */
    fun saveDeeplKey(key: String) {
        _deeplKeyHint.value = write(DEEPL, DEEPL_HINT, key)
        _hasDeeplKey.value = true
    }

    fun clearDeeplKey() {
        prefs.edit().remove(DEEPL).remove(DEEPL_HINT).apply()
        _hasDeeplKey.value = false
        _deeplKeyHint.value = null
    }

    /** The keys of the voice services for read-aloud, stored the same way; here the hints of those saved. */
    private val _voiceKeyHints = MutableStateFlow(
        SpeechEngine.entries.mapNotNull { engine ->
            prefs.getString(voiceHint(engine), null)?.takeIf { prefs.contains(voice(engine)) }?.let { engine to it }
        }.toMap(),
    )
    val voiceKeyHints: StateFlow<Map<SpeechEngine, String>> = _voiceKeyHints.asStateFlow()

    /** [engine]'s key, as [deeplKey]. Call off the main thread. */
    fun voiceKey(engine: SpeechEngine): String? = when (val stored = read(voice(engine))) {
        is Stored.Key -> stored.value
        Stored.Lost -> null.also { clearVoiceKey(engine) }
        Stored.None, Stored.Unavailable -> null
    }

    fun saveVoiceKey(engine: SpeechEngine, key: String) {
        val hint = write(voice(engine), voiceHint(engine), key)
        _voiceKeyHints.value = _voiceKeyHints.value + (engine to hint)
    }

    fun clearVoiceKey(engine: SpeechEngine) {
        prefs.edit().remove(voice(engine)).remove(voiceHint(engine)).apply()
        _voiceKeyHints.value = _voiceKeyHints.value - engine
    }

    private fun voice(engine: SpeechEngine) = "voice_${engine.storageId}"
    private fun voiceHint(engine: SpeechEngine) = "voice_${engine.storageId}_hint"

    /** [provider]'s AI key, as [deeplKey]. Call off the main thread. */
    fun aiKey(provider: AiProviderChoice): String? = when (val stored = read(ai(provider))) {
        is Stored.Key -> stored.value
        Stored.Lost -> null.also { clearAiKey(provider) }
        Stored.None, Stored.Unavailable -> null
    }

    fun saveAiKey(provider: AiProviderChoice, key: String) {
        val hint = write(ai(provider), aiHint(provider), key)
        _aiKeyHints.value = _aiKeyHints.value + (provider to hint)
    }

    fun clearAiKey(provider: AiProviderChoice) {
        prefs.edit().remove(ai(provider)).remove(aiHint(provider)).apply()
        _aiKeyHints.value = _aiKeyHints.value - provider
    }

    private fun ai(provider: AiProviderChoice) = "ai_${provider.storageId}"
    private fun aiHint(provider: AiProviderChoice) = "ai_${provider.storageId}_hint"

    /** The decrypted secret stored under [name], or why there is none. */
    private fun read(name: String): Stored {
        val stored = prefs.getString(name, null) ?: return Stored.None
        return try {
            val bytes = Base64.decode(stored, Base64.NO_WRAP)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            // No AES key at all: what was saved can never be decrypted.
            val secret = existingKey() ?: return Stored.Lost
            cipher.init(Cipher.DECRYPT_MODE, secret, GCMParameterSpec(128, bytes, 0, IV_SIZE))
            Stored.Key(String(cipher.doFinal(bytes, IV_SIZE, bytes.size - IV_SIZE), Charsets.UTF_8))
        } catch (error: Exception) {
            outcomeOf(error)
        }
    }

    /** Encrypts and stores [key] under [name]; returns its last four characters, stored under [hintName]. */
    private fun write(name: String, hintName: String, key: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, existingKey() ?: newKey())
        val stored = cipher.iv + cipher.doFinal(key.trim().toByteArray(Charsets.UTF_8))
        val hint = key.trim().takeLast(4)
        prefs.edit()
            .putString(name, Base64.encodeToString(stored, Base64.NO_WRAP))
            .putString(hintName, hint)
            .apply()
        return hint
    }

    /**
     * The AES key in the Keystore, or null if there is none (e.g. on a new
     * phone). Never creates one, so a passing Keystore glitch can't replace
     * the key and make every saved key unreadable.
     */
    private fun existingKey(): SecretKey? {
        val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        val present = keyStore.containsAlias(ALIAS)
        return keyIfPresent(present) { (keyStore.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.secretKey }
    }

    /** A new AES key in the Keystore. Only for saving, when [existingKey] found none. */
    private fun newKey(): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "allreads_api_keys"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_SIZE = 12
        const val DEEPL = "deepl"
        const val DEEPL_HINT = "deepl_hint"
    }
}

/** What reading a saved key gave. */
internal sealed interface Stored {
    data class Key(val value: String) : Stored

    /** Nothing is saved. */
    data object None : Stored

    /** Saved, but can never be decrypted: the app should ask for the key again. */
    data object Lost : Stored

    /** The Keystore failed this time; the saved key is kept and the next call can try again. */
    data object Unavailable : Stored
}

/**
 * The Keystore's key: null when its alias is absent, the key when it can be
 * read, and a [java.security.KeyStoreException] (kept, not lost) when the alias
 * is there but the key can't be read this time.
 */
internal fun <K> keyIfPresent(present: Boolean, read: () -> K?): K? {
    if (!present) return null
    return read() ?: throw java.security.KeyStoreException("the API-key key could not be read")
}

/** Whether a failed decryption means the key is lost for good (bad tag, invalidated key, corrupt value) or may work later. */
internal fun outcomeOf(error: Throwable): Stored = when (error) {
    is javax.crypto.AEADBadTagException,
    is java.security.InvalidKeyException,
    is IllegalArgumentException,
    -> Stored.Lost
    else -> Stored.Unavailable
}
