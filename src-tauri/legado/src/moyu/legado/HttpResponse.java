package moyu.legado;

import io.legado.app.utils.EncodingDetect;
import java.io.BufferedInputStream;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.net.URL;
import java.nio.charset.Charset;
import java.util.List;
import java.util.Map;
import okhttp3.Cookie;
import okhttp3.Response;
import org.jsoup.Connection;
import org.jsoup.Jsoup;
import org.jsoup.nodes.Document;

/** Preserves the community java.get/post response API without Jsoup network access. */
public final class HttpResponse implements Connection.Response {
    private final Connection.Request metadata = new org.jsoup.helper.HttpConnection().request();
    private final byte[] bytes;
    private final int status;
    private final String message;
    private final String contentType;
    private String charset;

    public HttpResponse(Response response) throws IOException {
        metadata.url(response.request().url().url()).method(Connection.Method.valueOf(response.request().method()));
        response.headers().toMultimap().forEach((name, values) -> values.forEach(value -> metadata.addHeader(name, value)));
        for (Cookie cookie : Cookie.parseAll(response.request().url(), response.headers())) metadata.cookie(cookie.name(), cookie.value());
        status = response.code();
        message = response.message();
        contentType = response.header("Content-Type");
        bytes = response.body().bytes();
        Charset detected = response.body().contentType() == null ? null : response.body().contentType().charset();
        charset = detected == null ? EncodingDetect.INSTANCE.getHtmlEncode(bytes) : detected.name();
        try {
            if (charset == null || !Charset.isSupported(charset)) charset = "UTF-8";
        } catch (Exception ignored) {
            charset = "UTF-8";
        }
    }

    public int statusCode() { return status; }
    public String statusMessage() { return message; }
    public String charset() { return charset; }
    public Connection.Response charset(String value) { Charset.forName(value); charset = value; return this; }
    public String contentType() { return contentType; }
    public Document parse() throws IOException { return Jsoup.parse(new ByteArrayInputStream(bytes), charset, url().toString()); }
    public String body() { return new String(bytes, Charset.forName(charset)); }
    public byte[] bodyAsBytes() { return bytes.clone(); }
    public Connection.Response bufferUp() { return this; }
    public BufferedInputStream bodyStream() { return new BufferedInputStream(new ByteArrayInputStream(bytes)); }
    public URL url() { return metadata.url(); }
    public Connection.Response url(URL value) { metadata.url(value); return this; }
    public Connection.Method method() { return metadata.method(); }
    public Connection.Response method(Connection.Method value) { metadata.method(value); return this; }
    public String header(String name) { return metadata.header(name); }
    public List<String> headers(String name) { return metadata.headers(name); }
    public Connection.Response header(String name, String value) { metadata.header(name, value); return this; }
    public Connection.Response addHeader(String name, String value) { metadata.addHeader(name, value); return this; }
    public boolean hasHeader(String name) { return metadata.hasHeader(name); }
    public boolean hasHeaderWithValue(String name, String value) { return metadata.hasHeaderWithValue(name, value); }
    public Connection.Response removeHeader(String name) { metadata.removeHeader(name); return this; }
    public Map<String, String> headers() {
        Map<String, String> headers = new java.util.TreeMap<>(String.CASE_INSENSITIVE_ORDER);
        headers.putAll(metadata.headers());
        return headers;
    }
    public Map<String, List<String>> multiHeaders() {
        Map<String, List<String>> headers = new java.util.TreeMap<>(String.CASE_INSENSITIVE_ORDER);
        headers.putAll(metadata.multiHeaders());
        return headers;
    }
    public String cookie(String name) { return metadata.cookie(name); }
    public Connection.Response cookie(String name, String value) { metadata.cookie(name, value); return this; }
    public boolean hasCookie(String name) { return metadata.hasCookie(name); }
    public Connection.Response removeCookie(String name) { metadata.removeCookie(name); return this; }
    public Map<String, String> cookies() { return metadata.cookies(); }
}
