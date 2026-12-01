package io.github.chflick.allreads.ui.books

import androidx.annotation.StringRes
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.ui.coreName
import uniffi.allreads_ffi.CatalogBook
import uniffi.allreads_ffi.DifficultyBand
import uniffi.allreads_ffi.difficultyBand

/**
 * Whether the book's words were counted. A book list can list books before
 * their words are counted; those have no share of new words or length yet.
 */
val CatalogBook.counted: Boolean get() = difficultyBand(difficulty) != DifficultyBand.UNKNOWN

/** How a book compares with the saved words. */
enum class FitFilter(@StringRes private val labelId: Int) {
    FitsMe(R.string.fits_me),
    Stretch(R.string.a_stretch),
    ;

    val label: String get() = AppText.get(labelId)
}

/** A book's length by its running words. */
enum class BookLength(@StringRes private val labelId: Int) {
    Short(R.string.length_short),
    Medium(R.string.length_medium),
    Long(R.string.length_long),
    ;

    val label: String get() = AppText.get(labelId)
}

/** The orders "Find a book" offers. */
enum class CatalogSort(@StringRes private val labelId: Int) {
    BestFit(R.string.sort_best_fit),
    Popular(R.string.sort_popular),
    Shortest(R.string.sort_shortest),
    Title(R.string.sort_title),
    ;

    val label: String get() = AppText.get(labelId)
}

/** The search, filters and sort chosen in "Find a book". */
data class CatalogView(
    val query: String = "",
    val fit: FitFilter? = null,
    val length: BookLength? = null,
    val sort: CatalogSort = CatalogSort.BestFit,
)

/** The core's view (see `allreads_core::arrange`): the same choices, by name. */
fun CatalogView.toCore() = uniffi.allreads_ffi.CatalogView(
    query = query,
    fit = fit?.let { uniffi.allreads_ffi.FitFilter.valueOf(coreName(it)) },
    length = length?.let { uniffi.allreads_ffi.BookLength.valueOf(coreName(it)) },
    sort = uniffi.allreads_ffi.CatalogSort.valueOf(coreName(sort)),
)
