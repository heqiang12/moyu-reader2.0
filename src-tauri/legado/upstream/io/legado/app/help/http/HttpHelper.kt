package io.legado.app.help.http

import io.legado.app.model.DebugLog
import moyu.legado.Host
import okhttp3.OkHttpClient
import java.util.concurrent.TimeUnit

// The interceptor never calls proceed: only the Rust host can access the network.
private val hostedClient = lazy {
    OkHttpClient.Builder().callTimeout(15, TimeUnit.SECONDS)
        .retryOnConnectionFailure(false)
        .addInterceptor { chain -> Host.fetch(chain.request()) }.build()
}

val okHttpClient: OkHttpClient get() = hostedClient.value

fun closeHttpClient() {
    if (hostedClient.isInitialized()) {
        okHttpClient.dispatcher.executorService.shutdownNow()
        okHttpClient.connectionPool.evictAll()
    }
}

fun getProxyClient(proxy: String? = null, debugLog: DebugLog? = null): OkHttpClient {
    require(proxy.isNullOrBlank()) { "书源自定义代理尚未支持" }
    return okHttpClient
}
