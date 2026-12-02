package io.legado.app.utils

import io.legado.app.lib.icu4j.CharsetDetector
import org.jsoup.Jsoup
import java.io.File
import java.io.FileInputStream
import java.nio.charset.StandardCharsets
import java.util.*

/**
 * 自动获取文件的编码
 * */
@Suppress("MemberVisibilityCanBePrivate", "unused")
object EncodingDetect {

    private fun sanitizeCharset(raw: String?): String? {
        val cleaned = raw?.trim()
            ?.trim('"', '\'', ' ')
            ?.substringBefore(';')
            ?.substringBefore(',')
            ?.trim('"', '\'', ' ')
            ?.takeIf { it.isNotEmpty() }
            ?: return null
        return try {
            if (java.nio.charset.Charset.isSupported(cleaned)) cleaned else null
        } catch (_: Exception) {
            null
        }
    }

    fun getHtmlEncode(bytes: ByteArray): String? {
        try {
            val headLen = minOf(bytes.size, 8192)
            val doc = Jsoup.parse(String(bytes, 0, headLen, StandardCharsets.UTF_8))
            val metaTags = doc.getElementsByTag("meta")
            for (metaTag in metaTags) {
                sanitizeCharset(metaTag.attr("charset"))?.let { return it }
                val content = metaTag.attr("content")
                val httpEquiv = metaTag.attr("http-equiv")
                if (httpEquiv.equals("content-type", true)) {
                    val lower = content.lowercase(Locale.getDefault())
                    val idx = lower.indexOf("charset=")
                    val raw = if (idx >= 0) {
                        content.substring(idx + "charset=".length)
                    } else if (content.contains(";")) {
                        content.substring(content.indexOf(";") + 1)
                    } else ""
                    sanitizeCharset(raw)?.let { return it }
                }
            }
        } catch (ignored: Exception) {
        }
        return getEncode(bytes)
    }

    fun getEncode(bytes: ByteArray): String {
        val match = CharsetDetector().setText(bytes).detect()
        return match?.name ?: "UTF-8"
    }

    /**
     * 得到文件的编码
     */
    fun getEncode(filePath: String): String {
        return getEncode(File(filePath))
    }

    /**
     * 得到文件的编码
     */
    fun getEncode(file: File): String {
        val tempByte = getFileBytes(file)
        return getEncode(tempByte)
    }

    private fun getFileBytes(file: File?): ByteArray {
        val byteArray = ByteArray(8000)
        try {
            FileInputStream(file).use {
                it.read(byteArray)
            }
        } catch (e: Exception) {
            System.err.println("Error: $e")
        }
        return byteArray
    }
}