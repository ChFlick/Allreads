package io.github.chflick.allreads.ui.settings

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.chflick.allreads.BuildConfig
import io.github.chflick.allreads.R
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.ui.describe
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.AllreadsException
import uniffi.allreads_ffi.BackupInfo
import java.io.File
import java.text.DateFormat
import java.time.LocalDate
import java.util.Date

/** A backup file picked to restore, checked and waiting for the reader to confirm. */
private data class PendingRestore(val file: File, val info: BackupInfo)

/**
 * Settings → Backup: saves the words, books and settings to one file the
 * reader chooses (Storage Access Framework), and restores such a file.
 */
@Composable
internal fun BackupSettings(services: Services) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var includeBooks by rememberSaveable { mutableStateOf(true) }
    var working by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var pending by remember { mutableStateOf<PendingRestore?>(null) }

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/zip")) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        working = true
        scope.launch {
            message = runCatching { saveBackup(context, services, uri, includeBooks) }.fold(
                { AppText.get(R.string.backup_saved, it.words.toInt(), it.books.toInt()) },
                { describe(it) },
            )
            working = false
        }
    }
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        working = true
        scope.launch {
            val file = File(context.cacheDir, "restore.zip")
            runCatching {
                copy(context, uri, file)
                PendingRestore(file, services.repository.inspectBackup(file))
            }.onSuccess { pending = it }.onFailure { message = describe(it); file.delete() }
            working = false
        }
    }

    Text(stringResource(R.string.backup_description), style = MaterialTheme.typography.bodyMedium)
    SwitchSetting(
        title = stringResource(R.string.backup_include_books),
        description = stringResource(R.string.backup_include_books_description),
        checked = includeBooks,
        onCheckedChange = { includeBooks = it },
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(enabled = !working, onClick = { save.launch("allreads-${LocalDate.now()}.zip") }) {
            Text(stringResource(R.string.backup_save))
        }
        OutlinedButton(enabled = !working, onClick = { open.launch(arrayOf("application/zip", "application/octet-stream")) }) {
            Text(stringResource(R.string.backup_restore))
        }
    }
    if (working) Text(stringResource(R.string.backup_working), style = MaterialTheme.typography.bodySmall)
    message?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }

    pending?.let { restore ->
        val info = restore.info
        val date = DateFormat.getDateInstance().format(Date(info.createdAt))
        AlertDialog(
            onDismissRequest = { pending = null; restore.file.delete() },
            title = { Text(stringResource(R.string.backup_restore_title)) },
            text = {
                Text(
                    if (info.includesBooks) {
                        stringResource(R.string.backup_restore_message, date, info.appVersion, info.words.toInt(), info.books.toInt())
                    } else {
                        stringResource(R.string.backup_restore_no_books, date, info.appVersion, info.words.toInt())
                    },
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    pending = null
                    working = true
                    scope.launch {
                        val result = runCatching { services.repository.restoreBackup(restore.file) }
                        restore.file.delete()
                        // After a failed reopen the app cannot go on; a restart opens whatever data is in place.
                        val restartAnyway = result.exceptionOrNull() is AllreadsException.RestartNeeded
                        if (result.isSuccess || restartAnyway) restart(context)
                        result.onFailure { message = describe(it); working = false }
                    }
                }) { Text(stringResource(R.string.restore)) }
            },
            dismissButton = {
                TextButton(onClick = { pending = null; restore.file.delete() }) { Text(stringResource(R.string.cancel)) }
            },
        )
    }
}

/** Writes the backup to a file in the cache, then copies it to the place the reader chose. */
private suspend fun saveBackup(context: Context, services: Services, uri: Uri, includeBooks: Boolean): BackupInfo {
    val file = File(context.cacheDir, "backup.zip")
    try {
        val info = services.repository.createBackup(file, includeBooks, BuildConfig.VERSION_NAME)
        withContext(Dispatchers.IO) {
            val output = context.contentResolver.openOutputStream(uri, "wt") ?: error("cannot write the file")
            output.use { out -> file.inputStream().use { it.copyTo(out) } }
        }
        return info
    } finally {
        file.delete()
    }
}

private suspend fun copy(context: Context, uri: Uri, to: File) = withContext(Dispatchers.IO) {
    val input = context.contentResolver.openInputStream(uri) ?: error("cannot read the file")
    input.use { source -> to.outputStream().use { source.copyTo(it) } }
}

/** Starts the app afresh, so every screen and setting loads the restored data. */
private fun restart(context: Context) {
    val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
    context.startActivity(Intent.makeRestartActivityTask(launch.component))
    Runtime.getRuntime().exit(0)
}
