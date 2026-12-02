package moyu.legado

import java.util.ArrayDeque

// Sequential pages preserve book/chapter variables and never return a truncated chain.
class Paging(baseUrl: String, redirectUrl: String, body: String, private val limit: Int) {
    private val pending = ArrayDeque<String>()
    private val scheduled = hashSetOf(baseUrl, redirectUrl)
    private val redirects = hashSetOf(redirectUrl.substringBefore('#'))
    private var pages = 1
    private var bytes = body.toByteArray(Charsets.UTF_8).size

    fun add(urls: List<String>, nextChapter: String? = null) {
        for (url in urls) {
            if (url.isNotBlank() && url != nextChapter && scheduled.add(url)) {
                require(scheduled.size <= limit + 1) { "分页超过${limit}页安全限制，未返回不完整结果" }
                pending.add(url)
            }
        }
    }

    fun next(): String? {
        if (pending.isEmpty()) return null
        require(pages++ < limit) { "分页超过${limit}页安全限制，未返回不完整结果" }
        return pending.removeFirst()
    }

    fun record(url: String, body: String): Boolean {
        bytes += body.toByteArray(Charsets.UTF_8).size
        require(bytes <= 32 * 1024 * 1024) { "分页响应超过32MiB安全限制，未返回不完整结果" }
        return redirects.add(url.substringBefore('#'))
    }
}
