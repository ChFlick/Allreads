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

    /** The OpenRouter key for "Explain", stored the same way. */
    private val _hasAiKey = MutableStateFlow(prefs.contains(AI))
    val hasAiKey: StateFlow<Boolean> = _hasAiKey.asStateFlow()
    private val _aiKeyHint = MutableStateFlow(prefs.getString(AI_HINT, null))
    val aiKeyHint: StateFlow<String?> = _aiKeyHint.asStateFlow()

    /**
     * The saved key, or null if there is none. A key that can no longer be
     * decrypted (e.g. restored onto a new phone without its Keystore key) is
     * removed, so the app asks for it again. Call off the main thread.
     */
    fun deeplKey(): String? = read(DEEPL) ?: null.also { if (prefs.contains(DEEPL)) clearDeeplKey() }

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

    /** The AI key, as [deeplKey]. Call off the main thread. */
    fun aiKey(): String? = read(AI) ?: null.also { if (prefs.contains(AI)) clearAiKey() }

    fun saveAiKey(key: String) {
        _aiKeyHint.value = write(AI, AI_HINT, key)
        _hasAiKey.value = true
    }

    fun clearAiKey() {
        prefs.edit().remove(AI).remove(AI_HINT).apply()
        _hasAiKey.value = false
        _aiKeyHint.value = null
    }

    /** The decrypted secret stored under [name], or null. */
    private fun read(name: String): String? {
        val stored = prefs.getString(name, null) ?: return null
        return runCatching {
            val bytes = Base64.decode(stored, Base64.NO_WRAP)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, bytes, 0, IV_SIZE))
            String(cipher.doFinal(bytes, IV_SIZE, bytes.size - IV_SIZE), Charsets.UTF_8)
        }.getOrNull()
    }

    /** Encrypts and stores [key] under [name]; returns its last four characters, stored under [hintName]. */
    private fun write(name: String, hintName: String, key: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, secretKey())
        val stored = cipher.iv + cipher.doFinal(key.trim().toByteArray(Charsets.UTF_8))
        val hint = key.trim().takeLast(4)
        prefs.edit()
            .putString(name, Base64.encodeToString(stored, Base64.NO_WRAP))
            .putString(hintName, hint)
            .apply()
        return hint
    }

    private fun secretKey(): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (keyStore.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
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
        const val AI = "ai_openrouter"
        const val AI_HINT = "ai_openrouter_hint"
    }
}
