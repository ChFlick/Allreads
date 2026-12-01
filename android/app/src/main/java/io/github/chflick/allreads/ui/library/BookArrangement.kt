package io.github.chflick.allreads.ui.library

import androidx.annotation.StringRes
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.data.BookSort
import io.github.chflick.allreads.ui.coreName
import uniffi.allreads_ffi.arrangeLibrary
import uniffi.allreads_ffi.BookSummary

/** Which books the library shows, besides the search. */
enum class BookProgress(@StringRes private val labelId: Int) {
    All(R.string.all),
    Reading(R.string.reading),
    NotStarted(R.string.not_started),
    ;

    val label: String get() = AppText.get(labelId)
}

/** The search, filters and sort chosen in the library. The default shows everything, recently read first. */
data class LibraryView(
    val query: String = "",
    val language: String? = null,
    val progress: BookProgress = BookProgress.All,
    val sort: BookSort = BookSort.Recent,
) {
    /** True when nothing narrows or reorders the list, so the Continue card makes sense. */
    val isDefault: Boolean get() = query.isBlank() && language == null && progress == BookProgress.All && sort == BookSort.Recent
}

/**
 * The books to show, in order, as the core arranges them (see
 * `allreads_core::arrange`). [books] comes from the core already sorted by
 * Recent (recently read first, then unread books, newest first).
 */
fun arrange(books: List<BookSummary>, view: LibraryView): List<BookSummary> {
    val ids = arrangeLibrary(
        books,
        uniffi.allreads_ffi.LibraryView(
            query = view.query,
            language = view.language,
            progress = uniffi.allreads_ffi.BookProgress.valueOf(coreName(view.progress)),
            sort = uniffi.allreads_ffi.BookSort.valueOf(coreName(view.sort)),
        ),
    )
    val byId = books.associateBy { it.id }
    return ids.mapNotNull { byId[it] }
}
