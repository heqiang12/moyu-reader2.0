package moyu.legado;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import io.legado.app.data.entities.SearchBook;
import io.legado.app.data.entities.BookSource;
import io.legado.app.data.entities.Book;
import io.legado.app.data.entities.BookChapter;
import io.legado.app.model.analyzeRule.AnalyzeRule;
import io.legado.app.model.analyzeRule.AnalyzeUrl;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Local stdin/stdout batch transport; never starts an HTTP server. */
public final class Bridge {
    static final Gson JSON = new GsonBuilder().disableHtmlEscaping().create();
    static final int MAX_FRAME_CHARS = 4 * 1024 * 1024;
    static class Field { String rule; boolean isUrl; }
    static class Request {
        int protocol; String op, input, baseUrl, listRule, key; Integer page;
        List<Field> fields;
        BookSource source;
        Book book; BookChapter chapter; String nextChapterUrl;
    }

    static String frame(BufferedReader reader) throws Exception {
        StringBuilder line = new StringBuilder();
        int c;
        while ((c = reader.read()) != -1) {
            if (c == '\n') return line.toString();
            line.append((char) c);
            if (line.length() > MAX_FRAME_CHARS) throw new IllegalArgumentException("Legado请求帧超过4Mi字符限制");
        }
        if (line.length() != 0) throw new IllegalArgumentException("Legado请求帧未完整结束");
        return null;
    }

    static List<List<String>> batch(Request request) {
        if (request.input == null || request.input.getBytes(StandardCharsets.UTF_8).length > 2 * 1024 * 1024) throw new IllegalArgumentException("Legado页面超过2MiB限制");
        if (request.fields == null || request.fields.isEmpty() || request.fields.size() > 32) throw new IllegalArgumentException("Legado字段数量无效");
        for (Field field : request.fields) {
            if (field == null || field.rule == null || field.rule.getBytes(StandardCharsets.UTF_8).length > 128 * 1024) throw new IllegalArgumentException("Legado规则无效或超过128KiB限制");
        }
        if (request.listRule != null && request.listRule.getBytes(StandardCharsets.UTF_8).length > 128 * 1024) throw new IllegalArgumentException("Legado列表规则超过128KiB限制");
        AnalyzeRule rules = new AnalyzeRule(new SearchBook(), request.source);
        String base = request.baseUrl == null ? "https://bench.invalid/" : request.baseUrl;
        rules.setContent(request.input, base);
        rules.setRedirectUrl(base);
        List<Object> items = request.listRule == null || request.listRule.isEmpty() ? List.of(request.input) : rules.getElements(request.listRule);
        if (items.size() > 50000) throw new IllegalArgumentException("Legado列表超过50000项限制");
        List<List<AnalyzeRule.SourceRule>> compiled = new ArrayList<>();
        for (Field field : request.fields) {
            compiled.add(rules.splitSourceRule(field.rule, false));
        }
        List<List<String>> output = new ArrayList<>();
        int chars = 0;
        for (Object item : items) {
            rules.setContent(item);
            List<String> row = new ArrayList<>();
            for (int i = 0; i < request.fields.size(); i++) {
                String value = rules.getString(compiled.get(i), null, request.fields.get(i).isUrl);
                chars += value.length();
                if (chars > 2 * 1024 * 1024) throw new IllegalArgumentException("Legado输出超过2Mi字符限制");
                row.add(value);
            }
            output.add(row);
        }
        return output;
    }

    public static void main(String[] args) throws Exception {
        System.out.println("{\"protocol\":1,\"ready\":true,\"core\":\"reader-2.5.4\"}");
        System.out.flush();
        BufferedReader reader = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        Host.install(reader, new PrintWriter(System.out, true, StandardCharsets.UTF_8));
        String line;
        while ((line = frame(reader)) != null) {
            Map<String, Object> response = new LinkedHashMap<>();
            response.put("protocol", 1);
            try {
                Request request = JSON.fromJson(line, Request.class);
                if (request == null || request.protocol != 1) throw new IllegalArgumentException("Legado协议版本无效");
                if ("quit".equals(request.op)) {
                    io.legado.app.help.http.HttpHelperKt.closeHttpClient();
                    return;
                }
                Host.begin();
                response.put("ok", true);
                if ("batch".equals(request.op)) response.put("rows", batch(request));
                else if ("url".equals(request.op)) {
                    if (request.input == null || request.input.getBytes(StandardCharsets.UTF_8).length > 128 * 1024) throw new IllegalArgumentException("Legado请求规则超过128KiB限制");
                    if (request.page != null && request.page < 1) throw new IllegalArgumentException("Legado页号必须为正数");
                    AnalyzeUrl url = new AnalyzeUrl(request.input, request.key, request.page, null, null,
                        request.baseUrl == null ? "" : request.baseUrl, request.source, new SearchBook(), null, null);
                    response.put("request", Host.requestArguments(url.buildRequest()));
                } else if (List.of("kinds", "search", "explore", "info", "toc", "content").contains(request.op)) {
                    if (request.source == null) throw new IllegalArgumentException("Legado书源缺失");
                    response.putAll(WebBridge.execute(request.op, request.source, request.book, request.chapter,
                        request.input, request.key, request.page, request.nextChapterUrl));
                } else throw new IllegalArgumentException("Legado操作尚未接入: " + request.op);
            } catch (Exception e) {
                response.put("ok", false);
                String msg = e.getMessage();
                response.put("error", (msg == null || msg.isBlank()) ? e.getClass().getSimpleName() : msg);
            }
            String json = JSON.toJson(response);
            if (json.length() > MAX_FRAME_CHARS) throw new IllegalArgumentException("Legado返回帧超过安全限制");
            System.out.println(json);
            System.out.flush();
        }
    }
}
