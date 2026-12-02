package io.legado.app.help

import io.legado.app.model.analyzeRule.QueryTTF
import moyu.legado.Host
import java.util.Base64

object CacheManager {
    @JvmOverloads
    fun put(key: String, value: Any, saveTime: Int = 0) {
        require(saveTime >= 0) { "缓存期限不能为负数" }
        require(value !is QueryTTF) { "字体解析对象不能持久化" }
        if (value is ByteArray) Host.string("cache_put_bytes", key, Base64.getEncoder().encodeToString(value), saveTime)
        else Host.string("cache_put", key, value.toString(), saveTime)
    }

    fun get(key: String): String? = Host.string("cache_get", key)
    fun getInt(key: String): Int? = get(key)?.toIntOrNull()
    fun getLong(key: String): Long? = get(key)?.toLongOrNull()
    fun getDouble(key: String): Double? = get(key)?.toDoubleOrNull()
    fun getFloat(key: String): Float? = get(key)?.toFloatOrNull()
    fun getByteArray(key: String): ByteArray? = Host.string("cache_get_bytes", key)?.let { Base64.getDecoder().decode(it) }
    fun getQueryTTF(key: String): QueryTTF? = getByteArray(key)?.let { QueryTTF(it) }
    fun putFile(key: String, value: String, saveTime: Int = 0) = put(key, value, saveTime)
    fun getFile(key: String): String? = get(key)
    fun delete(key: String) { Host.string("cache_delete", key) }
}
