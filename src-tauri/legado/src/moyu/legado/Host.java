package moyu.legado;

import com.google.gson.Gson;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.LinkedHashMap;
import java.util.Map;
import okhttp3.Request;
import okhttp3.Response;
import okhttp3.ResponseBody;
import okhttp3.Protocol;
import okhttp3.MediaType;
import okio.Buffer;

/** All core HTTP and persisted state go back to the trusted Rust host. */
public final class Host {
    private static final Gson JSON = new Gson();
    private static BufferedReader input;
    private static PrintWriter output;
    private static long sequence;
    private static int calls;

    static synchronized void install(BufferedReader reader, PrintWriter writer) {
        input = reader;
        output = writer;
    }

    static synchronized void begin() { calls = 0; }

    public static synchronized JsonElement call(String operation, Object arguments) {
        if (input == null || output == null) throw new IllegalStateException("Legado安全宿主未连接");
        if (++calls > 256) throw new IllegalStateException("Legado单次调用超过256次宿主操作限制");
        long id = ++sequence;
        JsonObject request = new JsonObject();
        request.addProperty("protocol", 1);
        request.addProperty("op", "host");
        request.addProperty("id", id);
        request.addProperty("method", operation);
        request.add("args", JSON.toJsonTree(arguments));
        String frame = JSON.toJson(request);
        if (frame.getBytes(StandardCharsets.UTF_8).length > 4 * 1024 * 1024) throw new IllegalArgumentException("Legado宿主请求超过4MiB限制");
        output.println(frame);
        output.flush();
        if (output.checkError()) throw new IllegalStateException("Legado宿主管道已关闭");
        try {
            StringBuilder line = new StringBuilder();
            int character;
            while ((character = input.read()) != -1 && character != '\n') {
                line.append((char) character);
                if (line.length() > 8 * 1024 * 1024) throw new IOException("Legado宿主响应超过8MiB限制");
            }
            if (character != '\n') throw new IOException("Legado宿主响应截断");
            JsonObject response = JSON.fromJson(line.toString(), JsonObject.class);
            if (response == null || response.get("protocol").getAsInt() != 1
                    || !"hostResult".equals(response.get("op").getAsString()) || response.get("id").getAsLong() != id) {
                throw new IOException("Legado宿主响应身份无效");
            }
            if (!response.get("ok").getAsBoolean()) throw new IOException(response.get("error").getAsString());
            return response.get("result");
        } catch (IOException | RuntimeException error) {
            throw new IllegalStateException("Legado宿主调用失败: " + operation + ": " + error.getMessage(), error);
        }
    }

    public static Map<String, Object> requestArguments(Request request) throws IOException {
        if (!request.method().equals("GET") && !request.method().equals("POST")) throw new IOException("核心仅支持GET/POST请求");
        Map<String, Object> arguments = new LinkedHashMap<>();
        arguments.put("url", request.url().toString());
        arguments.put("method", request.method());
        Map<String, String> headers = new LinkedHashMap<>();
        for (String name : request.headers().names()) headers.put(name, request.header(name));
        arguments.put("headers", headers);
        if (request.body() != null) {
            if (request.body().contentLength() > 128 * 1024) throw new IOException("核心请求body超过128KiB限制");
            Buffer body = new Buffer();
            request.body().writeTo(body);
            if (body.size() > 128 * 1024) throw new IOException("核心请求body超过128KiB限制");
            arguments.put("bodyBase64", Base64.getEncoder().encodeToString(body.readByteArray()));
            if (request.body().contentType() != null && request.header("Content-Type") == null) {
                headers.put("Content-Type", request.body().contentType().toString());
            }
        }
        return arguments;
    }

    public static Response fetch(Request request) throws IOException {
        return fetch(request, true);
    }

    public static Response fetch(Request request, boolean followRedirects) throws IOException {
        Map<String, Object> arguments = requestArguments(request);
        arguments.put("followRedirects", followRedirects);
        JsonObject result = call("http", arguments).getAsJsonObject();
        byte[] body = Base64.getDecoder().decode(result.get("bodyBase64").getAsString());
        if (body.length > 2 * 1024 * 1024) throw new IOException("核心响应超过2MiB限制");
        Response.Builder response = new Response.Builder().request(request.newBuilder().url(result.get("url").getAsString()).build())
            .protocol(Protocol.HTTP_1_1).code(result.get("status").getAsInt()).message("Rust host");
        for (Map.Entry<String, JsonElement> header : result.getAsJsonObject("headers").entrySet()) {
            for (JsonElement value : header.getValue().getAsJsonArray()) response.addHeader(header.getKey(), value.getAsString());
        }
        String contentType = response.build().header("Content-Type");
        return response.body(ResponseBody.create(contentType == null ? null : MediaType.parse(contentType), body)).build();
    }

    public static String string(String operation, Object... arguments) {
        JsonElement value = call(operation, arguments);
        return value == null || value.isJsonNull() ? null : value.getAsString();
    }
}
