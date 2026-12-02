package moyu.legado

import com.google.gson.stream.JsonReader
import io.legado.app.data.entities.Book
import io.legado.app.data.entities.BookChapter
import io.legado.app.data.entities.BookSource
import io.legado.app.data.entities.BaseBook
import io.legado.app.model.webBook.WebBook
import kotlinx.coroutines.runBlocking
import io.legado.app.utils.GSON
import io.legado.app.utils.genericType
import java.io.StringReader

object WebBridge {
    private fun splitExploreEntries(text: String): List<String> {
        val entries = mutableListOf<String>()
        val current = StringBuilder()
        var depth = 0
        var quote: Char? = null
        var escaped = false
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (escaped) {
                escaped = false
                current.append(c)
                i++
                continue
            }
            if (quote != null) {
                if (c == '\\') escaped = true else if (c == quote) quote = null
                current.append(c)
                i++
                continue
            }
            when {
                c == '\'' || c == '"' -> {
                    quote = c
                    current.append(c)
                }
                c == '{' || c == '[' -> {
                    depth++
                    current.append(c)
                }
                c == '}' || c == ']' -> {
                    if (depth > 0) depth--
                    current.append(c)
                }
                c == '\n' || c == '\r' -> {
                    if (depth == 0) {
                        val s = current.toString().trim()
                        if (s.isNotEmpty()) entries.add(s)
                        current.setLength(0)
                    } else {
                        current.append(c)
                    }
                }
                depth == 0 && text.startsWith("&&", i) -> {
                    val s = current.toString().trim()
                    if (s.isNotEmpty()) entries.add(s)
                    current.setLength(0)
                    i += 2
                    continue
                }
                else -> current.append(c)
            }
            i++
        }
        val tail = current.toString().trim()
        if (tail.isNotEmpty()) entries.add(tail)
        return entries
    }

    @JvmStatic
    fun execute(op: String, source: BookSource, book: Book?, chapter: BookChapter?, input: String?, key: String?, page: Int?, nextChapterUrl: String?): Map<String, Any> = runBlocking {
        require(source.bookSourceUrl.isNotBlank()) { "核心书源地址缺失" }
        require(page == null || page > 0) { "核心页号必须为正数" }
        val web = WebBook(source, false)
        val result: Any = when (op) {
            "kinds" -> {
                val raw = source.exploreUrl?.trim().orEmpty()
                val value = when {
                    raw.startsWith("@js:", true) -> source.evalJS(raw.substring(4))
                    raw.startsWith("<js>", true) && raw.endsWith("</js>", true) -> source.evalJS(raw.substring(4, raw.length - 5))
                    else -> raw
                }
                val items: List<*> = when (value) {
                    is List<*> -> value
                    null -> emptyList<Any>()
                    else -> {
                        val text = value.toString().trim()
                        if (text.startsWith("[")) {
                            val reader = JsonReader(StringReader(text)).apply { isLenient = true }
                            requireNotNull(GSON.fromJson<List<Map<String, Any?>>>(reader, genericType<List<Map<String, Any?>>>())) { "发现分类JSON格式无效" }
                        } else splitExploreEntries(text).filter { !it.startsWith("#") }.mapNotNull { line ->
                            val idx = line.indexOf("::")
                            if (idx < 0) null
                            else mapOf("title" to line.substring(0, idx).trim(), "url" to line.substring(idx + 2).trim())
                        }
                    }
                }
                require(items.size <= 2000) { "发现分类超过2000项" }
                items.mapNotNull { item ->
                    require(item is Map<*, *>) { "发现分类项目必须是对象" }
                    val title = item["title"]
                    val url = item["url"]
                    require(title is String) { "发现分类title必须是字符串" }
                    if (title.isBlank() || url == null) null
                    else {
                        require(url is String) { "发现分类url必须是字符串" }
                        // Empty URLs/titles are community-source group labels or dividers; the current IPC only exposes clickable kinds.
                        if (url.isBlank()) null else mapOf("title" to title, "url" to url)
                    }
                }
            }
            "search" -> {
                require(!source.searchUrl.isNullOrBlank()) { "书源没有搜索地址" }
                web.searchBook(key ?: "", page ?: 1)
            }
            "explore" -> web.exploreBook(requireNotNull(input) { "发现地址缺失" }, page ?: 1)
            "info" -> web.getBookInfo(requireNotNull(book) { "核心书籍缺失" })
            "toc" -> web.getChapterList(requireNotNull(book) { "核心书籍缺失" })
            "content" -> {
                requireNotNull(book) { "核心书籍缺失" }
                requireNotNull(chapter) { "核心章节缺失" }
                require(chapter.bookUrl == book.bookUrl && chapter.index >= 0) { "核心章节不属于当前书籍" }
                require(!source.getContentRule().content.isNullOrBlank()) { "书源正文规则为空" }
                web.getBookContent(book, chapter, nextChapterUrl)
            }
            else -> throw IllegalArgumentException("核心业务操作无效")
        }
        if (result is List<*>) result.filterIsInstance<BaseBook>().forEach { it.infoHtml = null; it.tocHtml = null }
        linkedMapOf("result" to result).apply {
            if (book != null) { book.infoHtml = null; book.tocHtml = null; put("book", book) }
            if (chapter != null) put("chapter", chapter)
        }
    }
}
