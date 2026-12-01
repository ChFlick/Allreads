package io.github.chflick.allreads.ui

/**
 * An enum value's name as UniFFI writes it in Kotlin: "FitsMe" → "FITS_ME".
 * The app's own enums carry the labels; the core's carry the rules, and the
 * two are matched by name.
 */
fun coreName(value: Enum<*>): String = value.name.replace(Regex("(?<=[a-z])(?=[A-Z])"), "_").uppercase()
