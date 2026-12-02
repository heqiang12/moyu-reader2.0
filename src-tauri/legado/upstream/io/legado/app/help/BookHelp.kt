package io.legado.app.help

import io.legado.app.constant.AppPattern

// Online parsing only; filesystem/cache ownership stays with the Rust shell.
object BookHelp {
    fun formatAuthor(author: String?): String = author
        ?.replace("作\\s*者[\\s:：]*".toRegex(), "")
        ?.replace("\\s+".toRegex(), " ")?.trim { it <= ' ' } ?: ""

    fun formatBookName(name: String): String = name
        .replace(AppPattern.nameRegex, "").trim { it <= ' ' }

    fun formatBookAuthor(author: String): String = author
        .replace(AppPattern.authorRegex, "").trim { it <= ' ' }
}
