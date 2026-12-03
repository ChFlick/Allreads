package io.github.chflick.allreads.ui

import androidx.compose.material.icons.materialIcon
import androidx.compose.material.icons.materialPath
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes

/** A filled square, Material's "stop" icon, which the core icon set lacks. */
val StopIcon: ImageVector = materialIcon(name = "Filled.Stop") {
    materialPath {
        moveTo(6f, 6f)
        horizontalLineToRelative(12f)
        verticalLineToRelative(12f)
        horizontalLineTo(6f)
        close()
    }
}

/** An open book, for the Library tab. */
val BookIcon: ImageVector = materialIcon(name = "Filled.Book") {
    materialPath {
        // Left page
        moveTo(2f, 5f)
        curveTo(4.5f, 4f, 8f, 4f, 11f, 5.5f)
        verticalLineTo(20f)
        curveTo(8f, 18.5f, 4.5f, 18.5f, 2f, 19.5f)
        close()
        // Right page
        moveTo(13f, 5.5f)
        curveTo(16f, 4f, 19.5f, 4f, 22f, 5f)
        verticalLineTo(19.5f)
        curveTo(19.5f, 18.5f, 16f, 18.5f, 13f, 20f)
        close()
    }
}

/** Three lines getting shorter, Material's "sort" icon, which the core icon set lacks. */
val SortIcon: ImageVector = materialIcon(name = "Filled.Sort") {
    materialPath {
        moveTo(3f, 18f); horizontalLineToRelative(6f); verticalLineToRelative(-2f); horizontalLineTo(3f); close()
        moveTo(3f, 6f); verticalLineToRelative(2f); horizontalLineToRelative(18f); verticalLineTo(6f); close()
        moveTo(3f, 13f); horizontalLineToRelative(12f); verticalLineToRelative(-2f); horizontalLineTo(3f); close()
    }
}

/** A Material icon from its SVG path data, for the few the core icon set lacks. */
private fun pathIcon(name: String, data: String): ImageVector = materialIcon(name = name) {
    addPath(pathData = addPathNodes(data), fill = SolidColor(Color.Black))
}

/** Headphones, for starting to listen to the book. */
val HeadphonesIcon: ImageVector = pathIcon(
    "Filled.Headphones",
    "M12 1c-4.97 0-9 4.03-9 9v7c0 1.66 1.34 3 3 3h3v-8H5v-2c0-3.87 3.13-7 7-7s7 3.13 7 7v2h-4v8h3c1.66 0 3-1.34 3-3v-7c0-4.97-4.03-9-9-9z",
)

val PauseIcon: ImageVector = pathIcon("Filled.Pause", "M6 19h4V5H6v14zm8-14v14h4V5h-4z")

val SkipPreviousIcon: ImageVector = pathIcon("Filled.SkipPrevious", "M6 6h2v12H6zm3.5 6l8.5 6V6z")

val SkipNextIcon: ImageVector = pathIcon("Filled.SkipNext", "M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z")
